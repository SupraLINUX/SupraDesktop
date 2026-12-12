//! Private subprocess adapter to the GLES candidate; no FFI in Rust.
use std::{fs,io::{self,Write},path::Path,process::Command};
use supra_render_cpu::Placed;
use supra_window::{cpu_content::Format,surface::Transform};

fn word(w:&mut impl Write,v:u32)->io::Result<()> { w.write_all(&v.to_le_bytes()) }
pub(super) fn render(worker:&Path,out:&Path,number:usize,placements:&[Placed])->Result<Vec<u8>,String>{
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
    let result=Command::new(worker).arg(&input).arg(&output).output().map_err(|e|e.to_string())?;
    fs::write(out.join(format!("egl-frame-{number}.log")),&result.stderr).map_err(|e|e.to_string())?;
    let log=String::from_utf8_lossy(&result.stderr);
    if !result.status.success()||!log.contains("EGL_LAB_COMPLETE")||!log.to_lowercase().contains("llvmpipe"){
        return Err(format!("required software EGL candidate failed: {log}"));
    }
    fs::read(output).map_err(|e|e.to_string())
}
