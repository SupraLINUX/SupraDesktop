//! Disposable synthetic seat: canonical input policy, real wl_pointer events.
use std::{collections::BTreeMap,fs::File,sync::Arc};
use super::{State,Connection,emit,keyboard::KeySeat};
use supra_window::{Size,WindowId,async_commit::AsyncCoordinator,input::{hit_test,Origin,Point,pointer::{Pointer,Event},resize::{Resize,Edge,Limits,Geometry,Request as ResizeRequest}}};
use wayland_server::{Client,DataInit,Dispatch,DisplayHandle,GlobalDispatch,New,Resource,
    backend::ClientId as WireClientId,protocol::{wl_seat,wl_pointer,wl_surface,wl_keyboard}};
type Core=AsyncCoordinator<Arc<File>>;
const OUTPUT:Size=Size{width:96,height:32};
#[derive(Default)]
pub(super) struct Seat {
    policy:Pointer,
    keyboard:Option<KeySeat>,
    resize:Option<Resize>,
    surfaces:BTreeMap<WindowId,(usize,wl_surface::WlSurface)>,
    pointers:BTreeMap<usize,wl_pointer::WlPointer>,
    serial:u32,sequence:usize,host:bool,host_position:Option<Point>,
}
impl Seat {
    pub(super) fn new(host:bool,keyboard:Option<KeySeat>,interactive:bool)->Self {Self{host,keyboard,resize:interactive.then(Resize::default),..Self::default()}}
    pub(super) fn surface(&mut self,id:WindowId,ordinal:usize,resource:wl_surface::WlSurface){
        self.surfaces.insert(id,(ordinal,resource));
    }
    pub(super) fn retire(&mut self,id:WindowId,core:&Core){
        self.policy.retire(id);
        if let Some(resize)=self.resize.as_mut(){resize.retire(id);}
        if let Some(keyboard)=self.keyboard.as_mut(){keyboard.retire(id);}
        if let Some((ordinal,_))=self.surfaces.remove(&id) {
            emit(format!("SEAT_RETIRED {ordinal} {}",core.coordinator().focus().is_none()));
        }
    }
    fn deliver(&mut self,events:Vec<Event>)->Result<(),String>{
        for e in events {
            let window=match e {Event::Enter(h)|Event::Motion(h)=>h.window,
                Event::Leave(id)|Event::Button{window:id,..}=>id};
            let (ordinal,surface)=self.surfaces.get(&window).cloned().ok_or("missing surface")?;
            let pointer=self.pointers.get(&ordinal).cloned().ok_or("missing pointer")?;
            if !surface.is_alive()||!pointer.is_alive(){return Err("dead resource".into());}
            self.serial=self.serial.checked_add(1).ok_or("serial overflow")?;
            let n=self.serial;
            match e {
                Event::Enter(h)=>{pointer.enter(n,&surface,h.local.x as f64,h.local.y as f64);
                    emit(format!("POINTER {ordinal} E {} {}",h.local.x,h.local.y));}
                Event::Leave(_)=>{pointer.leave(n,&surface);emit(format!("POINTER {ordinal} L"));}
                Event::Motion(h)=>{pointer.motion(n,h.local.x as f64,h.local.y as f64);
                    emit(format!("POINTER {ordinal} M {} {}",h.local.x,h.local.y));}
                Event::Button{code,pressed,..}=>{
                    pointer.button(n,n,code,if pressed{wl_pointer::ButtonState::Pressed}else{wl_pointer::ButtonState::Released});
                    emit(format!("POINTER {ordinal} B {code} {}",u8::from(pressed)));
                    if pressed && self.policy.grab_press().is_some_and(|p|p.window==window&&p.code==code){
                        if let Some(resize)=self.resize.as_mut(){
                            resize.record_press(&self.policy,window,code,n).map_err(|e|format!("{e:?}"))?;
                        }
                    }
                }
            }
        }
        Ok(())
    }
    fn motion(&mut self,core:&Core,origins:&[Origin],p:Point)->Result<(),String>{
        let events=self.policy.motion(core.coordinator(),OUTPUT,origins,p).map_err(|e|format!("{e:?}"))?;
        if self.resize.as_ref().is_some_and(|r|r.active_window().is_some()){
            // The canonical pointer still tracks physical input and implicit
            // press identity; the operation owns delivery until release.
            return Ok(());
        }
        self.deliver(events)
    }
    fn button(&mut self,core:&Core,origins:&[Origin],pressed:bool)->Result<(),String>{
        let events=self.policy.button(core.coordinator(),OUTPUT,origins,272,pressed).map_err(|e|format!("{e:?}"))?;
        if self.resize.as_ref().is_some_and(|r|r.active_window().is_some()){return Ok(());}
        self.deliver(events)
    }
    fn focus(&mut self,core:&mut Core,origins:&[Origin],p:Point)->Result<(),String>{
        let hit=core.activate_at(OUTPUT,origins,p).map_err(|e|format!("{e:?}"))?.ok_or("focus miss")?;
        if core.coordinator().focus()!=Some(hit.window){return Err("canonical focus mismatch".into());}
        emit(format!("FOCUS {}",self.surfaces.get(&hit.window).ok_or("missing focus resource")?.0));
        if let Some(keyboard)=self.keyboard.as_mut(){keyboard.sync(core.coordinator(),&self.surfaces,&mut self.serial)?;}
        Ok(())
    }
    pub(super) fn request_resize(&mut self,core:&Core,origins:&[Origin],window:WindowId,serial:u32)->Result<bool,String>{
        let Some(resize)=self.resize.as_mut() else{return Ok(false)};
        let Some(origin)=origins.iter().find(|o|o.window==window) else{return Ok(false)};
        if resize.begin(&self.policy,core.coordinator(),ResizeRequest{
            window,serial,origin:origin.position,edge:Edge::Right,
            limits:Limits{min:Size{width:16,height:32},max:Size{width:64,height:32}},
        }).is_err(){return Ok(false);}
        // XDG interactive resize transfers device focus to the compositor.
        // Do not abandon the canonical initiating press: its release ends
        // the operation, and the next hit-test restores normal delivery.
        self.deliver(vec![Event::Leave(window)])?;
        Ok(true)
    }
    pub(super) fn resize_end(&mut self,core:&Core,origins:&[Origin])->Result<Option<WindowId>,String>{
        let ended=self.resize.as_mut().and_then(|r|r.sync(&self.policy,core.coordinator()));
        if ended.is_some(){
            let p=self.policy.position().ok_or("missing resize end position")?;
            if let Some(hit)=hit_test(core.coordinator(),OUTPUT,origins,p).map_err(|e|format!("{e:?}"))?{
                self.deliver(vec![Event::Enter(hit)])?;
            }
        }
        Ok(ended)
    }
    pub(super) fn resize_suggestion(&self,core:&Core)->Result<Option<(WindowId,Geometry)>,String>{
        let Some(resize)=self.resize.as_ref() else{return Ok(None)};
        let Some(window)=resize.active_window() else{return Ok(None)};
        Ok(resize.suggestion(&self.policy,core.coordinator()).map_err(|e|format!("{e:?}"))?.map(|g|(window,g)))
    }
    /// Decode actual host client callbacks passed by the trusted private
    /// runner. Never expose this channel as a client protocol global.
    fn host_event(&mut self,core:&mut Core,origins:&[Origin],command:&str)->Result<(),String>{
        let fields=command.split_ascii_whitespace().collect::<Vec<_>>();
        if self.sequence>=if self.resize.is_some(){10}else{9} {return Err("too many host fixture events".into());}
        match fields.as_slice() {
            ["host",kind @ ("E"|"M"),x,y]=>{
                let p=Point{x:x.parse().map_err(|_|"invalid host x")?,y:y.parse().map_err(|_|"invalid host y")?};
                if !(0..96).contains(&p.x)||!(0..32).contains(&p.y)||
                    (*kind=="E")!=self.host_position.is_none(){return Err("invalid host entry/motion".into());}
                self.motion(core,origins,p)?;
                self.host_position=Some(p);
            }
            ["host","B","272",state @ ("0"|"1")]=>{
                let p=self.host_position.ok_or("host button without entry")?;
                let pressed=*state=="1";
                self.button(core,origins,pressed)?;
                if pressed {self.focus(core,origins,p)?;}
            }
            _=>return Err("unsupported host fixture event".into()),
        }
        self.sequence+=1;
        Ok(())
    }
    pub(super) fn exercise(&mut self,core:&mut Core,origins:&[Origin],command:&str)->Result<(),String>{
        if command.starts_with("key ") {
            return self.keyboard.as_mut().ok_or("keyboard outside fixture")?.host_event(core.coordinator(),&self.surfaces,&mut self.serial,command);
        }
        if self.host {return self.host_event(core,origins,command);}
        let a=Point{x:8,y:8};let b=Point{x:80,y:8};
        match (self.sequence,command) {
            (0,"raise-a")=>{
                self.motion(core,origins,a)?;self.button(core,origins,true)?;
                self.focus(core,origins,a)?;self.motion(core,origins,b)?;self.button(core,origins,false)?;
            }
            (1,"focus-b")=>{
                if core.coordinator().focus().is_some(){return Err("dead focus retained".into());}
                self.button(core,origins,true)?;self.focus(core,origins,b)?;self.button(core,origins,false)?;
            }
            (2,"focus-c")=>{
                if core.coordinator().focus().is_some(){return Err("dead focus retained".into());}
                self.motion(core,origins,a)?;self.button(core,origins,true)?;
                self.focus(core,origins,a)?;self.button(core,origins,false)?;
            }
            _=>return Err("invalid private fixture command".into()),
        }
        self.sequence+=1;Ok(())
    }
    pub(super) fn finish(&self)->Result<(),String>{
        if self.sequence!=(if self.resize.is_some(){10}else if self.host {9}else{3})||!self.surfaces.is_empty()||!self.pointers.is_empty(){
            return Err("incomplete seat retirement".into());
        }
        if let Some(keyboard)=self.keyboard.as_ref(){keyboard.finish()?;}
        if self.resize.as_ref().is_some_and(|r|r.active_window().is_some()){return Err("live resize at cleanup".into());}
        emit("SEAT_CLEAN".to_owned());Ok(())
    }
}
pub(super) fn global(handle:&DisplayHandle){handle.create_global::<State,wl_seat::WlSeat,_>(1,());}
impl GlobalDispatch<wl_seat::WlSeat,()> for State {
    fn bind(s: &mut Self,_:&DisplayHandle,c:&Client,new:New<wl_seat::WlSeat>,_:&(),init:&mut DataInit<'_,Self>){
        let ordinal=c.get_data::<Connection>().expect("connection").ordinal;
        let seat=s.xdg.as_ref().unwrap().seat.as_ref().unwrap();
        let mut caps=wl_seat::Capability::Pointer;
        if seat.keyboard.is_some(){caps|=wl_seat::Capability::Keyboard;}
        init.init(new,ordinal).capabilities(caps);
    }
}
impl Dispatch<wl_seat::WlSeat,usize> for State {
    fn request(s:&mut Self,_:&Client,r:&wl_seat::WlSeat,req:wl_seat::Request,ordinal:&usize,_:&DisplayHandle,init:&mut DataInit<'_,Self>){
        match req {
            wl_seat::Request::GetPointer{id}=>{
                let p=init.init(id,*ordinal);
                let seat=s.xdg.as_mut().unwrap().seat.as_mut().unwrap();
                if seat.pointers.contains_key(ordinal){r.post_error(0u32,"duplicate fixture pointer");}
                else {seat.pointers.insert(*ordinal,p);}
            }
            wl_seat::Request::GetKeyboard{id}=>{
                let seat=s.xdg.as_mut().unwrap().seat.as_mut().unwrap();
                if let Some(keyboard)=seat.keyboard.as_mut(){
                    let resource=init.init(id,*ordinal);
                    if let Err(error)=keyboard.register(*ordinal,resource){r.post_error(0u32,error);}
                }else{init.post_error(id,0u32,"keyboard outside fixture");}
            }
            wl_seat::Request::GetTouch{id}=>{init.post_error(id,0u32,"touch outside fixture");}
            _=>r.post_error(0u32,"unsupported seat request"),
        }
    }
}
impl Dispatch<wl_pointer::WlPointer,usize> for State {
    fn request(_: &mut Self,_:&Client,r:&wl_pointer::WlPointer,req:wl_pointer::Request,_:&usize,_:&DisplayHandle,_:&mut DataInit<'_,Self>){
        match req {wl_pointer::Request::SetCursor{surface:None,..}=>{},_=>r.post_error(0u32,"cursor outside fixture")}
    }
    fn destroyed(s:&mut Self,_:WireClientId,r:&wl_pointer::WlPointer,ordinal:&usize){
        if let Some(seat)=s.xdg.as_mut().and_then(|x|x.seat.as_mut()){
            if seat.pointers.get(ordinal).is_some_and(|p|p.id()==r.id()){seat.pointers.remove(ordinal);}
        }
    }
}

impl Dispatch<wl_keyboard::WlKeyboard,usize> for State {
    fn request(_: &mut Self,_:&Client,r:&wl_keyboard::WlKeyboard,_:wl_keyboard::Request,_:&usize,_:&DisplayHandle,_:&mut DataInit<'_,Self>){
        r.post_error(0u32,"unsupported keyboard request");
    }
    fn destroyed(s:&mut Self,_:WireClientId,r:&wl_keyboard::WlKeyboard,ordinal:&usize){
        if let Some(keyboard)=s.xdg.as_mut().and_then(|x|x.seat.as_mut()).and_then(|seat|seat.keyboard.as_mut()){
            if keyboard.resources.get(ordinal).is_some_and(|k|k.id()==r.id()){keyboard.resources.remove(ordinal);}
        }
    }
}
