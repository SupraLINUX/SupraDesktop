//! Test-only bounded multi-client adapter. Two real descriptors are
//! inherited once, with a private control socket. No unsafe Rust.
use std::{ffi::OsString, fs::OpenOptions, io::{self, Read, Write}, os::{fd::{AsFd, OwnedFd},unix::net::UnixStream}, process::{Command, Stdio}};
use supra_window::{Size, async_commit::AsyncCoordinator, buffers::{Completion, Destroy}};

fn checked<T,E:std::fmt::Debug>(r:Result<T,E>)->io::Result<T> {
    r.map_err(|e|io::Error::other(format!("{e:?}")))
}
fn require(ok:bool,msg:&str)->io::Result<()> {
    if ok {Ok(())} else {Err(io::Error::other(msg))}
}
fn receive(channel:&mut UnixStream,expected:u8)->io::Result<()> {
    let mut byte=[0];channel.read_exact(&mut byte)?;
    require(byte[0]==expected,"invalid multi-client command")
}

pub fn run(args:impl Iterator<Item=OsString>)->io::Result<()> {
    let args=args.map(|arg|arg.to_str().and_then(|s|s.parse::<u32>().ok())
        .ok_or_else(||io::Error::other("invalid multi-client fixture argument"))).collect::<io::Result<Vec<_>>>()?;
    let [sa,ba,ca,na,sb,bb,cb,nb]=args.as_slice() else {return Err(io::Error::other("eight arguments required"))};
    require(*sa!=0&&sa==sb&&*ba!=0&&ba==bb&&*ca!=0&&*cb!=0&&ca!=cb&&
        (8192..=8*1024*1024).contains(na)&&(8192..=8*1024*1024).contains(nb),"invalid fixture IDs")?;
    let mut channel=UnixStream::from(io::stderr().as_fd().try_clone_to_owned()?);
    let mut log=OpenOptions::new().write(true).open("/dev/ttyS0")?;
    let pid=std::process::id();
    let mut core=AsyncCoordinator::<OwnedFd>::new(2,2);
    let a=checked(core.connect())?;
    let b=checked(core.connect())?;
    let wa=checked(core.create(a,*sa))?;
    let wb=checked(core.create(b,*sb))?;
    let size=Size{width:64,height:32};
    checked(core.configure(wa,*ca,size))?;
    checked(core.configure(wb,*cb,size))?;
    checked(core.acknowledge(a,*sa,*ca))?;
    checked(core.acknowledge(b,*sb,*cb))?;
    let ida=checked(core.register_buffer(a,*ba,io::stdin().as_fd().try_clone_to_owned()?))?;
    let idb=checked(core.register_buffer(b,*bb,io::stdout().as_fd().try_clone_to_owned()?))?;
    require(a!=b&&wa!=wb&&ida!=idb,"aliased canonical identities")?;
    // Attach is pending state; the existing coordinator validates ownership
    // at commit. Rejected commit must not map the surface or create a lease.
    checked(core.attach(a,*sa,Some(idb)))?;
    require(core.commit(a,*sa,Some(size)).is_err()&&core.active_uses()==0
        &&core.coordinator().window(wa).is_some_and(|w|!w.mapped()),
        "foreign buffer commit accepted")?;
    checked(core.attach(a,*sa,Some(ida)))?;
    checked(core.attach(b,*sb,Some(idb)))?;
    let suba=checked(core.commit(a,*sa,Some(size)))?;
    let subb=checked(core.commit(b,*sb,Some(size)))?;
    require(suba.committed.surface.generation==1&&subb.committed.surface.generation==1,"wrong generations")?;
    let la=suba.lease.ok_or_else(||io::Error::other("missing A lease"))?;
    let lb=subb.lease.ok_or_else(||io::Error::other("missing B lease"))?;
    require(core.active_uses()==2&&core.retained_buffers()==2&&
        la.buffer()==ida&&lb.buffer()==idb,"wrong two-client leases")?;
    log.write_all(format!("SUPRA_MULTI_RUST_BOTH={pid}:{sa}:{ba}:{ca}:{cb}:{na}:{nb}\n").as_bytes())?;
    receive(&mut channel,1)?;
    let egl=std::env::var_os("SUPRA_LAB_EGL_LEASE").is_some();
    if egl{
        require(*na==8192&&*nb==8192&&core.coordinator().stacking()==[wa,wb],"wrong canonical scene order")?;
        compose_scene(Some(la.backing()),lb.backing(),&log)?;
    }
    let read=|fd:&OwnedFd,n:u32,mode:&str,log:&std::fs::File|->io::Result<()> {
        let status=Command::new("/dmabuf").arg("--read-lease").arg(n.to_string()).arg(mode)
            .stdin(Stdio::from(fd.try_clone()?)).stdout(Stdio::from(log.try_clone()?))
            .stderr(Stdio::from(log.try_clone()?)).status()?;
        require(status.success(),"actual DMA-BUF read failed")?;
        if std::env::var_os("SUPRA_LAB_EGL_LEASE").is_some(){
            // stdout is the B DMA-BUF, stderr is the control socket;
            // pass the actual serial log explicitly to the renderer.
            require(n==8192,"unsupported EGL multi extent")?;
            let status=Command::new("/egl-dmabuf").arg("--lease").arg(mode)
                .stdin(Stdio::from(fd.try_clone()?)).stdout(Stdio::from(log.try_clone()?))
                .stderr(Stdio::from(log.try_clone()?)).status()?;
            require(status.success(),"actual EGL multi lease failed")?;
        }
        Ok(())
    };
    read(la.backing(),*na,"multi-a",&log)?;
    require(checked(core.complete(la))?==Completion::Release{client:a,object:*ba,buffer:ida}
        &&core.active_uses()==1,"wrong A release")?;
    log.write_all(format!("SUPRA_MULTI_RUST_RELEASE_A={pid}\n").as_bytes())?;
    channel.write_all(&[1])?;
    receive(&mut channel,2)?;
    let disconnected=checked(core.disconnect(a))?;
    require(disconnected.windows==vec![wa]&&disconnected.buffers==vec![Destroy::Retired(ida)]
        &&core.active_uses()==1&&core.retained_buffers()==1&&core.coordinator().window(wa).is_none()
        &&core.coordinator().window(wb).is_some_and(|w|w.mapped()),"A disconnect affected B")?;
    log.write_all(format!("SUPRA_MULTI_RUST_A_DISCONNECT={pid}\n").as_bytes())?;
    if egl{
        require(core.coordinator().stacking()==[wb],"retired client still in scene")?;
        compose_scene(None,lb.backing(),&log)?;
    }
    read(lb.backing(),*nb,"multi-b",&log)?;
    require(checked(core.complete(lb))?==Completion::Release{client:b,object:*bb,buffer:idb}
        &&core.active_uses()==0,"wrong B release")?;
    log.write_all(format!("SUPRA_MULTI_RUST_RELEASE_B={pid}\n").as_bytes())?;
    channel.write_all(&[2])?;
    receive(&mut channel,3)?;
    let disconnected=checked(core.disconnect(b))?;
    require(disconnected.windows==vec![wb]&&disconnected.buffers==vec![Destroy::Retired(idb)]
        &&core.active_uses()==0&&core.retained_buffers()==0&&core.coordinator().stacking().is_empty(),"wrong final cleanup")?;
    log.write_all(format!("SUPRA_MULTI_RUST_CLEAN={pid}\n").as_bytes())?;
    channel.write_all(&[3])?;
    Ok(())
}

/// Two actual leases, or only the survivor after canonical disconnect.
/// Renderer owns only cloned descriptors and logs on the serial stream.
fn compose_scene(a:Option<&OwnedFd>,b:&OwnedFd,log:&std::fs::File)->io::Result<()>{
    let mut command=Command::new("/egl-dmabuf");
    command.arg("--scene").stderr(Stdio::from(log.try_clone()?));
    if let Some(a)=a{
        command.arg("both").stdin(Stdio::from(a.try_clone()?)).stdout(Stdio::from(b.try_clone()?));
    }else{
        command.arg("only-b").stdin(Stdio::from(b.try_clone()?)).stdout(Stdio::from(log.try_clone()?));
    }
    require(command.status()?.success(),"actual canonical scene composition failed")
}
