#![forbid(unsafe_code)]
//! Dynamic Wayland transport feasibility only. Not a shell or compositor.
use std::{
    fs::File, io::{self, Write}, os::unix::{fs::FileExt, net::UnixListener},
    path::Path, sync::{Arc, atomic::{AtomicBool, Ordering}},
    thread, time::{Duration, Instant},
};
use supra_window::{async_commit::AsyncCoordinator, clients::ClientId, buffers::BufferId};
use std::{collections::BTreeMap, sync::Mutex};
mod xdg;
mod seat;
mod keyboard;
mod egl;
use wayland_server::{
    Client, DataInit, Dispatch, Display, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
    backend::{ClientData, ClientId as WireClientId, DisconnectReason},
    protocol::{wl_buffer, wl_shm, wl_shm_pool},
};

const BYTES: usize = 8192;

struct Connection {
    canonical: ClientId,
    ordinal: usize,
    closed: AtomicBool,
}
impl ClientData for Connection {
    fn disconnected(&self, _: WireClientId, _: DisconnectReason) {
        self.closed.store(true, Ordering::Release);
    }
}

struct Pool {
    file: Option<Arc<File>>,
    connection: usize,
}

struct Buffer {
    connection: usize,
    registered: AtomicBool,
    canonical: Mutex<Option<BufferId>>,
    layout: supra_window::cpu_content::Layout,
}

struct State {
    core: AsyncCoordinator<Arc<File>>,
    live: Vec<Arc<Connection>>,
    accepted: usize,
    imported: usize,
    resize: bool,
    interactive: bool,
    xdg: Option<xdg::Scene>,
    wire_buffers: BTreeMap<BufferId, wl_buffer::WlBuffer>,
}

fn emit(line: String) {
    println!("{line}");
    io::stdout().flush().expect("lab log");
}

impl State {
    fn connection(&self, ordinal: usize) -> Option<ClientId> {
        self.live.iter().find(|c| c.ordinal == ordinal).map(|c| c.canonical)
    }
    fn reap(&mut self) {
        let mut i = 0;
        while i < self.live.len() {
            if self.live[i].closed.load(Ordering::Acquire) {
                let c = self.live.remove(i);
                let disconnected = self.core.disconnect(c.canonical).expect("canonical disconnect");
                if let Some(scene) = self.xdg.as_mut() {
                    scene.retire(&self.core, &disconnected.windows).expect("scene disconnect");
                }
                for disposition in disconnected.buffers {
                    let id = match disposition {
                        supra_window::buffers::Destroy::Retired(id) | supra_window::buffers::Destroy::Deferred(id) => id,
                    };
                    self.wire_buffers.remove(&id);
                }
                emit(format!("DISCONNECT {} {:?} {}", c.ordinal, c.canonical,
                    self.core.retained_buffers()));
            } else {
                i += 1;
            }
        }
    }
}

impl GlobalDispatch<wl_shm::WlShm, ()> for State {
    fn bind(_: &mut Self, _: &DisplayHandle, _: &Client, resource: New<wl_shm::WlShm>,
            _: &(), init: &mut DataInit<'_, Self>) {
        let shm = init.init(resource, ());
        shm.format(wl_shm::Format::Argb8888);
        shm.format(wl_shm::Format::Xrgb8888);
    }
}
impl Dispatch<wl_shm::WlShm, ()> for State {
    fn request(_: &mut Self, client: &Client, shm: &wl_shm::WlShm,
               request: wl_shm::Request, _: &(), _: &DisplayHandle, init: &mut DataInit<'_, Self>) {
        if let wl_shm::Request::CreatePool { id, fd, size } = request {
            let connection = client.get_data::<Connection>().expect("lab connection").ordinal;
            let file = File::from(fd);
            let valid = size == BYTES as i32 && file.metadata()
                .is_ok_and(|m| m.is_file() && m.len() == BYTES as u64);
            let pool = init.init(id, Pool { file: valid.then(|| Arc::new(file)), connection });
            if !valid {
                pool.post_error(0u32, "unsupported laboratory pool");
            }
        } else {
            shm.post_error(0u32, "unsupported laboratory shm request");
        }
    }
}
impl Dispatch<wl_shm_pool::WlShmPool, Pool> for State {
    fn request(state: &mut Self, _: &Client, pool: &wl_shm_pool::WlShmPool,
               request: wl_shm_pool::Request, data: &Pool, _: &DisplayHandle,
               init: &mut DataInit<'_, Self>) {
        match request {
            wl_shm_pool::Request::CreateBuffer { id, offset, width, height, stride, format } => {
                let valid = offset == 0 && (width == 64 || ((state.resize || state.interactive) && width == 48))
                    && height == 32 && stride == 256
                    && format == WEnum::Value(wl_shm::Format::Xrgb8888);
                let layout = supra_window::cpu_content::Layout {
                    width: if valid { width as u32 } else { 0 }, height:32,
                    stride:256,offset:0,format:supra_window::cpu_content::Format::Xrgb8888,
                };
                let buffer = init.init(id, Buffer {
                    connection: data.connection, registered: AtomicBool::new(false), canonical: Mutex::new(None),
                    layout,
                });
                let wire = buffer.id().protocol_id();
                let Some(file) = data.file.as_ref().filter(|_| valid) else {
                    pool.post_error(0u32, "unsupported laboratory geometry");
                    return;
                };
                let mut bytes = [0u8; BYTES];
                if file.read_exact_at(&mut bytes, 0).is_err()
                    || bytes.iter().any(|x| *x != bytes[0]) {
                    pool.post_error(0u32, "laboratory backing read failed");
                    return;
                }
                let canonical = state.connection(data.connection).expect("live canonical client");
                match state.core.register_buffer(canonical, wire, Arc::clone(file)) {
                    Ok(id) => {
                        let data = buffer.data::<Buffer>().expect("buffer data");
                        data.registered.store(true, Ordering::Release);
                        *data.canonical.lock().expect("buffer ID") = Some(id);
                        state.wire_buffers.insert(id, buffer.clone());
                        state.imported += 1;
                        emit(format!("BUFFER {} {:?} {} {:?} {} {} {}",
                            data.connection, canonical, wire, id, bytes[0], BYTES,
                            state.core.retained_buffers()));
                    }
                    Err(_) => pool.post_error(0u32, "canonical buffer registration rejected"),
                }
            }
            wl_shm_pool::Request::Destroy => {}
            _ => pool.post_error(0u32, "unsupported laboratory pool request"),
        }
    }
}
impl Dispatch<wl_buffer::WlBuffer, Buffer> for State {
    fn request(_: &mut Self, _: &Client, _: &wl_buffer::WlBuffer,
               _: wl_buffer::Request, _: &Buffer, _: &DisplayHandle,
               _: &mut DataInit<'_, Self>) {}
    fn destroyed(state: &mut Self, _: WireClientId, buffer: &wl_buffer::WlBuffer, data: &Buffer) {
        if data.registered.swap(false, Ordering::AcqRel) {
            if let Some(id) = *data.canonical.lock().expect("buffer ID") { state.wire_buffers.remove(&id); }
            if let Some(c) = state.connection(data.connection) {
                state.core.destroy_buffer(c, buffer.id().protocol_id()).expect("canonical buffer retirement");
                emit(format!("DESTROY {} {} {}", data.connection,
                    buffer.id().protocol_id(), state.core.retained_buffers()));
            }
        }
    }
}

fn output_mode(state: &State) -> bool { state.xdg.is_some() }

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let socket = std::env::args_os().nth(1).ok_or("private socket path required")?;
    let output = std::env::args_os().nth(2);
    let (resize,focus,host_focus) = match std::env::args().nth(3).as_deref() {
        None => (false,false,false),
        Some("resize") if output.is_some() => (true,false,false),
        Some("focus") if output.is_some() => (false,true,false),
        Some("host-focus"|"host-keyboard"|"host-activation"|"host-resize") if output.is_some() => (false,true,true),
        _ => return Err("invalid lab mode".into()),
    };
    let interactive=std::env::args().nth(3).as_deref()==Some("host-resize");
    let activation=std::env::args().nth(3).as_deref()==Some("host-activation");
    let keyboard=if activation||std::env::args().nth(3).as_deref()==Some("host-keyboard") {
        let path=std::env::var_os("SUPRA_LAB_KEYMAP").ok_or("private keymap required")?;
        Some(keyboard::KeySeat::new(Path::new(&path))?)
    }else{None};
    let commands=if focus {
        let (tx,rx)=std::sync::mpsc::sync_channel(8);
        thread::spawn(move || {
            use std::io::BufRead;
            for line in io::stdin().lock().lines() {
                match line {Ok(line)=>{if tx.send(line).is_err(){break;}},Err(_)=>break}
            }
        });
        Some(rx)
    } else {None};
    let listener = UnixListener::bind(Path::new(&socket))?;
    listener.set_nonblocking(true)?;
    let mut display = Display::<State>::new()?;
    let mut handle = display.handle();
    handle.create_global::<State, wl_shm::WlShm, _>(1, ());
    if output.is_some() { xdg::globals(&handle); }
    if focus {seat::global(&handle);}
    let mut state = State {
        core: AsyncCoordinator::new(8, 8), live: Vec::new(), accepted: 0, imported: 0, resize, interactive,
        xdg: output.map(|p| xdg::Scene::new(p.into(),focus,host_focus,keyboard,activation,interactive)).transpose()?, wire_buffers: BTreeMap::new(),
    };
    let deadline = Instant::now() + Duration::from_secs(if output_mode(&state) { 120 } else { 30 });
    emit("READY".to_owned());
    while state.accepted < 3 || !state.live.is_empty() {
        if Instant::now() >= deadline {
            return Err("dynamic transport deadline exceeded".into());
        }
        if state.accepted < 3 {
            match listener.accept() {
                Ok((stream, _)) => {
                    let canonical = state.core.connect().map_err(|e| format!("{e:?}"))?;
                    state.accepted += 1;
                    let c = Arc::new(Connection { canonical, ordinal: state.accepted, closed: AtomicBool::new(false) });
                    handle.insert_client(stream, c.clone())?;
                    emit(format!("CONNECT {} {:?}", c.ordinal, c.canonical));
                    state.live.push(c);
                }
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => {}
                Err(e) => return Err(e.into()),
            }
        }
        display.dispatch_clients(&mut state)?;
        display.flush_clients()?;
        state.reap();
        if let Some(rx)=&commands {
            while let Ok(command)=rx.try_recv() {
                state.xdg.as_mut().ok_or("missing scene")?.input(&mut state.core,&command)?;
            }
            display.flush_clients()?;
        }
        thread::sleep(Duration::from_millis(5));
    }
    if state.imported != 4 || state.core.retained_buffers() != 0 || state.core.active_uses() != 0 {
        return Err("unexpected final canonical counts".into());
    }
    if let Some(scene) = state.xdg.as_mut() { scene.finish()?; }
    emit("CLEAN 3 4 0".to_owned());
    Ok(())
}
