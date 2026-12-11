//! Trusted seat keyboard state and delivery transitions, independent of
//! renderer and wire. Canonical focus remains in the coordinator. The last
//! announced target is only a delivery cursor, never a focus authority.
//! Backend serializes focus/resource transitions and device events.
use super::{keyboard_target,FocusView};
use crate::WindowId;
use std::collections::BTreeSet;

const MAX_HELD:usize=256;
const MAX_EVDEV_CODE:u32=767;

#[derive(Clone,Copy,Debug,Default,PartialEq,Eq)]
pub struct Modifiers {
    pub depressed:u32,
    pub latched:u32,
    pub locked:u32,
    pub group:u32,
}

#[derive(Clone,Debug,PartialEq,Eq)]
pub enum Event {
    Leave(WindowId),
    Enter{window:WindowId,keys:Vec<u32>},
    Key{window:WindowId,code:u32,pressed:bool},
    Modifiers{window:WindowId,state:Modifiers},
}

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Error { InvalidCode,UnbalancedKey,TooManyKeys }

#[derive(Default)]
pub struct Keyboard {
    announced:Option<WindowId>,
    held:BTreeSet<u32>,
    modifiers:Modifiers,
}

impl Keyboard {
    /// After every canonical focus change, before subsequent input.
    /// For destroyed resources call retire first; for live unmap call
    /// sync after the canonical commit but before destroying the surface.
    /// A transport failure must invalidate its affected resource.
    pub fn sync(&mut self,core:&impl FocusView)->Vec<Event> {
        let next=keyboard_target(core);
        if self.announced==next { return Vec::new(); }
        let mut events=Vec::new();
        if let Some(old)=self.announced { events.push(Event::Leave(old)); }
        if let Some(window)=next {
            events.push(Event::Enter{window,keys:self.held.iter().copied().collect()});
            events.push(Event::Modifiers{window,state:self.modifiers});
        }
        self.announced=next;
        events
    }

    /// Dead resource cannot receive leave. Held state belongs to the seat,
    /// not to the retired window; the next enter carries current keys.
    /// Caller must clear the canonical dead focus before syncing.
    pub fn retire(&mut self,window:WindowId) {
        if self.announced==Some(window) { self.announced=None; }
    }

    /// Trusted keymap adapter provides resulting modifier state after each
    /// balanced physical transition. No keymap computation or repeat here.
    /// Rejected input changes neither the delivery cursor nor seat state.
    pub fn key(&mut self,core:&impl FocusView,code:u32,pressed:bool,state:Modifiers)->Result<Vec<Event>,Error> {
        if !(1..=MAX_EVDEV_CODE).contains(&code) { return Err(Error::InvalidCode); }
        if self.held.contains(&code)==pressed { return Err(Error::UnbalancedKey); }
        if pressed&&self.held.len()>=MAX_HELD { return Err(Error::TooManyKeys); }
        // Announce the state before the transition, so a release cannot
        // arrive without its corresponding logical down state on the client.
        let mut events=self.sync(core);
        if pressed { self.held.insert(code); } else { self.held.remove(&code); }
        if let Some(window)=self.announced {
            events.push(Event::Key{window,code,pressed});
        }
        events.extend(self.update_modifiers(state));
        Ok(events)
    }

    /// A host protocol can deliver key and modifier events separately.
    /// Retain the last observed modifier state until its actual update.
    pub fn key_with_current_modifiers(&mut self,core:&impl FocusView,code:u32,pressed:bool)->Result<Vec<Event>,Error> {
        self.key(core,code,pressed,self.modifiers)
    }

    fn update_modifiers(&mut self,state:Modifiers)->Vec<Event> {
        if self.modifiers==state { return Vec::new(); }
        self.modifiers=state;
        self.announced.map(|window|vec![Event::Modifiers{window,state}]).unwrap_or_default()
    }

    /// Trusted non-key state change, e.g. layout selection. Deliver only
    /// to keyboard focus in this lab (pointer-focus modifier policy omitted).
    pub fn modifiers(&mut self,core:&impl FocusView,state:Modifiers)->Vec<Event> {
        let mut events=self.sync(core);
        events.extend(self.update_modifiers(state));
        events
    }
}
