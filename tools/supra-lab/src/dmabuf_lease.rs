//! CI-only one-commit DMA-BUF bridge. C owns Wayland transport and trusted
//! ioctl/mmap worker; Rust owns a real duplicated descriptor in its existing
//! canonical lease. No unsafe Rust or external dependency.
use std::{ffi::OsString, io::{self, Write}, os::fd::{AsFd, OwnedFd}, process::{Command, Stdio}};
use supra_window::{Size, async_commit::AsyncCoordinator, buffers::{Completion, Destroy}};

fn checked<T, E: std::fmt::Debug>(value: Result<T, E>) -> io::Result<T> {
    value.map_err(|e| io::Error::other(format!("{e:?}")))
}

pub fn run(mut args: impl Iterator<Item=OsString>) -> io::Result<()> {
    let values: Vec<u32> = args.by_ref().take(4).map(|arg| {
        arg.to_str().and_then(|s| s.parse().ok())
            .ok_or_else(|| io::Error::other("invalid fixture argument"))
    }).collect::<io::Result<_>>()?;
    let [surface, object, serial, bytes] = values.as_slice() else {
        return Err(io::Error::other("expected surface, buffer, serial and bytes"));
    };
    let mode=args.next().and_then(|s|s.into_string().ok()).ok_or_else(||io::Error::other("missing fixture mode"))?;
    if !matches!(mode.as_str(),"xdg-lease"|"explicit-sync") || args.next().is_some() {
        return Err(io::Error::other("invalid fixture mode"));
    }
    if *surface==0 || *object==0 || *serial==0 || !(8192..=8*1024*1024).contains(bytes) {
        return Err(io::Error::other("invalid fixture identity or extent"));
    }
    // stdin is the actual DMA-BUF description inherited from the trusted
    // transport, not a pipe of copied pixel bytes. Clone safely; the original
    // inherited descriptor and C's retained descriptor remain separate owners.
    let backing = io::stdin().as_fd().try_clone_to_owned()?;
    let mut core = AsyncCoordinator::<OwnedFd>::new(1,1);
    let client=checked(core.connect())?;
    let window=checked(core.create(client,*surface))?;
    let size=Size{width:64,height:32};
    checked(core.configure(window,*serial,size))?;
    checked(core.acknowledge(client,*surface,*serial))?;
    let buffer=checked(core.register_buffer(client,*object,backing))?;
    checked(core.attach(client,*surface,Some(buffer)))?;
    let submission=checked(core.commit(client,*surface,Some(size)))?;
    let lease=submission.lease.ok_or_else(||io::Error::other("missing real lease"))?;
    if lease.buffer()!=buffer || submission.committed.new_use.is_none() || core.active_uses()!=1
        || !core.coordinator().window(window).is_some_and(|w|w.mapped()) {
        return Err(io::Error::other("canonical commit mismatch"));
    }
    println!("SUPRA_DMABUF_RUST_LEASE={mode}:{surface}:{object}:{serial}:{bytes}");
    io::stdout().flush()?;
    // The worker receives the actual descriptor through its stdin. It
    // checks every byte with real DMA_BUF_IOCTL_SYNC and exits before the
    // canonical lease can complete. No GPU submission or fence implied.
    let reader=Command::new("/dmabuf").arg("--read-lease").arg(bytes.to_string()).arg(&mode)
        .stdin(Stdio::from(lease.backing().try_clone()?)).status()?;
    if !reader.success() { return Err(io::Error::other("DMA-BUF consumer failed")); }
    let disposition=checked(core.complete(lease))?;
    if disposition!=(Completion::Release{client,object:*object,buffer}) || core.active_uses()!=0 {
        return Err(io::Error::other("unexpected release disposition"));
    }
    if checked(core.destroy_buffer(client,*object))?!=Destroy::Retired(buffer) {
        return Err(io::Error::other("backing not retired"));
    }
    checked(core.destroy(client,*surface))?;
    checked(core.disconnect(client))?;
    if core.retained_buffers()!=0 { return Err(io::Error::other("retained backing leak")); }
    println!("SUPRA_DMABUF_RUST_RELEASE={mode}:{object}");
    Ok(())
}
