//! Integrated test-only optical output. Real client is the lower backdrop;
//! a trusted transparent synthetic pane exercises the material over it.
use std::{io::{self,BufRead,BufReader,Write},path::Path,process::{Child,ChildStdin,ChildStdout,Command,Stdio}};
use supra_geometry::Corner;
use supra_glass::material::Material;
use supra_render_cpu::{SignedPlaced,optical::{Glass,SignedOpticalLayer,compose_signed},
    presentation::{OpticalPlacement,OpticalPresentation,Placement}};
use supra_window::{Size,WindowId,cpu_content::{Format,Layout,View,ingress::XdgIngress}};

use super::{W,H};

struct Host {
    child:Child,
    input:ChildStdin,
    output:BufReader<ChildStdout>,
    capture:std::ffi::OsString,
}
impl Host {
    fn start(helper:&Path,dir:&Path)->io::Result<Self> {
        let capture=std::env::var_os("SUPRA_SERVER_CAPTURE").ok_or_else(||io::Error::other("Missing private capture helper"))?;
        let mut child=Command::new(helper).env("WAYLAND_DISPLAY","supra-optical-output")
            .env("WAYLAND_DEBUG","client").stdin(Stdio::piped()).stdout(Stdio::piped())
            .stderr(std::fs::File::create(dir.join("output.trace"))?).spawn()?;
        let input=child.stdin.take().expect("piped");
        let output=BufReader::new(child.stdout.take().expect("piped"));
        Ok(Self{child,input,output,capture})
    }
    fn expect(&mut self,expected:&str)->io::Result<()> {
        let mut line=String::new();
        self.output.read_line(&mut line)?;
        if line!=format!("{expected}\n") { return Err(io::Error::other(format!("Expected {expected}, got {line:?}"))); }
        Ok(())
    }
    fn present(&mut self,pixels:&[[u8;4]],n:u32,dir:&Path)->io::Result<()> {
        let rgba:Vec<u8>=pixels.iter().flatten().copied().collect();
        self.input.write_all(&rgba)?;
        self.input.flush()?;
        self.expect(&format!("FRAME {n}"))?;
        let status=Command::new("bash").arg(&self.capture).arg(dir).arg(n.to_string())
            .env("WAYLAND_DISPLAY","supra-optical-output").env_remove("WAYLAND_DEBUG")
            .stdin(Stdio::null()).stdout(Stdio::null()).status()?;
        if !status.success() { return Err(io::Error::other("Host capture failed")); }
        self.input.write_all(b"A")?;
        self.input.flush()
    }
    fn finish(&mut self)->io::Result<()> {
        self.expect("RELEASE 2")?;
        if !self.child.wait()?.success() { return Err(io::Error::other("Output client failed")); }
        Ok(())
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(),Ok(None)) { let _=self.child.kill(); let _=self.child.wait(); }
    }
}

pub(super) struct Integrated {
    pane:WindowId,
    material:Glass,
    presenter:OpticalPresentation,
    host:Host,
}
impl Integrated {
    pub(super) fn from_environment(c:&mut XdgIngress,dir:&Path)->io::Result<Option<Self>> {
        let Some(helper)=std::env::var_os("SUPRA_SERVER_OUTPUT_HELPER") else { return Ok(None); };
        let (w,h)=(84,54);
        let client=c.connect().unwrap();
        let pane=c.create_toplevel(client,1).unwrap();
        c.commit(client,1,None).unwrap();
        c.configure(pane,1,Size{width:w,height:h}).unwrap();
        c.acknowledge(client,1,1).unwrap();
        let buffer=c.register_buffer(client,2).unwrap();
        c.attach(client,1,Some(buffer)).unwrap();
        c.commit(client,1,Some(View{buffer,layout:Layout{width:w,height:h,
            stride:w as usize*4,offset:0,format:Format::Argb8888},bytes:&vec![0;w as usize*h as usize*4]})).unwrap();
        let material=Glass{sigma:2.0,radius:14.0,corner:Corner::BezierG2,
            material:Material::new(10.0,8.0,1.0,[1.44,1.5,1.56],[0.8;3],0.08).unwrap(),reflection:[0.9;3]};
        Ok(Some(Self{pane,material,presenter:OpticalPresentation::new(c.coordinator(),W,H).unwrap(),
            host:Host::start(Path::new(&helper),dir)?}))
    }

    pub(super) fn frame(&mut self,c:&mut XdgIngress,window:WindowId,callback:u64,n:u32,dir:&Path)->io::Result<()> {
        let scene=[
            OpticalPlacement{placement:Placement{window,x:0,y:0,callback_eligible:true},glass:None},
            OpticalPlacement{placement:Placement{window:self.pane,x:25,y:18,callback_eligible:false},glass:Some(self.material)},
        ];
        let oracle_layers:Vec<_>=scene.iter().map(|s|SignedOpticalLayer{
            placed:SignedPlaced{x:s.placement.x,y:s.placement.y,
                snapshot:c.coordinator().snapshot(s.placement.window).unwrap()},glass:s.glass}).collect();
        let expected=compose_signed(W,H,&oracle_layers).unwrap();
        let submission=self.presenter.submit(c.coordinator(),&scene).unwrap();
        assert!(submission.work.optical_pixels>0);
        let pixels=self.presenter.pixels(&submission.token).unwrap();
        assert_eq!(pixels,expected.as_slice());
        let mut ppm=format!("P6\n{W} {H}\n255\n").into_bytes();
        for p in pixels { assert_eq!(p[3],255); ppm.extend_from_slice(&p[..3]); }
        std::fs::write(dir.join(format!("nested-frame-{n}.ppm")),ppm)?;
        self.host.present(pixels,n,dir)?;
        assert_eq!(self.presenter.complete_ingress(c,&submission.token).unwrap(),vec![(window,vec![callback])]);
        Ok(())
    }
    pub(super) fn finish(mut self)->io::Result<()> { self.host.finish() }
}
