//! Bounded real reconnect fixture; not a general compositor event loop.
//! Connection IDs belong to the C transport, canonical window IDs to Rust.
use super::{invalid,number,W,H,SIZE,BYTES};
use std::{collections::{BTreeMap,BTreeSet},io::{self,BufRead,Write},path::Path};
use supra_window::{WindowId,clients::ClientId,buffers::{BufferId,Completion},cpu_content::{Format,Layout,View,ingress::XdgIngress}};
use supra_render_cpu::presentation::{CpuPresentation,Placement};
mod seat;

struct Connection {
    client:ClientId,object:u32,window:WindowId,phase:u8,frames:u32,
    buffers:BTreeMap<u32,BufferId>,
}
fn placement(window:WindowId)->Placement { Placement{window,x:0,y:0,callback_eligible:true} }
pub(super) fn events(reader:&mut impl BufRead,writer:&mut impl Write,dir:&Path)->io::Result<()> {
    let mut ingress=XdgIngress::new(8*BYTES);
    let mut presenter=CpuPresentation::new(ingress.coordinator(),W,H,(W*H) as usize).unwrap();
    let mut live=BTreeMap::<u32,Connection>::new();
    let mut probe=std::env::var_os("SUPRA_SERVER_RECONNECT_SEAT").map(|_|seat::Probe::default());
    let mut all_windows=BTreeSet::new();
    let mut all_clients=BTreeSet::new();
    let mut created=0;
    let mut retired=BTreeSet::new();
    let mut peak=0;
    loop {
        let mut line=String::new();
        if reader.read_line(&mut line)?==0 { break; }
        let args:Vec<_>=line.split_whitespace().collect();
        let [event,id,rest @ ..]=args.as_slice() else { return Err(invalid()); };
        let id=number(id)?;
        match (*event,rest) {
            ("CONNECT",[object])=>{
                let object=number(object)?;
                if id!=created+1||id>4||live.len()>=3 { return Err(invalid()); }
                let client=ingress.connect().unwrap();
                let window=ingress.create_toplevel(client,object).unwrap();
                assert!(all_windows.insert(window)&&all_clients.insert(client));
                live.insert(id,Connection{client,object,window,phase:0,frames:0,buffers:BTreeMap::new()});
                created+=1;
                peak=peak.max(live.len());
                println!("SUPRA_RECONNECT_CONNECT_{id}_OBJECT_{object}_WINDOW_{window}");
            }
            ("DISCONNECT",[])=>{
                let a=live.remove(&id).ok_or_else(invalid)?;
                let result=ingress.disconnect(a.client).unwrap();
                assert!(result.pending_callbacks.is_empty()&&result.committed_callbacks.is_empty());
                if matches!(id,1|3) {
                    assert_eq!((a.phase,a.frames),(2,1));
                    assert_eq!(result.windows,vec![a.window]);
                    assert_eq!(result.buffers.len(),1);
                } else {
                    assert_eq!((a.phase,a.frames),(4,2));
                    assert!(result.windows.is_empty()&&result.buffers.is_empty());
                }
                assert!(ingress.coordinator().snapshot(a.window).is_none());
                assert_ne!(ingress.coordinator().focus(),Some(a.window));
                assert!(retired.insert(id));
                if let Some(p)=&mut probe { p.retired(&mut ingress,&live,id,a.window,writer)?; }
                for (&sid,s) in &live {
                    assert_eq!((s.phase,s.frames),(2,1));
                    let frame=presenter.submit(ingress.coordinator(),&[placement(s.window)]).unwrap();
                    let mut ppm=format!("P6\n{W} {H}\n255\n").into_bytes();
                    for pixel in presenter.pixels(&frame.token).unwrap() { ppm.extend_from_slice(&pixel[..3]); }
                    assert_eq!(ppm,std::fs::read(dir.join(format!("client-{sid}-frame-1.ppm")))?);
                    assert!(presenter.complete_ingress(&mut ingress,&frame.token).unwrap().is_empty());
                    std::fs::write(dir.join(format!("retired-{id}-survivor-{sid}.ppm")),ppm)?;
                }
                println!("SUPRA_RECONNECT_RETIRED_{id}_LIVE_{}",live.len());
            }
            _=>{
                let a=live.get_mut(&id).ok_or_else(invalid)?;
                match (*event,rest) {
                    ("INIT",[serial]) if a.phase==0=>{
                        ingress.commit(a.client,a.object,None).unwrap();
                        ingress.configure(a.window,number(serial)?,SIZE).unwrap();
                        a.phase=1;
                    }
                    ("ACK",[serial]) if a.phase==1=>{
                        ingress.acknowledge(a.client,a.object,number(serial)?).unwrap();
                        a.phase=2;
                    }
                    ("MAP",[buffer,callback]) if a.phase==2&&a.frames<2=>{
                        let object=number(buffer)?;
                        let callback=u64::from(number(callback)?);
                        let b=ingress.register_buffer(a.client,object).unwrap();
                        assert!(a.buffers.insert(object,b).is_none());
                        let mut bytes=vec![0;BYTES];
                        reader.read_exact(&mut bytes)?;
                        ingress.attach(a.client,a.object,Some(b)).unwrap();
                        ingress.frame(a.client,a.object,callback).unwrap();
                        let commit=ingress.commit(a.client,a.object,Some(View{buffer:b,layout:Layout{width:W,height:H,stride:W as usize*4,offset:0,format:Format::Xrgb8888},bytes:&bytes})).unwrap();
                        assert_eq!(commit.release,Some(Completion::Release{client:a.client,object,buffer:b}));
                        let frame=presenter.submit(ingress.coordinator(),&[placement(a.window)]).unwrap();
                        let mut ppm=format!("P6\n{W} {H}\n255\n").into_bytes();
                        for pixel in presenter.pixels(&frame.token).unwrap() { ppm.extend_from_slice(&pixel[..3]); }
                        a.frames+=1;
                        std::fs::write(dir.join(format!("client-{id}-frame-{}.ppm",a.frames)),ppm)?;
                        assert_eq!(presenter.complete_ingress(&mut ingress,&frame.token).unwrap(),vec![(a.window,vec![callback])]);
                        println!("SUPRA_RECONNECT_FRAME_{id}_{}",a.frames);
                    }
                    ("UNMAP",[]) if a.phase==2&&a.frames==2=>{
                        ingress.attach(a.client,a.object,None).unwrap();
                        ingress.commit(a.client,a.object,None).unwrap();
                        assert!(ingress.coordinator().snapshot(a.window).is_none());
                        a.phase=3;
                    }
                    ("DESTROY",[]) if a.phase==3=>{
                        assert!(ingress.destroy(a.client,a.object).unwrap().is_empty());
                        for (object,_) in std::mem::take(&mut a.buffers) { ingress.destroy_buffer(a.client,object).unwrap(); }
                        a.phase=4;
                    }
                    _=>return Err(invalid()),
                }
            }
        }
        if let Some(p)=&mut probe {
            match *event {
                "MAP" if live[&id].frames==1 => p.mapped(&mut ingress,&live,id,writer)?,
                "UNMAP" => p.unmapped(&ingress,&live,id,writer)?,
                _=>{},
            }
        }
        writer.write_all(b"OK\n")?;
        writer.flush()?;
    }
    if created!=4||retired.len()!=4||peak!=3||!live.is_empty() { return Err(invalid()); }
    assert!(ingress.coordinator().stacking().is_empty());
    println!("SUPRA_RECONNECT_COMPLETE");
    Ok(())
}
