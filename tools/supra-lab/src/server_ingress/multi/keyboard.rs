//! Synthetic keyboard fixture using actual canonical scene focus transitions.
use std::io::{self,Write};
use supra_window::{WindowId,cpu_content::ingress::XdgIngress,input::keyboard::{Keyboard,Event,Modifiers}};

#[derive(Default)]
pub(super) struct Probe { keyboard:Keyboard }
const NORMAL:Modifiers=Modifiers{depressed:0,latched:0,locked:0,group:0};
const SHIFT:Modifiers=Modifiers{depressed:1,..NORMAL};

fn emit(w:&mut impl Write,events:Vec<Event>,a:Option<WindowId>,b:WindowId)->io::Result<()> {
    for event in events {
        let window=match &event {
            Event::Leave(window)|Event::Enter{window,..}|Event::Key{window,..}|Event::Modifiers{window,..}=>*window,
        };
        let id=if Some(window)==a {1} else {assert_eq!(window,b);2};
        write!(w,"KEY {id}")?;
        match event {
            Event::Enter{keys,..}=>{
                write!(w," E")?;
                for key in keys { write!(w," {key}")?; }
                writeln!(w)?;
            }
            Event::Leave(_)=>writeln!(w," L")?,
            Event::Key{code,pressed,..}=>writeln!(w," K {code} {}",u32::from(pressed))?,
            Event::Modifiers{state,..}=>writeln!(w," M {} {} {} {}",state.depressed,state.latched,state.locked,state.group)?,
        }
    }
    Ok(())
}
impl Probe {
    pub(super) fn stacked(&mut self,i:&XdgIngress,a:WindowId,b:WindowId,w:&mut impl Write)->io::Result<()> {
        let c=i.coordinator();
        assert_eq!(c.focus(),Some(b));
        emit(w,self.keyboard.sync(c),Some(a),b)?;
        emit(w,self.keyboard.key(c,42,true,SHIFT).unwrap(),Some(a),b)
    }
    pub(super) fn reversed(&mut self,i:&XdgIngress,a:WindowId,b:WindowId,w:&mut impl Write)->io::Result<()> {
        let c=i.coordinator();
        assert_eq!(c.focus(),Some(a));
        emit(w,self.keyboard.sync(c),Some(a),b)?;
        emit(w,self.keyboard.key(c,30,true,SHIFT).unwrap(),Some(a),b)
    }
    pub(super) fn crossed(&mut self,i:&XdgIngress,a:WindowId,b:WindowId,w:&mut impl Write)->io::Result<()> {
        let c=i.coordinator();
        assert_eq!(c.focus(),Some(a));
        // Pointer is over B, but keyboard focus remains A.
        emit(w,self.keyboard.key(c,31,true,SHIFT).unwrap(),Some(a),b)?;
        emit(w,self.keyboard.key(c,31,false,SHIFT).unwrap(),Some(a),b)
    }
    pub(super) fn retired(&mut self,i:&XdgIngress,a:WindowId,b:WindowId,w:&mut impl Write)->io::Result<()> {
        self.keyboard.retire(a);
        let c=i.coordinator();
        assert_eq!(c.focus(),Some(b));
        emit(w,self.keyboard.sync(c),None,b)?;
        emit(w,self.keyboard.key(c,30,false,SHIFT).unwrap(),None,b)?;
        emit(w,self.keyboard.key(c,42,false,NORMAL).unwrap(),None,b)
    }
    pub(super) fn unmapped(&mut self,i:&XdgIngress,b:WindowId,w:&mut impl Write)->io::Result<()> {
        assert_eq!(i.coordinator().focus(),None);
        emit(w,self.keyboard.sync(i.coordinator()),None,b)
    }
}
