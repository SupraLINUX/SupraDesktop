//! Controlled pointer scenario: Rust decides target and local coordinates.
//! The C adapter only maps canonical window IDs to live Wayland resources.
use std::io::{self,Write};
use supra_window::{WindowId,Size,cpu_content::ingress::XdgIngress,input::{Origin,Point,pointer::{Pointer,Event}}};
use super::{W,H};

#[derive(Default)]
pub(super) struct Probe { pointer:Pointer }
const OUTPUT:Size=Size{width:W,height:H};
const LEFT:u32=272;
fn point(x:i64,y:i64)->Point { Point{x,y} }
fn origin(window:WindowId,x:i64,y:i64)->Origin { Origin{window,position:point(x,y)} }
fn emit(writer:&mut impl Write,events:Vec<Event>,a:Option<WindowId>,b:WindowId)->io::Result<()> {
    for event in events {
        let (window,kind,x,y)=match event {
            Event::Enter(h)=>(h.window,'E',h.local.x,h.local.y),
            Event::Leave(w)=>(w,'L',0,0),
            Event::Motion(h)=>(h.window,'M',h.local.x,h.local.y),
            Event::Button{window,code,pressed}=>(window,'B',i64::from(code),i64::from(pressed)),
        };
        let id=if Some(window)==a {1} else {assert_eq!(window,b);2};
        writeln!(writer,"PTR {id} {kind} {x} {y}")?;
    }
    Ok(())
}
impl Probe {
    pub(super) fn cross(&mut self,i:&XdgIngress,a:WindowId,b:WindowId,w:&mut impl Write)->io::Result<()> {
        let o=[origin(a,-17,0),origin(b,37,19)];
        let c=i.coordinator();
        // A was raised by the existing scene policy. Press A, move outside
        // A over B, release to A, then focus B without changing keyboard focus.
        emit(w,self.pointer.motion(c,OUTPUT,&o,point(40,20)).unwrap(),Some(a),b)?;
        emit(w,self.pointer.button(c,OUTPUT,&o,LEFT,true).unwrap(),Some(a),b)?;
        emit(w,self.pointer.motion(c,OUTPUT,&o,point(155,50)).unwrap(),Some(a),b)?;
        emit(w,self.pointer.button(c,OUTPUT,&o,LEFT,false).unwrap(),Some(a),b)
    }
    pub(super) fn regrab(&mut self,i:&XdgIngress,a:WindowId,b:WindowId,w:&mut impl Write)->io::Result<()> {
        let o=[origin(a,-17,0),origin(b,37,19)];
        let c=i.coordinator();
        emit(w,self.pointer.motion(c,OUTPUT,&o,point(10,10)).unwrap(),Some(a),b)?;
        emit(w,self.pointer.button(c,OUTPUT,&o,LEFT,true).unwrap(),Some(a),b)
    }
    pub(super) fn retired(&mut self,i:&XdgIngress,a:WindowId,b:WindowId,w:&mut impl Write)->io::Result<()> {
        self.pointer.retire(a);
        let o=[origin(b,37,19)];
        let c=i.coordinator();
        assert!(self.pointer.motion(c,OUTPUT,&o,point(155,50)).unwrap().is_empty());
        // Release of dead client's grab must not be delivered to B.
        emit(w,self.pointer.button(c,OUTPUT,&o,LEFT,false).unwrap(),None,b)
    }
    pub(super) fn unmap(&mut self,b:WindowId,w:&mut impl Write)->io::Result<()> {
        emit(w,self.pointer.unmap(b),None,b)
    }
}
