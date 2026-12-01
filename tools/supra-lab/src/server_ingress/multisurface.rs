//! One actual connection, independent toplevel lifetimes, no seat.
use super::{invalid,number,W,H,SIZE,BYTES};
use std::{collections::{BTreeMap,BTreeSet},io::{self,BufRead,Write},path::Path};
use supra_window::{WindowId,buffers::{BufferId,Completion},cpu_content::{Format,Layout,View,ingress::XdgIngress}};
use supra_render_cpu::presentation::{CpuPresentation,Placement};

struct Surface {
    slot:u32,window:WindowId,phase:u8,frames:u32,buffers:BTreeMap<u32,BufferId>,
}
fn placement(window:WindowId)->Placement { Placement{window,x:0,y:0,callback_eligible:true} }
fn ppm(data:&[[u8;4]])->Vec<u8> {
    let mut result=format!("P6\n{W} {H}\n255\n").into_bytes();
    for p in data { result.extend_from_slice(&p[..3]); }
    result
}

pub(super) fn events(reader:&mut impl BufRead,writer:&mut impl Write,dir:&Path)->io::Result<()> {
    let mut ingress=XdgIngress::new(8*BYTES);
    let mut presenter=CpuPresentation::new(ingress.coordinator(),W,H,(W*H) as usize).unwrap();
    let mut client=None;
    let mut live=BTreeMap::<u32,Surface>::new();
    let mut ever=BTreeSet::new();
    let mut created=0;
    let mut disconnected=false;
    loop {
        let mut line=String::new();
        if reader.read_line(&mut line)?==0 { break; }
        let args:Vec<_>=line.split_whitespace().collect();
        match args.as_slice() {
            ["CONNECT","1"] if client.is_none()&&!disconnected=>{
                client=Some(ingress.connect().unwrap());
                println!("SUPRA_SURFACES_CONNECT");
            }
            ["DISCONNECT","1"] if created==3&&live.len()==2=>{
                let result=ingress.disconnect(client.take().ok_or_else(invalid)?).unwrap();
                assert!(result.pending_callbacks.is_empty()&&result.committed_callbacks.is_empty());
                let expected:BTreeSet<_>=live.values().map(|a|a.window).collect();
                assert_eq!(result.windows.into_iter().collect::<BTreeSet<_>>(),expected);
                assert_eq!(result.buffers.len(),3);
                for window in expected { assert!(ingress.coordinator().snapshot(window).is_none()); }
                assert!(ingress.coordinator().stacking().is_empty()&&ingress.coordinator().focus().is_none());
                live.clear();
                disconnected=true;
                println!("SUPRA_SURFACES_DISCONNECT_2");
            }
            [event,"1",object,rest @ ..]=>{
                let c=client.ok_or_else(invalid)?;
                let object=number(object)?;
                if *event=="CREATE"&&rest.is_empty() {
                    if live.len()>=2||created>=3||live.contains_key(&object) { return Err(invalid()); }
                    let window=ingress.create_toplevel(c,object).unwrap();
                    assert!(ever.insert(window));
                    created+=1;
                    live.insert(object,Surface{slot:created,window,phase:0,frames:0,buffers:BTreeMap::new()});
                    println!("SUPRA_SURFACES_CREATE_{created}_OBJECT_{object}_WINDOW_{window}");
                } else if *event=="DESTROY"&&rest.is_empty() {
                    let a=live.remove(&object).ok_or_else(invalid)?;
                    assert_eq!((a.slot,a.phase,a.frames),(1,3,2));
                    assert!(ingress.destroy(c,object).unwrap().is_empty());
                    for buffer in a.buffers.into_keys() { ingress.destroy_buffer(c,buffer).unwrap(); }
                    assert!(ingress.coordinator().snapshot(a.window).is_none());
                    assert_eq!(live.len(),1);
                    let b=live.values().next().unwrap();
                    assert_eq!((b.slot,b.frames),(2,1));
                    let frame=presenter.submit(ingress.coordinator(),&[placement(b.window)]).unwrap();
                    let pixels=ppm(presenter.pixels(&frame.token).unwrap());
                    assert_eq!(pixels,std::fs::read(dir.join("surface-2-frame-1.ppm"))?);
                    assert!(presenter.complete_ingress(&mut ingress,&frame.token).unwrap().is_empty());
                    std::fs::write(dir.join("survivor-after-surface-destroy.ppm"),pixels)?;
                    println!("SUPRA_SURFACES_DESTROY_1_SURVIVOR_EXACT");
                } else {
                    let a=live.get_mut(&object).ok_or_else(invalid)?;
                    match (*event,rest) {
                        ("INIT",[serial]) if a.phase==0=>{
                            ingress.commit(c,object,None).unwrap();
                            ingress.configure(a.window,number(serial)?,SIZE).unwrap();
                            a.phase=1;
                        }
                        ("ACK",[serial]) if a.phase==1=>{
                            ingress.acknowledge(c,object,number(serial)?).unwrap();
                            a.phase=2;
                        }
                        ("MAP",[buffer,callback]) if a.phase==2&&a.frames<2=>{
                            let bobj=number(buffer)?;
                            let cb=u64::from(number(callback)?);
                            let b=ingress.register_buffer(c,bobj).unwrap();
                            assert!(a.buffers.insert(bobj,b).is_none());
                            let mut bytes=vec![0;BYTES];reader.read_exact(&mut bytes)?;
                            ingress.attach(c,object,Some(b)).unwrap();
                            ingress.frame(c,object,cb).unwrap();
                            let result=ingress.commit(c,object,Some(View{buffer:b,layout:Layout{width:W,height:H,stride:W as usize*4,offset:0,format:Format::Xrgb8888},bytes:&bytes})).unwrap();
                            assert_eq!(result.release,Some(Completion::Release{client:c,object:bobj,buffer:b}));
                            let frame=presenter.submit(ingress.coordinator(),&[placement(a.window)]).unwrap();
                            a.frames+=1;
                            std::fs::write(dir.join(format!("surface-{}-frame-{}.ppm",a.slot,a.frames)),ppm(presenter.pixels(&frame.token).unwrap()))?;
                            assert_eq!(presenter.complete_ingress(&mut ingress,&frame.token).unwrap(),vec![(a.window,vec![cb])]);
                            println!("SUPRA_SURFACES_FRAME_{}_{}",a.slot,a.frames);
                        }
                        ("UNMAP",[]) if a.slot==1&&a.phase==2&&a.frames==2=>{
                            ingress.attach(c,object,None).unwrap();
                            ingress.commit(c,object,None).unwrap();
                            assert!(ingress.coordinator().snapshot(a.window).is_none());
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
    if !disconnected||client.is_some()||created!=3||!live.is_empty() { return Err(invalid()); }
    println!("SUPRA_SURFACES_COMPLETE");
    Ok(())
}
