//! Private subprocess adapter to the GLES candidate; no FFI in Rust.
use std::{fs,io::{self,Write,BufRead,BufReader},path::{Path,PathBuf},
    process::{Command,Child,ChildStdin,Stdio},sync::mpsc::{self,Receiver},
    thread,time::{Duration,Instant}};
use supra_render_cpu::Placed;
use supra_window::{cpu_content::Format,surface::Transform};

fn word(w:&mut impl Write,v:u32)->io::Result<()> { w.write_all(&v.to_le_bytes()) }
fn prepare(out:&Path,number:usize,placements:&[Placed])->Result<(PathBuf,PathBuf),String>{
    if placements.len()>8{return Err("EGL fixture layer bound".into());}
    let input=out.join(format!("egl-input-{number}.bin"));
    let output=out.join(format!("egl-frame-{number}.rgba"));
    let mut file=fs::File::create(&input).map_err(|e|e.to_string())?;
    word(&mut file,0x314c4753).and_then(|_|word(&mut file,placements.len() as u32)).map_err(|e|e.to_string())?;
    for p in placements{
        let s=&p.snapshot;let l=s.content.layout();
        if s.state.scale!=1||s.state.transform!=Transform::Normal||l.offset!=0||
            l.width>256||l.height>256||l.stride!=l.width as usize*4||
            s.content.bytes().len()!=l.stride*l.height as usize{return Err("unsupported EGL fixture layout".into());}
        for value in [p.x,p.y,l.width,l.height,u32::from(l.format==Format::Argb8888)]{
            word(&mut file,value).map_err(|e|e.to_string())?;
        }
        file.write_all(s.content.bytes()).map_err(|e|e.to_string())?;
    }
    file.flush().map_err(|e|e.to_string())?;drop(file);
    Ok((input,output))
}
pub(super) fn render(worker:&Path,out:&Path,number:usize,placements:&[Placed])->Result<Vec<u8>,String>{
    let (input,output)=prepare(out,number,placements)?;
    let result=Command::new(worker).arg(&input).arg(&output).output().map_err(|e|e.to_string())?;
    fs::write(out.join(format!("egl-frame-{number}.log")),&result.stderr).map_err(|e|e.to_string())?;
    let log=String::from_utf8_lossy(&result.stderr);
    if !result.status.success()||!log.contains("EGL_LAB_COMPLETE")||!log.to_lowercase().contains("llvmpipe"){
        return Err(format!("required software EGL candidate failed: {log}"));
    }
    fs::read(output).map_err(|e|e.to_string())
}

/// One bounded private EGL process per compositor session. No client controls
/// its command stream or paths. A failed/timed-out worker is never silently
/// replaced by the CPU oracle; Drop kills and reaps the child on every error.
pub(super) struct Session{
    child:Child, input:ChildStdin, replies:Receiver<String>, out:PathBuf, next:usize,
}
impl Session{
    pub(super) fn new(worker:&Path,out:&Path)->Result<Self,String>{
        let log=fs::File::create(out.join("egl-session.log")).map_err(|e|e.to_string())?;
        let mut child=Command::new(worker).arg("--session").arg(out)
            .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::from(log))
            .spawn().map_err(|e|e.to_string())?;
        let input=child.stdin.take().expect("piped stdin");
        let output=child.stdout.take().expect("piped stdout");
        let (tx,replies)=mpsc::sync_channel(1);
        thread::spawn(move||{
            for line in BufReader::new(output).lines(){
                let Ok(line)=line else{break};
                if tx.send(line).is_err(){break;}
            }
        });
        let session=Self{child,input,replies,out:out.to_owned(),next:1};
        session.expect("READY")?;
        let log=fs::read_to_string(out.join("egl-session.log")).map_err(|e|e.to_string())?;
        if !log.to_lowercase().contains("llvmpipe"){return Err("expected software EGL renderer".into());}
        Ok(session)
    }
    fn expect(&self,expected:&str)->Result<(),String>{
        let got=self.replies.recv_timeout(Duration::from_secs(8)).map_err(|e|format!("EGL worker reply: {e}"))?;
        if got!=expected{return Err(format!("EGL worker expected {expected}, got {got}"));}
        Ok(())
    }
    pub(super) fn render(&mut self,number:usize,placements:&[Placed])->Result<Vec<u8>,String>{
        if number!=self.next||number>64{return Err("invalid EGL frame sequence".into());}
        let (_,output)=prepare(&self.out,number,placements)?;
        writeln!(self.input,"FRAME {number}").and_then(|_|self.input.flush()).map_err(|e|e.to_string())?;
        self.expect(&format!("DONE {number}"))?;
        let bytes=fs::read(output).map_err(|e|e.to_string())?;
        if bytes.len()!=96*32*4{return Err("wrong EGL readback size".into());}
        self.next+=1;
        Ok(bytes)
    }
    pub(super) fn finish(&mut self)->Result<(),String>{
        writeln!(self.input,"STOP").and_then(|_|self.input.flush()).map_err(|e|e.to_string())?;
        self.expect("CLEAN")?;
        let deadline=Instant::now()+Duration::from_secs(8);
        loop{
            if let Some(status)=self.child.try_wait().map_err(|e|e.to_string())?{
                if !status.success(){return Err("EGL worker exit failed".into());}
                break;
            }
            if Instant::now()>=deadline{return Err("EGL worker exit timeout".into());}
            thread::sleep(Duration::from_millis(10));
        }
        let log=fs::read_to_string(self.out.join("egl-session.log")).map_err(|e|e.to_string())?;
        if log.lines().filter(|s|s.starts_with("EGL_LAB_COMPLETE ")).count()!=self.next-1||
            log.lines().filter(|s|s.starts_with("EGL_LAB_RENDERER ")).count()!=1||
            !log.lines().last().is_some_and(|s|s.starts_with(&format!("EGL_LAB_CONTEXT_CLEAN {} ",self.next-1))){
            return Err("incomplete persistent context evidence".into());
        }
        Ok(())
    }
}
impl Drop for Session{
    fn drop(&mut self){let _=self.child.kill();let _=self.child.wait();}
}
