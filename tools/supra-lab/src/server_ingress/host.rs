//! Shared private Weston output transport for both optical and multi-window labs.
use std::{io::{self,BufRead,BufReader,Write},path::Path,process::{Child,ChildStdin,ChildStdout,Command,Stdio}};

pub(super) struct Host {
    child:Child,
    input:ChildStdin,
    output:BufReader<ChildStdout>,
    capture:std::ffi::OsString,
    frames:u32,
    presented:u32,
}
impl Host {
    pub(super) fn from_environment(dir:&Path,frames:u32)->io::Result<Option<Self>> {
        let Some(helper)=std::env::var_os("SUPRA_SERVER_OUTPUT_HELPER") else { return Ok(None); };
        Self::start(Path::new(&helper),dir,frames).map(Some)
    }
    fn start(helper:&Path,dir:&Path,frames:u32)->io::Result<Self> {
        assert!(matches!(frames,2|4));
        let capture=std::env::var_os("SUPRA_SERVER_CAPTURE").ok_or_else(||io::Error::other("Missing private capture helper"))?;
        let mut child=Command::new(helper).env("WAYLAND_DISPLAY","supra-optical-output")
            .env("WAYLAND_DEBUG","client").env("SUPRA_HOST_FRAME_COUNT",frames.to_string())
            .env_remove("SUPRA_SERVER_LIFECYCLE").stdin(Stdio::piped()).stdout(Stdio::piped())
            .stderr(std::fs::File::create(dir.join("output.trace"))?).spawn()?;
        let input=child.stdin.take().expect("piped");
        let output=BufReader::new(child.stdout.take().expect("piped"));
        Ok(Self{child,input,output,capture,frames,presented:0})
    }
    fn expect(&mut self,expected:&str)->io::Result<()> {
        let mut line=String::new();
        self.output.read_line(&mut line)?;
        if line!=format!("{expected}\n") { return Err(io::Error::other(format!("Expected {expected}, got {line:?}"))); }
        Ok(())
    }
    pub(super) fn present(&mut self,pixels:&[[u8;4]],n:u32,dir:&Path)->io::Result<()> {
        assert_eq!(n,self.presented+1);
        assert!(n<=self.frames);
        let rgba:Vec<u8>=pixels.iter().flatten().copied().collect();
        self.input.write_all(&rgba)?;
        self.input.flush()?;
        self.expect(&format!("FRAME {n}"))?;
        let status=Command::new("bash").arg(&self.capture).arg(dir).arg(n.to_string())
            .env("WAYLAND_DISPLAY","supra-optical-output").env_remove("WAYLAND_DEBUG")
            .stdin(Stdio::null()).stdout(Stdio::null()).status()?;
        if !status.success() { return Err(io::Error::other("Host capture failed")); }
        self.input.write_all(b"A")?;
        self.input.flush()?;
        self.presented=n;
        Ok(())
    }
    pub(super) fn finish(&mut self)->io::Result<()> {
        assert_eq!(self.presented,self.frames);
        self.expect(&format!("RELEASE {}",self.frames))?;
        if !self.child.wait()?.success() { return Err(io::Error::other("Output client failed")); }
        Ok(())
    }
}
impl Drop for Host {
    fn drop(&mut self) {
        if matches!(self.child.try_wait(),Ok(None)) { let _=self.child.kill(); let _=self.child.wait(); }
    }
}

