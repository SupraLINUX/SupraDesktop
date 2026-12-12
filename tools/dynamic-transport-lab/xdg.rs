//! Controlled XDG v1 fixture, not a general compositor.
use super::{State, Connection, Buffer, emit, BYTES, seat::Seat};
use std::{collections::BTreeMap, fs, os::unix::fs::FileExt, path::PathBuf, sync::Mutex};
use supra_window::{WindowId, Size, async_commit::AsyncCoordinator, buffers::Completion,
    cpu_content::{Content, CopyBudget, Snapshot}};
use supra_render_cpu::{Frame, Placed};
use wayland_server::{Client, DataInit, Dispatch, DisplayHandle, GlobalDispatch, New, Resource, WEnum,
    backend::ClientId as WireClientId, protocol::{wl_compositor, wl_surface, wl_region}};
use wayland_protocols::xdg::shell::server::{xdg_wm_base, xdg_surface, xdg_toplevel, xdg_positioner, xdg_popup};

const SIZE: Size = Size { width:64, height:32 };

type Core = AsyncCoordinator<std::sync::Arc<fs::File>>;

#[derive(Clone, Copy)]
struct Surface { ordinal:usize, window:WindowId, wire:u32 }
type SurfaceData=Mutex<Option<Surface>>;
#[derive(Default)]
struct Role { xdg:Option<xdg_surface::XdgSurface>, top:Option<xdg_toplevel::XdgToplevel>, configured:bool, activation:Option<(u32,bool)>, activation_ack:bool, attachment_pending:bool, resize_pending:Option<(u32,Size,bool)>, resize_ack:bool }

pub(super) struct Scene {
    roles:BTreeMap<WindowId,Role>, content:BTreeMap<WindowId,(usize,Content)>,
    budget:CopyBudget, frame:Frame, out:PathBuf, frames:usize, commits:usize, serial:u32,
    pub(super) seat:Option<Seat>,
    activation:bool, activation_commits:usize,
    interactive:bool, resize_commits:usize, resize_end_commits:usize,
    egl_session:Option<super::egl::Session>,
}
impl Scene {
    pub(super) fn new(out:PathBuf,focus:bool,host_focus:bool,keyboard:Option<super::keyboard::KeySeat>,activation:bool,interactive:bool)->Result<Self,String> {
        let egl_session=if std::env::var_os("SUPRA_LAB_EGL_PERSISTENT").is_some(){
            let worker=std::env::var_os("SUPRA_LAB_EGL_WORKER").ok_or("persistent EGL requires worker")?;
            Some(super::egl::Session::new(std::path::Path::new(&worker),&out)?)
        }else{None};
        Ok(Self {roles:BTreeMap::new(),content:BTreeMap::new(),budget:CopyBudget::new(BYTES*8),
            frame:Frame::new(96,32,96*32).expect("fixture output"),out,frames:0,commits:0,serial:0,seat:focus.then(||Seat::new(host_focus,keyboard,interactive)),activation,activation_commits:0,interactive,resize_commits:0,resize_end_commits:0,egl_session})
    }
    fn origins(&self,core:&Core)->Result<Vec<supra_window::input::Origin>,String> {
        core.coordinator().stacking().iter().map(|&window|{
            let (ordinal,_)=self.content.get(&window).ok_or("missing origin")?;
            Ok(supra_window::input::Origin{window,position:supra_window::input::Point{
                x:if ordinal%2==0 {32}else{0},y:0}})
        }).collect()
    }
    pub(super) fn input(&mut self,core:&mut Core,command:&str)->Result<(),String> {
        let origins=self.origins(core)?;
        let before=core.coordinator().stacking().to_vec();
        let old_focus=core.coordinator().focus();
        self.seat.as_mut().ok_or("no lab seat")?.exercise(core,&origins,command)?;
        let new_focus=core.coordinator().focus();
        if self.activation && old_focus!=new_focus {
            if let Some(id)=old_focus {self.offer_activation(core,id,false)?;}
            if let Some(id)=new_focus {self.offer_activation(core,id,true)?;}
        }
        if self.interactive {
            let seat=self.seat.as_mut().ok_or("missing resize seat")?;
            let ended=seat.resize_end(core,&origins)?;
            let suggestion=if command.starts_with("host M "){seat.resize_suggestion(core)?}else{None};
            if let Some(id)=ended{
                let size=core.coordinator().window(id).and_then(|w|w.committed()).ok_or("ended resize window not mapped")?;
                self.offer_resize(core,id,size,false)?;
            }else if let Some((id,geometry))=suggestion{
                let origin=origins.iter().find(|o|o.window==id).ok_or("missing resize origin")?;
                if origin.position!=geometry.origin{return Err("right edge moved fixed origin".into());}
                if core.coordinator().window(id).and_then(|w|w.committed())!=Some(geometry.size){
                    self.offer_resize(core,id,geometry.size,true)?;
                }
            }
        }
        if core.coordinator().stacking()!=before.as_slice(){self.render(core)?;}
        emit(format!("INPUT_DONE {command}"));Ok(())
    }
    // Translate a canonical focus transition into XDG state, not a second
    // focus authority. Each live resource uses its own configure/ack pair.
    fn offer_activation(&mut self,core:&mut Core,id:WindowId,active:bool)->Result<(),String>{
        let role=self.roles.get_mut(&id).ok_or("missing activation role")?;
        if role.activation.is_some(){return Err("activation fixture requires prior committed ack".into());}
        let top=role.top.as_ref().ok_or("missing activation toplevel")?;
        let x=role.xdg.as_ref().ok_or("missing activation resource")?;
        if !top.is_alive()||!x.is_alive(){return Err("dead activation resource".into());}
        let d=top.data::<Surface>().ok_or("missing activation identity")?;
        let size=core.coordinator().window(id).and_then(|w|w.committed()).ok_or("activation requires mapped role")?;
        self.serial=self.serial.checked_add(1).ok_or("serial overflow")?;
        core.configure(id,self.serial,size).map_err(|e|format!("{e:?}"))?;
        let states=if active {(xdg_toplevel::State::Activated as u32).to_ne_bytes().to_vec()}else{Vec::new()};
        top.configure(size.width as i32,size.height as i32,states);
        x.configure(self.serial);
        role.activation=Some((self.serial,active));role.activation_ack=false;
        emit(format!("CONFIGURE {} {} {}",d.ordinal,d.wire,self.serial));
        emit(format!("ACTIVATE_OFFER {} {} {}",d.ordinal,self.serial,u8::from(active)));
        Ok(())
    }
    fn offer_resize(&mut self,core:&mut Core,id:WindowId,size:Size,resizing:bool)->Result<(),String>{
        let role=self.roles.get_mut(&id).ok_or("missing resize role")?;
        if role.resize_pending.is_some(){return Err("fixture requires prior resize commit".into());}
        let top=role.top.as_ref().ok_or("missing resize toplevel")?;
        let x=role.xdg.as_ref().ok_or("missing resize surface")?;
        if !top.is_alive()||!x.is_alive(){return Err("dead resize target".into());}
        let d=top.data::<Surface>().ok_or("missing resize identity")?;
        let old=core.coordinator().window(id).and_then(|w|w.committed()).ok_or("missing mapped resize geometry")?;
        self.serial=self.serial.checked_add(1).ok_or("serial overflow")?;
        core.configure(id,self.serial,size).map_err(|e|format!("{e:?}"))?;
        if core.coordinator().window(id).and_then(|w|w.committed())!=Some(old){return Err("resize offer changed committed geometry".into());}
        let states=if resizing {(xdg_toplevel::State::Resizing as u32).to_ne_bytes().to_vec()}else{Vec::new()};
        top.configure(size.width as i32,size.height as i32,states);
        x.configure(self.serial);
        role.resize_pending=Some((self.serial,size,resizing));role.resize_ack=false;
        emit(format!("CONFIGURE {} {} {}",d.ordinal,d.wire,self.serial));
        emit(format!("INTERACTIVE_OFFER {} {} {} {} {}",d.ordinal,self.serial,old.width,size.width,u8::from(resizing)));
        Ok(())
    }
    fn request_resize(&mut self,core:&Core,d:Surface,serial:u32)->Result<bool,String>{
        let origins=self.origins(core)?;
        self.seat.as_mut().ok_or("missing seat")?.request_resize(core,&origins,d.window,serial)
    }
    fn render(&mut self,core:&Core)->Result<(),String> {
        let mut placements=Vec::new();
        for origin in self.origins(core)? {
            let id=origin.window;
            let (_,content)=self.content.get(&id).ok_or("mapped window lacks copied content")?;
            let surface=core.coordinator().surface(id).ok_or("missing surface")?;
            placements.push(Placed{x:origin.position.x.try_into().map_err(|_|"invalid x")?,y:origin.position.y.try_into().map_err(|_|"invalid y")?,
                snapshot:Snapshot{window:id,generation:surface.generation(),state:surface.current(),content:content.clone()}});
        }
        let egl=if let Some(session)=self.egl_session.as_mut(){
            Some(session.render(self.frames+1,&placements)?)
        }else{
            std::env::var_os("SUPRA_LAB_EGL_WORKER").map(|worker|
                super::egl::render(std::path::Path::new(&worker),&self.out,self.frames+1,&placements)).transpose()?
        };
        self.frame.update(placements).map_err(|e|format!("{e:?}"))?;
        self.frames+=1;
        let filename=format!("frame-{}.rgba",self.frames);
        let pixels:Vec<u8>=self.frame.pixels().iter().flatten().copied().collect();
        if let Some(actual)=egl{
            if actual!=pixels{return Err("EGL readback differs from independent CPU oracle".into());}
            fs::write(self.out.join(format!("cpu-reference-{}.rgba",self.frames)),&pixels).map_err(|e|e.to_string())?;
            fs::write(self.out.join(&filename),actual).map_err(|e|e.to_string())?;
            emit(format!("EGL_MATCH {} {}",self.frames,pixels.len()));
        }else{fs::write(self.out.join(&filename),pixels).map_err(|e|e.to_string())?;}
        emit(format!("FRAME {} {}",self.frames,filename));
        Ok(())
    }
    pub(super) fn retire(&mut self,core:&Core,windows:&[WindowId])->Result<(),String> {
        let mut changed=false;
        for id in windows {
            self.roles.remove(id);changed |= self.content.remove(id).is_some();
            if let Some(seat)=self.seat.as_mut(){seat.retire(*id,core);}
        }
        if changed {self.render(core)?;}
        Ok(())
    }
    pub(super) fn finish(&mut self)->Result<(),String> {
        let frames=if self.activation{9}else if self.seat.is_some(){8}else{7};
        if self.activation && self.activation_commits!=4{return Err("missing activation state commits".into());}
        if self.interactive && (self.resize_commits,self.resize_end_commits)!=(1,1){return Err("missing interactive resize commits".into());}
        if let Some(seat)=self.seat.as_ref(){seat.finish()?;}
        if self.commits!=4 || self.frames!=frames || !self.roles.is_empty() || !self.content.is_empty() || self.budget.used()!=0 {
            return Err(format!("unexpected XDG final state: commits={} frames={} roles={} bytes={}",self.commits,self.frames,self.roles.len(),self.budget.used()));
        }
        if let Some(session)=self.egl_session.as_mut(){session.finish()?;emit(format!("EGL_SESSION_CLEAN {frames}"));}
        emit(format!("XDG_CLEAN 4 {frames} 0"));Ok(())
    }
}
pub(super) fn globals(handle:&DisplayHandle) {
    handle.create_global::<State,wl_compositor::WlCompositor,_>(1,());
    handle.create_global::<State,xdg_wm_base::XdgWmBase,_>(1,());
}
impl GlobalDispatch<wl_compositor::WlCompositor,()> for State {
    fn bind(_: &mut Self,_:&DisplayHandle,_:&Client,new:New<wl_compositor::WlCompositor>,_:&(),init:&mut DataInit<'_,Self>){init.init(new,());}
}
impl GlobalDispatch<xdg_wm_base::XdgWmBase,()> for State {
    fn bind(_: &mut Self,_:&DisplayHandle,_:&Client,new:New<xdg_wm_base::XdgWmBase>,_:&(),init:&mut DataInit<'_,Self>){init.init(new,());}
}
impl Dispatch<wl_compositor::WlCompositor,()> for State {
    fn request(s:&mut Self,c:&Client,r:&wl_compositor::WlCompositor,req:wl_compositor::Request,_:&(),_:&DisplayHandle,init:&mut DataInit<'_,Self>){
        match req {
            wl_compositor::Request::CreateSurface{id}=>{
                let conn=c.get_data::<Connection>().expect("connection");
                let surface=init.init(id,Mutex::new(None::<Surface>));
                let wire=surface.id().protocol_id();
                match s.core.create(conn.canonical,wire) {
                    Ok(window)=>{
                        let d=Surface{ordinal:conn.ordinal,window,wire};
                        *surface.data::<SurfaceData>().unwrap().lock().unwrap()=Some(d);
                        let scene=s.xdg.as_mut().unwrap();
                        scene.roles.insert(window,Role::default());
                        if let Some(seat)=scene.seat.as_mut(){seat.surface(window,conn.ordinal,surface.clone());}
                    }
                    Err(e)=>r.post_error(0u32,format!("canonical create: {e:?}")),
                }
            }
            wl_compositor::Request::CreateRegion{id}=>{let region=init.init(id,());region.post_error(0u32,"regions outside fixture");}
            _=>r.post_error(0u32,"unsupported compositor request"),
        }
    }
}
impl Dispatch<wl_region::WlRegion,()> for State {
    fn request(_: &mut Self,_:&Client,_:&wl_region::WlRegion,_:wl_region::Request,_:&(),_:&DisplayHandle,_:&mut DataInit<'_,Self>){}
}
fn data(surface:&wl_surface::WlSurface)->Option<Surface>{*surface.data::<SurfaceData>()?.lock().ok()?}
impl Dispatch<xdg_wm_base::XdgWmBase,()> for State {
    fn request(s:&mut Self,_:&Client,r:&xdg_wm_base::XdgWmBase,req:xdg_wm_base::Request,_:&(),_:&DisplayHandle,init:&mut DataInit<'_,Self>){
        match req {
            xdg_wm_base::Request::GetXdgSurface{id,surface}=>{
                let d=data(&surface);let x=init.init(id,d);
                if let Some(role)=d.and_then(|d|s.xdg.as_mut()?.roles.get_mut(&d.window)) {
                    if role.xdg.is_some(){r.post_error(0u32,"duplicate XDG role");}else{role.xdg=Some(x);}
                }else{r.post_error(0u32,"unknown canonical surface");}
            }
            xdg_wm_base::Request::Destroy|xdg_wm_base::Request::Pong{..}=>{}
            xdg_wm_base::Request::CreatePositioner{id}=>{init.init(id,());r.post_error(0u32,"positioner outside fixture");}
            _=>r.post_error(0u32,"unsupported wm_base request"),
        }
    }
}
impl Dispatch<xdg_positioner::XdgPositioner,()> for State {
    fn request(_: &mut Self,_:&Client,_:&xdg_positioner::XdgPositioner,_:xdg_positioner::Request,_:&(),_:&DisplayHandle,_:&mut DataInit<'_,Self>){}
}
impl Dispatch<xdg_popup::XdgPopup,()> for State {
    fn request(_: &mut Self,_:&Client,_:&xdg_popup::XdgPopup,_:xdg_popup::Request,_:&(),_:&DisplayHandle,_:&mut DataInit<'_,Self>){}
}
impl Dispatch<xdg_surface::XdgSurface,Option<Surface>> for State {
    fn request(s:&mut Self,c:&Client,r:&xdg_surface::XdgSurface,req:xdg_surface::Request,d:&Option<Surface>,_:&DisplayHandle,init:&mut DataInit<'_,Self>){
        let Some(d)=*d else {r.post_error(0u32,"unknown XDG surface");return};
        match req {
            xdg_surface::Request::GetToplevel{id}=>{
                let top=init.init(id,d);
                let role=s.xdg.as_mut().unwrap().roles.get_mut(&d.window).unwrap();
                if role.top.is_some(){r.post_error(0u32,"duplicate toplevel");}else{role.top=Some(top);}
            }
            xdg_surface::Request::AckConfigure{serial}=>{
                let conn=c.get_data::<Connection>().unwrap();
                if let Err(e)=s.core.acknowledge(conn.canonical,d.wire,serial){r.post_error(0u32,format!("ack rejected: {e:?}"));}
                else{
                    let role=s.xdg.as_mut().unwrap().roles.get_mut(&d.window).unwrap();
                    if role.activation.is_some_and(|(expected,_)|expected==serial){role.activation_ack=true;}
                    if role.resize_pending.is_some_and(|(expected,_,_)|expected==serial){role.resize_ack=true;}
                    emit(format!("ACK {} {} {}",d.ordinal,d.wire,serial));
                }
            }
            xdg_surface::Request::Destroy=>{}
            xdg_surface::Request::GetPopup{id,..}=>{init.init(id,());r.post_error(0u32,"popup outside fixture");}
            _=>r.post_error(0u32,"unsupported XDG surface request"),
        }
    }
}
impl Dispatch<xdg_toplevel::XdgToplevel,Surface> for State {
    fn request(s:&mut Self,c:&Client,r:&xdg_toplevel::XdgToplevel,req:xdg_toplevel::Request,d:&Surface,_:&DisplayHandle,_:&mut DataInit<'_,Self>){
        match req {
            xdg_toplevel::Request::Destroy|xdg_toplevel::Request::SetTitle{..}|xdg_toplevel::Request::SetAppId{..}=>{},
            xdg_toplevel::Request::Resize{seat,serial,edges} if s.interactive=>{
                let valid_seat=seat.is_alive()&&seat.data::<usize>()==Some(&d.ordinal)&&
                    c.get_data::<Connection>().is_some_and(|conn|conn.ordinal==d.ordinal);
                if let WEnum::Unknown(_) = edges {
                    r.post_error(xdg_toplevel::Error::InvalidResizeEdge,"invalid resize edge");
                    return;
                }
                let accepted=if valid_seat&&edges==WEnum::Value(xdg_toplevel::ResizeEdge::Right){
                    match s.xdg.as_mut().unwrap().request_resize(&s.core,*d,serial){
                        Ok(value)=>value,
                        Err(e)=>{r.post_error(0u32,e);return;}
                    }
                }else{false};
                emit(format!("INTERACTIVE_REQUEST {} {} {}",d.ordinal,serial,u8::from(accepted)));
            }
            _=>r.post_error(0u32,"unsupported toplevel request"),
        }
    }
}
impl State {
    fn surface_commit(&mut self,d:Surface)->Result<(),String>{
        let conn=self.connection(d.ordinal).ok_or("missing connection")?;
        let scene=self.xdg.as_mut().ok_or("missing scene")?;
        let role=scene.roles.get_mut(&d.window).ok_or("missing role")?;
        let surface=self.core.coordinator().surface(d.window).ok_or("missing canonical surface")?;
        // This fixture accepts a state-only commit only for an explicitly
        // acknowledged activation configure. Preserve current retained CPU
        // content and geometry without importing or releasing the buffer.
        let state_only=role.activation.map(|(serial,active)|(serial,active,false)).or_else(||
            role.resize_pending.filter(|(_,_,resizing)|!*resizing).map(|(serial,_,_)|(serial,false,true)));
        if let Some((serial,active,resize_end))=state_only {
            let ack=if resize_end{role.resize_ack}else{role.activation_ack};
            if !ack||role.attachment_pending||surface.preview()!=surface.current() {
                return Err("activation commit requires acknowledged unchanged attachment".into());
            }
            let size=self.core.coordinator().window(d.window).and_then(|w|w.committed()).ok_or("missing mapped size")?;
            let before=surface.generation();
            let content=surface.current();
            let uses=self.core.active_uses();
            let retained=self.core.retained_buffers();
            let submitted=self.core.commit(conn,d.wire,Some(size)).map_err(|e|format!("{e:?}"))?;
            let after=self.core.coordinator().surface(d.window).ok_or("missing committed surface")?;
            if submitted.lease.is_some()||after.current()!=content||after.generation()!=before+1||
                self.core.coordinator().window(d.window).and_then(|w|w.committed())!=Some(size)||
                self.core.active_uses()!=uses||self.core.retained_buffers()!=retained {
                return Err("activation changed content, geometry or lease ownership".into());
            }
            if resize_end{
                if role.resize_pending.map(|(_,size,_)|size)!=Some(size){return Err("resize end geometry mismatch".into());}
                role.resize_pending=None;role.resize_ack=false;scene.resize_end_commits+=1;
                emit(format!("INTERACTIVE_COMMIT {} {} 0 {} {} {}",d.ordinal,serial,after.generation(),size.width,size.height));
            }else{
                role.activation=None;role.activation_ack=false;scene.activation_commits+=1;
                emit(format!("ACTIVATE_COMMIT {} {} {} {} {} {}",d.ordinal,serial,u8::from(active),after.generation(),size.width,size.height));
            }
            return Ok(());
        }
        // Geometry is taken from the actual validated wire buffer, not the
        // configure suggestion or another mutable window model.
        let preview=surface.preview();
        let layout=preview.buffer.map(|id| {
            self.wire_buffers.get(&id).and_then(|wire|wire.data::<Buffer>())
                .map(|buffer|buffer.layout).ok_or("missing imported buffer layout")
        }).transpose()?;
        let size=layout.map(|l|l.logical_size(preview)).transpose().map_err(|e|format!("{e:?}"))?;
        if !role.configured {
            if size.is_some(){return Err("initial commit must be empty".into());}
            let top=role.top.as_ref().ok_or("missing toplevel")?;
            let x=role.xdg.as_ref().ok_or("missing XDG resource")?;
            let initial=self.core.commit(conn,d.wire,None).map_err(|e|format!("{e:?}"))?;
            if initial.lease.is_some(){return Err("initial empty commit returned a lease".into());}
            scene.serial=scene.serial.checked_add(1).ok_or("serial overflow")?;
            self.core.configure(d.window,scene.serial,SIZE).map_err(|e|format!("{e:?}"))?;
            top.configure(64,32,Vec::new());x.configure(scene.serial);role.configured=true;
            emit(format!("CONFIGURE {} {} {}",d.ordinal,d.wire,scene.serial));return Ok(());
        }
        let resizing=role.resize_pending;
        if let Some((_,wanted,true))=resizing {
            if !role.resize_ack||!role.attachment_pending||size!=Some(wanted){return Err("resize buffer does not match acknowledged suggestion".into());}
        }
        let submitted=self.core.commit(conn,d.wire,size).map_err(|e|format!("{e:?}"))?;
        role.attachment_pending=false;
        let generation=submitted.committed.surface.generation;
        let lease=submitted.lease.ok_or("only new attachment commits supported")?;
        let mut bytes=[0u8;BYTES];
        lease.backing().read_exact_at(&mut bytes,0).map_err(|e|e.to_string())?;
        let content=scene.budget.copy(layout.ok_or("missing layout")?,&bytes).map_err(|e|format!("{e:?}"))?;
        let actual=self.core.coordinator().window(d.window).and_then(|w|w.committed()).ok_or("missing mapped size")?;
        if Some(actual)!=size {return Err("canonical mapped size mismatch".into());}
        if self.resize||self.interactive {emit(format!("GEOMETRY {} {} {} {} {}",d.ordinal,d.wire,generation,actual.width,actual.height));}
        if let Some((serial,_,true))=resizing{
            role.resize_pending=None;role.resize_ack=false;scene.resize_commits+=1;
            emit(format!("INTERACTIVE_COMMIT {} {} 1 {} {} {}",d.ordinal,serial,generation,actual.width,actual.height));
        }
        let buffer=lease.buffer();
        scene.content.insert(d.window,(d.ordinal,content));scene.commits+=1;
        emit(format!("COMMIT {} {} {} {:?} {} {}",d.ordinal,d.wire,generation,buffer,bytes[0],BYTES));
        scene.render(&self.core)?;
        match self.core.complete(lease).map_err(|(e,_)|format!("{e:?}"))? {
            Completion::Release{client,object,buffer:id} if client==conn && id==buffer=>{
                let wire=self.wire_buffers.get(&id).ok_or("release resource missing")?;
                if wire.id().protocol_id()!=object{return Err("release wire identity mismatch".into());}
                wire.release();emit(format!("RELEASE {} {} {} {:?}",d.ordinal,d.wire,object,id));
            }
            _=>return Err("unexpected canonical completion".into()),
        }
        // Trusted fixture policy, not a client-authorized resize request.
        // Suggest a smaller B after the first map. Its old mapped size and
        // content stay live until the next actual attachment commit.
        if self.resize && d.ordinal==2 && generation==2 {
            let role=scene.roles.get(&d.window).ok_or("missing resize role")?;
            let top=role.top.as_ref().ok_or("missing resize toplevel")?;
            let x=role.xdg.as_ref().ok_or("missing resize resource")?;
            scene.serial=scene.serial.checked_add(1).ok_or("serial overflow")?;
            self.core.configure(d.window,scene.serial,Size{width:48,height:32}).map_err(|e|format!("{e:?}"))?;
            if self.core.coordinator().window(d.window).and_then(|w|w.committed())!=Some(SIZE) {
                return Err("configure changed committed size".into());
            }
            top.configure(48,32,Vec::new());x.configure(scene.serial);
            emit(format!("CONFIGURE {} {} {}",d.ordinal,d.wire,scene.serial));
            emit(format!("RESIZE_OFFER {} {} {} 64 48",d.ordinal,d.wire,scene.serial));
        }
        Ok(())
    }
}
impl Dispatch<wl_surface::WlSurface,SurfaceData> for State {
    fn request(s:&mut Self,c:&Client,r:&wl_surface::WlSurface,req:wl_surface::Request,d:&SurfaceData,_:&DisplayHandle,_:&mut DataInit<'_,Self>){
        let Some(d)=*d.lock().unwrap() else {r.post_error(0u32,"missing surface");return};
        let conn=c.get_data::<Connection>().unwrap();
        match req {
            wl_surface::Request::Attach{buffer:Some(buffer),x:0,y:0}=>{
                let id=buffer.data::<Buffer>().and_then(|b|*b.canonical.lock().ok()?);
                let Some(id)=id else {r.post_error(0u32,"unregistered buffer");return};
                if let Err(e)=s.core.attach(conn.canonical,d.wire,Some(id)){r.post_error(0u32,format!("attach: {e:?}"));}
                else{s.xdg.as_mut().unwrap().roles.get_mut(&d.window).unwrap().attachment_pending=true;}
            }
            wl_surface::Request::Damage{..}|wl_surface::Request::Destroy=>{}
            wl_surface::Request::Commit=>{if let Err(e)=s.surface_commit(d){r.post_error(0u32,e);}}
            _=>r.post_error(0u32,"unsupported wl_surface request"),
        }
    }
    fn destroyed(s:&mut Self,_:WireClientId,_:&wl_surface::WlSurface,d:&SurfaceData){
        if let Some(d)=d.lock().unwrap().take() {
            if let Some(conn)=s.connection(d.ordinal) {
                s.core.destroy(conn,d.wire).expect("canonical surface destroy");
                s.xdg.as_mut().unwrap().retire(&s.core,&[d.window]).expect("scene retirement");
            }
        }
    }
}
