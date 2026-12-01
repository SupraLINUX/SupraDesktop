//! Controlled two-connection lab. Canonical XdgIngress owns identity and
//! content. The bridge maps only server-assigned connection IDs and actual
//! surface IDs; no client-provided global identity or state duplication.
use super::{invalid,number,W,H,SIZE,BYTES};
use std::{collections::BTreeMap,io::{self,BufRead,Write},path::Path};
use supra_window::{WindowId,clients::ClientId,buffers::{BufferId,Completion},cpu_content::{Format,Layout,View,ingress::XdgIngress}};
use supra_render_cpu::presentation::{CpuPresentation,Placement};

mod scene;
mod pointer;
mod keyboard;

struct Connection {
    client:ClientId,
    object:u32,
    window:WindowId,
    phase:u8,
    frames:u32,
    buffers:BTreeMap<u32,BufferId>,
}

fn ppm(pixels:&[[u8;4]])->Vec<u8> {
    let mut result=format!("P6\n{W} {H}\n255\n").into_bytes();
    for p in pixels { result.extend_from_slice(&p[..3]); }
    result
}
fn placement(window:WindowId)->Placement { Placement{window,x:0,y:0,callback_eligible:true} }

pub(super) fn events(reader:&mut impl BufRead,writer:&mut impl Write,dir:&Path)->io::Result<()> {
    let mut ingress=XdgIngress::new(4*BYTES);
    let mut presenter=CpuPresentation::new(ingress.coordinator(),W,H,(W*H) as usize).unwrap();
    let mut scene=scene::Scene::new(&ingress,dir)?;
    let mut probe=std::env::var_os("SUPRA_SERVER_POINTER").map(|_|pointer::Probe::default());
    let mut keys=std::env::var_os("SUPRA_SERVER_KEYBOARD").map(|_|keyboard::Probe::default());
    let mut live=BTreeMap::<u32,Connection>::new();
    let mut created=0;
    let mut first_buffer=None;
    let mut disconnected=0;
    loop {
        let mut line=String::new();
        if reader.read_line(&mut line)?==0 { break; }
        let args:Vec<_>=line.split_whitespace().collect();
        let [event,id,rest @ ..]=args.as_slice() else { return Err(invalid()); };
        let id=number(id)?;
        if *event=="CONNECT" {
            let [object]=rest else { return Err(invalid()); };
            let object=number(object)?;
            if id!=created+1 || id>2 || (id==2 && live.get(&1).is_none_or(|a|a.frames!=1||a.object!=object)) {
                return Err(invalid());
            }
            let client=ingress.connect().unwrap();
            let window=ingress.create_toplevel(client,object).unwrap();
            assert!(live.values().all(|a|a.window!=window&&a.client!=client));
            live.insert(id,Connection{client,object,window,phase:0,frames:0,buffers:BTreeMap::new()});
            created+=1;
            println!("SUPRA_MULTI_CONNECT_{id}_OBJECT_{object}");
        } else if *event=="DISCONNECT" && rest.is_empty() {
            let a=live.remove(&id).ok_or_else(invalid)?;
            let result=ingress.disconnect(a.client).unwrap();
            assert!(result.pending_callbacks.is_empty()&&result.committed_callbacks.is_empty());
            if id==1 {
                assert_eq!((a.frames,a.phase),(1,2));
                assert_eq!(result.windows,vec![a.window]);
                assert_eq!(result.buffers.len(),1);
                assert!(ingress.coordinator().snapshot(a.window).is_none());
                let survivor=live.get(&2).ok_or_else(invalid)?;
                assert_eq!((survivor.frames,survivor.phase),(1,2));
                // Redraw the surviving retained pixels after disconnection.
                // No new client commit/callback may be consumed here.
                let frame=presenter.submit(ingress.coordinator(),&[placement(survivor.window)]).unwrap();
                assert_eq!(ppm(presenter.pixels(&frame.token).unwrap()),std::fs::read(dir.join("client-2-frame-1.ppm"))?);
                assert!(presenter.complete_ingress(&mut ingress,&frame.token).unwrap().is_empty());
                scene.capture(&mut ingress,None,survivor.window,scene::Shot::Retired,None,dir)?;
                if let Some(p)=&mut probe { p.retired(&ingress,a.window,survivor.window,writer)?; }
                if let Some(k)=&mut keys { k.retired(&ingress,a.window,survivor.window,writer)?; }
                println!("SUPRA_MULTI_DISCONNECT_1_SURVIVOR_EXACT");
            } else {
                assert_eq!((a.frames,a.phase),(2,4));
                assert!(result.windows.is_empty()&&result.buffers.is_empty());
                println!("SUPRA_MULTI_DISCONNECT_2");
            }
            disconnected+=1;
        } else {
            let lower=live.get(&1).map(|a|a.window);
            let a=live.get_mut(&id).ok_or_else(invalid)?;
            match (*event,rest) {
                ("INIT",[serial]) if a.phase==0 => {
                    ingress.commit(a.client,a.object,None).unwrap();
                    ingress.configure(a.window,number(serial)?,SIZE).unwrap();
                    a.phase=1;
                }
                ("ACK",[serial]) if a.phase==1 => {
                    ingress.acknowledge(a.client,a.object,number(serial)?).unwrap();
                    a.phase=2;
                }
                ("MAP",[buffer,callback]) if a.phase==2&&a.frames<2 => {
                    let object=number(buffer)?;
                    let callback=u64::from(number(callback)?);
                    if a.frames==0 {
                        if id==1 { first_buffer=Some(object); } else { assert_eq!(first_buffer,Some(object)); }
                    }
                    if id==1 { assert_eq!(a.frames,0); }
                    if id==2&&a.frames==1 { assert_eq!(disconnected,1); }
                    let b=ingress.register_buffer(a.client,object).unwrap();
                    assert!(a.buffers.insert(object,b).is_none());
                    let mut bytes=vec![0;BYTES];
                    reader.read_exact(&mut bytes)?;
                    ingress.attach(a.client,a.object,Some(b)).unwrap();
                    ingress.frame(a.client,a.object,callback).unwrap();
                    let commit=ingress.commit(a.client,a.object,Some(View{buffer:b,layout:Layout{width:W,height:H,stride:W as usize*4,offset:0,format:Format::Xrgb8888},bytes:&bytes})).unwrap();
                    assert_eq!(commit.release,Some(Completion::Release{client:a.client,object,buffer:b}));
                    let frame=presenter.submit(ingress.coordinator(),&[placement(a.window)]).unwrap();
                    a.frames+=1;
                    std::fs::write(dir.join(format!("client-{id}-frame-{}.ppm",a.frames)),ppm(presenter.pixels(&frame.token).unwrap()))?;
                    if id==2 {
                        // Per-client fixture is independently captured, but
                        // only the actual multi-window scene consumes callback.
                        presenter.discard(&frame.token).unwrap();
                        if a.frames==1 {
                            assert!(lower.is_some());
                            scene.capture(&mut ingress,lower,a.window,scene::Shot::Stacked,Some(callback),dir)?;
                            if let Some(k)=&mut keys { k.stacked(&ingress,lower.unwrap(),a.window,writer)?; }
                            scene.capture(&mut ingress,lower,a.window,scene::Shot::Reversed,None,dir)?;
                            if let Some(k)=&mut keys { k.reversed(&ingress,lower.unwrap(),a.window,writer)?; }
                            if let Some(p)=&mut probe {
                                p.cross(&ingress,lower.unwrap(),a.window,writer)?;
                                if let Some(k)=&mut keys { k.crossed(&ingress,lower.unwrap(),a.window,writer)?; }
                                p.regrab(&ingress,lower.unwrap(),a.window,writer)?;
                            }
                        } else {
                            assert!(lower.is_none());
                            scene.capture(&mut ingress,None,a.window,scene::Shot::Updated,Some(callback),dir)?;
                        }
                    } else {
                        assert_eq!(presenter.complete_ingress(&mut ingress,&frame.token).unwrap(),vec![(a.window,vec![callback])]);
                    }
                    println!("SUPRA_MULTI_FRAME_{id}_{}",a.frames);
                }
                ("UNMAP",[]) if id==2&&a.phase==2&&a.frames==2 => {
                    if let Some(p)=&mut probe { p.unmap(a.window,writer)?; }
                    ingress.attach(a.client,a.object,None).unwrap();
                    ingress.commit(a.client,a.object,None).unwrap();
                    assert!(ingress.coordinator().snapshot(a.window).is_none());
                    assert_eq!(supra_window::input::keyboard_target(ingress.coordinator()),None);
                    if let Some(k)=&mut keys { k.unmapped(&ingress,a.window,writer)?; }
                    std::fs::write(dir.join("input-unmapped.txt"),b"focus=none\n")?;
                    a.phase=3;
                }
                ("DESTROY",[]) if id==2&&a.phase==3 => {
                    assert!(ingress.destroy(a.client,a.object).unwrap().is_empty());
                    for (object,_) in std::mem::take(&mut a.buffers) { ingress.destroy_buffer(a.client,object).unwrap(); }
                    a.phase=4;
                }
                _=>return Err(invalid()),
            }
        }
        writer.write_all(b"OK\n")?;
        writer.flush()?;
    }
    if created!=2||disconnected!=2||!live.is_empty() { return Err(invalid()); }
    scene.finish()?;
    println!("SUPRA_MULTI_COMPLETE");
    Ok(())
}
