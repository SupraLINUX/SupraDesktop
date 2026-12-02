//! Real Wayland wire, copied SHM import, controlled asynchronous consumer.
//! The copy is owned before the worker starts: no retained client mapping,
//! device fence, GPU or real presentation claim. Release is deliberately
//! conservative and derived only from the canonical lease disposition.
use super::{invalid,number,W,H,SIZE,BYTES};
use std::{collections::{BTreeMap,BTreeSet},io::{self,BufRead,Write},path::Path,
          sync::mpsc,thread};
use supra_window::{WindowId,async_commit::AsyncCoordinator,
    buffers::{BufferId,Completion,Destroy},clients::ClientId,leased_buffers::Lease};

type Key=(u32,u32);
struct Surface { slot:u32,window:WindowId,phase:u8,frames:u32 }
struct Work {
    object:u32, buffer:BufferId, ordinal:u32,
    go:mpsc::Sender<()>, worker:thread::JoinHandle<(Lease<Vec<u8>>,Vec<u8>)>,
}
fn ppm(bytes:&[u8])->Vec<u8> {
    assert_eq!(bytes.len(),BYTES);
    let mut out=format!("P6\n{W} {H}\n255\n").into_bytes();
    for pixel in bytes.chunks_exact(4) { out.extend_from_slice(&[pixel[2],pixel[1],pixel[0]]); }
    out
}
fn path(dir:&Path,(slot,frame):Key)->std::path::PathBuf {
    dir.join(format!("surface-{slot}-frame-{frame}.ppm"))
}
fn finish(c:&mut AsyncCoordinator<Vec<u8>>,jobs:&mut BTreeMap<Key,Work>,key:Key,
          client:ClientId,release:bool,io:(&mut impl BufRead,&mut impl Write),dir:&Path)->io::Result<()> {
    let (reader,writer)=io;
    let work=jobs.remove(&key).ok_or_else(invalid)?;
    if std::env::var_os("SUPRA_SERVER_RETAINED_SHM").is_some() {
        // Serialized C transport owns actual mapped references. Request
        // fresh bytes at completion, not a replay of the initial copy.
        writeln!(writer,"READ {}",work.ordinal)?;
        writer.flush()?;
        let mut bytes=vec![0;BYTES];
        reader.read_exact(&mut bytes)?;
        let actual=ppm(&bytes);
        assert_eq!(actual,std::fs::read(path(dir,key))?);
        std::fs::write(dir.join(format!("retained-{}-{}.ppm",key.0,key.1)),actual)?;
    }
    work.go.send(()).expect("worker waiting");
    let (lease,pixels)=work.worker.join().expect("worker completed");
    assert_eq!(lease.buffer(),work.buffer);
    assert_eq!(pixels,std::fs::read(path(dir,key))?);
    let result=c.complete(lease).unwrap();
    if release {
        assert_eq!(result,Completion::Release{client,object:work.object,buffer:work.buffer});
        writeln!(writer,"RELEASE 1 {}",work.object)?;
        println!("SUPRA_ASYNC_RELEASE_{}_{}",key.0,key.1);
    } else {
        assert_eq!(result,Completion::Retired{buffer:work.buffer});
        println!("SUPRA_ASYNC_RETIRE_{}_{}",key.0,key.1);
    }
    Ok(())
}
pub(super) fn events(reader:&mut impl BufRead,writer:&mut impl Write,dir:&Path)->io::Result<()> {
    let mut c=AsyncCoordinator::<Vec<u8>>::new(5,4);
    let mut client=None;
    let mut live=BTreeMap::<u32,Surface>::new();
    let mut buffers=BTreeMap::<u32,BufferId>::new();
    let mut jobs=BTreeMap::<Key,Work>::new();
    let mut ever=BTreeSet::new();
    let mut created=0u32;
    let mut retired=0;
    let mut ordinal=0;
    let mut disconnected=false;
    loop {
        let mut line=String::new();
        if reader.read_line(&mut line)?==0 {break;}
        let args:Vec<_>=line.split_whitespace().collect();
        match args.as_slice() {
            ["CONNECT","1"] if client.is_none()&&!disconnected=>{
                client=Some(c.connect().unwrap());
                println!("SUPRA_SURFACES_CONNECT");
            }
            ["BUFFER_DESTROY","1",object]=>{
                let owner=client.ok_or_else(invalid)?;
                let object=number(object)?;
                let id=buffers.remove(&object).ok_or_else(invalid)?;
                let pending=jobs.values().any(|w|w.buffer==id);
                assert_eq!(c.destroy_buffer(owner,object).unwrap(),if pending {Destroy::Deferred(id)} else {Destroy::Retired(id)});
                if pending {
                    assert_eq!(jobs[&(1,1)].buffer,id);
                    println!("SUPRA_ASYNC_DESTROY_DEFERRED_1_1");
                }
                retired+=1;
            }
            ["DISCONNECT","1"] if created==3&&live.len()==2=>{
                let owner=client.take().ok_or_else(invalid)?;
                assert_eq!(jobs.keys().copied().collect::<Vec<_>>(),vec![(2,2),(3,1)]);
                let result=c.disconnect(owner).unwrap();
                assert!(result.pending_callbacks.is_empty()&&result.committed_callbacks.is_empty());
                assert_eq!(result.windows.into_iter().collect::<BTreeSet<_>>(),live.values().map(|s|s.window).collect());
                let mut deferred=BTreeSet::new();
                let mut idle=BTreeSet::new();
                for disposition in result.buffers {
                    match disposition {Destroy::Deferred(id)=>{deferred.insert(id);},Destroy::Retired(id)=>{idle.insert(id);}}
                }
                assert_eq!(deferred,jobs.values().map(|w|w.buffer).collect());
                assert_eq!(idle.len(),1);
                assert_eq!(deferred.len()+idle.len(),buffers.len());
                assert_eq!(c.retained_buffers(),2);
                assert_eq!(c.active_uses(),2);
                println!("SUPRA_ASYNC_DISCONNECT_DEFERRED_2");
                finish(&mut c,&mut jobs,(2,2),owner,false,(reader,writer),dir)?;
                finish(&mut c,&mut jobs,(3,1),owner,false,(reader,writer),dir)?;
                assert_eq!((c.retained_buffers(),c.active_uses()),(0,0));
                assert!(c.coordinator().stacking().is_empty()&&c.coordinator().focus().is_none());
                buffers.clear();live.clear();disconnected=true;
                println!("SUPRA_SURFACES_DISCONNECT_2");
            }
            [event,"1",object,rest @ ..]=>{
                let owner=client.ok_or_else(invalid)?;
                let object=number(object)?;
                if *event=="CREATE"&&rest.is_empty() {
                    assert!(live.len()<2&&created<3&&!live.contains_key(&object));
                    let window=c.create(owner,object).unwrap();
                    assert!(ever.insert(window));
                    created+=1;
                    live.insert(object,Surface{slot:created,window,phase:0,frames:0});
                    println!("SUPRA_SURFACES_CREATE_{created}_OBJECT_{object}_WINDOW_{window}");
                } else if *event=="DESTROY"&&rest.is_empty() {
                    let a=live.remove(&object).ok_or_else(invalid)?;
                    assert_eq!((a.slot,a.phase,a.frames),(1,3,2));
                    assert!(c.destroy(owner,object).unwrap().is_empty());
                    assert!(c.coordinator().surface(a.window).is_none());
                    assert_eq!(c.active_uses(),1);
                    assert_eq!(live.len(),1);
                    println!("SUPRA_SURFACES_DESTROY_1");
                } else {
                    let a=live.get_mut(&object).ok_or_else(invalid)?;
                    match (*event,rest) {
                        ("INIT",[serial]) if a.phase==0=>{
                            assert!(c.commit(owner,object,None).unwrap().lease.is_none());
                            c.configure(a.window,number(serial)?,SIZE).unwrap();
                            a.phase=1;
                        }
                        ("ACK",[serial]) if a.phase==1=>{
                            c.acknowledge(owner,object,number(serial)?).unwrap();
                            a.phase=2;
                        }
                        ("MAP",[buffer,callback]) if a.phase==2&&a.frames<2=>{
                            let bobj=number(buffer)?;
                            let cb=u64::from(number(callback)?);
                            let mut bytes=vec![0;BYTES];reader.read_exact(&mut bytes)?;
                            let b=c.register_buffer(owner,bobj,bytes).unwrap();
                            assert!(buffers.insert(bobj,b).is_none());
                            c.attach(owner,object,Some(b)).unwrap();c.frame(owner,object,cb).unwrap();
                            let submission=c.commit(owner,object,Some(SIZE)).unwrap();
                            let lease=submission.lease.unwrap();
                            a.frames+=1;
                            let key=(a.slot,a.frames);
                            // Independent owned copy is ready; callback may
                            // be emitted while the worker still holds its lease.
                            std::fs::write(path(dir,key),ppm(lease.backing()))?;
                            let (go,wait)=mpsc::channel();
                            let worker=thread::spawn(move||{
                                wait.recv().expect("controlled worker completion");
                                let pixels=ppm(lease.backing());
                                (lease,pixels)
                            });
                            ordinal+=1;
                            assert!(jobs.insert(key,Work{object:bobj,buffer:b,ordinal,go,worker}).is_none());
                            assert_eq!(c.frame_ready(a.window,submission.committed.surface.generation,true).unwrap(),vec![cb]);
                            match key {
                                (1,1)|(2,1)|(2,2)=>{},
                                (1,2)=>{
                                    finish(&mut c,&mut jobs,(2,1),owner,true,(reader,writer),dir)?;
                                    finish(&mut c,&mut jobs,key,owner,true,(reader,writer),dir)?;
                                }
                                (3,1)=>{
                                    assert_ne!(jobs[&(1,1)].buffer,b);
                                    finish(&mut c,&mut jobs,(1,1),owner,false,(reader,writer),dir)?;
                                }
                                _=>unreachable!(),
                            }
                            println!("SUPRA_SURFACES_FRAME_{}_{}",key.0,key.1);
                        }
                        ("UNMAP",[]) if a.slot==1&&a.phase==2&&a.frames==2=>{
                            c.attach(owner,object,None).unwrap();
                            assert!(c.commit(owner,object,None).unwrap().lease.is_none());
                            assert!(!c.coordinator().window(a.window).unwrap().mapped());
                            a.phase=3;
                        }
                        _=>return Err(invalid()),
                    }
                }
            }
            _=>return Err(invalid()),
        }
        writer.write_all(b"OK\n")?;writer.flush()?;
    }
    if !disconnected||client.is_some()||created!=3||retired!=2||!live.is_empty()||!buffers.is_empty()||!jobs.is_empty() {return Err(invalid());}
    println!("SUPRA_SURFACES_COMPLETE");
    Ok(())
}
