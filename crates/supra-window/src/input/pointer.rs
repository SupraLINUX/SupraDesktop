//! Trusted logical pointer routing. The compositor owns device events;
//! protocol serials, timestamps, cursor surfaces and keyboard state are
//! separate transport concerns. One seat, bounded button set, integer points.
use super::{hit_test,Error,Hit,Origin,Point,SceneView};
use crate::{Size,WindowId};
use std::collections::BTreeSet;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Event {
    Enter(Hit), Leave(WindowId), Motion(Hit),
    Button{window:WindowId,code:u32,pressed:bool},
}
/// Identity of the initiating physical button, not a Wayland serial.
/// A new implicit grab always has a distinct epoch, even on the same window.
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct GrabPress {
    pub window:WindowId,
    pub code:u32,
    pub position:Point,
    pub epoch:u64,
}
#[derive(Default)]
pub struct Pointer {
    focus:Option<WindowId>,
    grab:Option<WindowId>,
    buttons:BTreeSet<u32>,
    position:Option<Point>,
    epoch:u64,
    initiating:Option<GrabPress>,
}

impl Pointer {
    /// Only a live initiating press can authorize a compositor operation.
    pub fn grab_press(&self)->Option<GrabPress> { self.initiating }
    pub fn position(&self)->Option<Point> { self.position }
    fn local(origins:&[Origin],window:WindowId,p:Point)->Result<Hit,Error> {
        let o=origins.iter().find(|o|o.window==window).ok_or(Error::InvalidLayout)?;
        let x=p.x.checked_sub(o.position.x).ok_or(Error::InvalidLayout)?;
        let y=p.y.checked_sub(o.position.y).ok_or(Error::InvalidLayout)?;
        Ok(Hit{window,local:Point{x,y}})
    }

    fn transition(&mut self,hit:Option<Hit>,motion:bool)->Vec<Event> {
        let next=hit.map(|h|h.window);
        let mut events=Vec::new();
        if self.focus!=next {
            if let Some(old)=self.focus { events.push(Event::Leave(old)); }
            if let Some(h)=hit { events.push(Event::Enter(h)); }
            self.focus=next;
        } else if motion {
            if let Some(h)=hit { events.push(Event::Motion(h)); }
        }
        events
    }

    /// The transport calls this when an actual resource/role is retired.
    /// A destroyed surface must not receive a leave event. Retain physical
    /// button state so its later release cannot leak into another client.
    pub fn retire(&mut self,window:WindowId) {
        if self.focus==Some(window) { self.focus=None; }
        if self.grab==Some(window) { self.grab=None; self.initiating=None; }
    }

    /// A still-live surface can receive leave before unmap.
    pub fn unmap(&mut self,window:WindowId)->Vec<Event> {
        let leave=self.focus==Some(window);
        self.retire(window);
        if leave { vec![Event::Leave(window)] } else { Vec::new() }
    }

    pub fn motion(&mut self,core:&impl SceneView,output:Size,origins:&[Origin],p:Point)->Result<Vec<Event>,Error> {
        let hit=hit_test(core,output,origins,p)?;
        if self.focus.is_some_and(|w|core.mapped_size(w).is_none()) { self.focus=None; }
        if self.grab.is_some_and(|w|core.mapped_size(w).is_none()) { self.grab=None; self.initiating=None; }
        let target=if self.buttons.is_empty() { hit }
            else { self.grab.map(|w|Self::local(origins,w,p)).transpose()? };
        self.position=Some(p);
        Ok(self.transition(target,true))
    }

    /// Input source supplies balanced physical transitions. No client request
    /// can call this. Releases go to the original implicit grab owner; if
    /// that owner disappeared, held buttons are drained without retargeting.
    pub fn button(&mut self,core:&impl SceneView,output:Size,origins:&[Origin],code:u32,pressed:bool)->Result<Vec<Event>,Error> {
        let p=self.position.ok_or(Error::InvalidLayout)?;
        let hit=hit_test(core,output,origins,p)?;
        if code==0||self.buttons.contains(&code)==pressed||(pressed&&self.buttons.len()>=32) { return Err(Error::InvalidLayout); }
        if self.focus.is_some_and(|w|core.mapped_size(w).is_none()) { self.focus=None; }
        if self.grab.is_some_and(|w|core.mapped_size(w).is_none()) { self.grab=None; self.initiating=None; }
        let next_epoch=if pressed&&self.buttons.is_empty(){Some(self.epoch.checked_add(1).ok_or(Error::InvalidLayout)?)}else{None};
        let mut events=Vec::new();
        if pressed {
            if self.buttons.is_empty() {
                events.extend(self.transition(hit,false));
                self.grab=self.focus;
                self.epoch=next_epoch.expect("validated first press");
                self.initiating=self.grab.map(|window|GrabPress{window,code,position:p,epoch:self.epoch});
            }
            self.buttons.insert(code);
        } else {
            self.buttons.remove(&code);
            if self.initiating.is_some_and(|press|press.code==code){self.initiating=None;}
        }
        if let Some(window)=self.grab { events.push(Event::Button{window,code,pressed}); }
        if self.buttons.is_empty() {
            self.grab=None;
            self.initiating=None;
            events.extend(self.transition(hit,false));
        }
        Ok(events)
    }
}
