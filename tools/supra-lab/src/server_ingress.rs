//! Test-only server-side bridge. The C child owns real Wayland resources;
//! this module owns the canonical role, retained content and frame scheduler.
use std::{collections::BTreeMap,io::{self,BufRead,BufReader,Write},path::Path,process::{Command,Stdio}};
use supra_window::{Size,buffers::Completion,cpu_content::{Format,Layout,View,ingress::XdgIngress}};
use supra_render_cpu::presentation::{CpuPresentation,Placement};
mod host;
mod optics;
mod multi;
mod reconnect;
mod multisurface;
mod async_buffers;

const W:u32=160;
const H:u32=96;
const SIZE:Size=Size{width:W,height:H};
const BYTES:usize=W as usize*H as usize*4;

fn invalid()->io::Error { io::Error::new(io::ErrorKind::InvalidData,"Unexpected server bridge event") }
fn number(s:&str)->io::Result<u32> { s.parse().map_err(|_|invalid()) }

fn events(reader:&mut impl BufRead,writer:&mut impl Write,dir:&Path)->io::Result<()> {
    let mut ingress=XdgIngress::new(4*BYTES);
    let client=ingress.connect().unwrap();
    let window=ingress.create_toplevel(client,1).unwrap();
    let mut presenter=CpuPresentation::new(ingress.coordinator(),W,H,(W*H) as usize).unwrap();
    let mut optical=optics::Integrated::from_environment(&mut ingress,dir)?;
    let remap=std::env::var_os("SUPRA_SERVER_LIFECYCLE").is_some();
    let mut last_serial=None;
    let mut phase=0;
    let mut frames=0;
    let mut buffers=BTreeMap::new();
    loop {
        let mut line=String::new();
        if reader.read_line(&mut line)?==0 { break; }
        let args:Vec<_>=line.split_whitespace().collect();
        match args.as_slice() {
            ["INIT",serial] if phase==0 => {
                ingress.commit(client,1,None).unwrap();
                let serial=number(serial)?;
                assert_ne!(last_serial,Some(serial));
                last_serial=Some(serial);
                ingress.configure(window,serial,SIZE).unwrap();
                phase=1;
            }
            ["ACK",serial] if phase==1 => {
                ingress.acknowledge(client,1,number(serial)?).unwrap();
                phase=2;
            }
            ["MAP",buffer,callback] if phase==2 && frames<2 => {
                let object=number(buffer)?;
                let callback=u64::from(number(callback)?);
                let id=if let Some(&id)=buffers.get(&object) {
                    assert!(remap && frames==1);
                    id
                } else {
                    assert!(!remap || frames==0);
                    let id=ingress.register_buffer(client,object).unwrap();
                    buffers.insert(object,id);
                    id
                };
                let mut bytes=vec![0;BYTES];
                reader.read_exact(&mut bytes)?;
                ingress.attach(client,1,Some(id)).unwrap();
                ingress.frame(client,1,callback).unwrap();
                let commit=ingress.commit(client,1,Some(View{buffer:id,
                    layout:Layout{width:W,height:H,stride:W as usize*4,offset:0,format:Format::Xrgb8888},
                    bytes:&bytes})).unwrap();
                assert_eq!(commit.release,Some(Completion::Release{client,object,buffer:id}));
                let frame=presenter.submit(ingress.coordinator(),&[Placement{
                    window,x:0,y:0,callback_eligible:true}]).unwrap();
                let mut ppm=format!("P6\n{W} {H}\n255\n").into_bytes();
                for p in presenter.pixels(&frame.token).unwrap() { ppm.extend_from_slice(&p[..3]); }
                frames+=1;
                std::fs::write(dir.join(format!("received-{frames}.ppm")),ppm)?;
                if let Some(optical)=&mut optical {
                    // Raw import is checked independently but only the real
                    // optical output boundary may consume the client callback.
                    presenter.discard(&frame.token).unwrap();
                    optical.frame(&mut ingress,window,callback,frames,dir)?;
                } else {
                    assert_eq!(presenter.complete_ingress(&mut ingress,&frame.token).unwrap(),vec![(window,vec![callback])]);
                }
                println!("SUPRA_SERVER_FRAME_{frames}_COMPLETE");
            }
            ["UNMAP"] if phase==2 && (frames==2 || (remap && frames==1)) => {
                ingress.attach(client,1,None).unwrap();
                ingress.commit(client,1,None).unwrap();
                assert!(ingress.coordinator().snapshot(window).is_none());
                phase=if frames==1 { 0 } else { 3 };
                if frames==1 { println!("SUPRA_SERVER_REMAP_REQUIRED"); }
            }
            ["DESTROY"] if phase==3 => {
                assert!(ingress.destroy(client,1).unwrap().is_empty());
                for (object,_) in std::mem::take(&mut buffers) { ingress.destroy_buffer(client,object).unwrap(); }
                assert!(ingress.disconnect(client).unwrap().windows.is_empty());
                phase=4;
            }
            _=>return Err(invalid()),
        }
        writer.write_all(b"OK\n")?;
        writer.flush()?;
    }
    if phase!=4 || frames!=2 { return Err(invalid()); }
    if let Some(optical)=optical { optical.finish()?; }
    println!("SUPRA_SERVER_ROLE_RETIRED");
    Ok(())
}

pub fn run(helper:&Path,dir:&Path)->io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let mut child=Command::new(helper).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn()?;
    let mut writer=child.stdin.take().expect("piped stdin");
    let mut reader=BufReader::new(child.stdout.take().expect("piped stdout"));
    let result=if std::env::var_os("SUPRA_SERVER_ASYNC_BUFFERS").is_some() {
        async_buffers::events(&mut reader,&mut writer,dir)
    } else if std::env::var_os("SUPRA_SERVER_MULTISURFACE").is_some() {
        multisurface::events(&mut reader,&mut writer,dir)
    } else if std::env::var_os("SUPRA_SERVER_RECONNECT").is_some() {
        reconnect::events(&mut reader,&mut writer,dir)
    } else if std::env::var_os("SUPRA_SERVER_MULTI").is_some() {
        multi::events(&mut reader,&mut writer,dir)
    } else {
        events(&mut reader,&mut writer,dir)
    };
    drop(writer);
    if result.is_err() { let _=child.kill(); }
    let status=child.wait()?;
    result?;
    if !status.success() { return Err(io::Error::other(format!("Server helper exited {status}"))); }
    Ok(())
}
