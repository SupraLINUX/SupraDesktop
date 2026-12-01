//! Controlled input across four real connection lifetimes.
use super::{Connection,W,H};
use std::{collections::BTreeMap,io::{self,Write}};
use supra_window::{WindowId,Size,cpu_content::ingress::XdgIngress,input::{Origin,Point,keyboard::{Keyboard,Event as KeyEvent,Modifiers},pointer::{Pointer,Event as PtrEvent}}};

type Live=BTreeMap<u32,Connection>;
const OUTPUT:Size=Size{width:W,height:H};
const NORMAL:Modifiers=Modifiers{depressed:0,latched:0,locked:0,group:0};
const SHIFT:Modifiers=Modifiers{depressed:1,..NORMAL};
const LEFT:u32=272;
const POS:Point=Point{x:10,y:20};

#[derive(Default)]
pub(super) struct Probe { pointer:Pointer,keyboard:Keyboard }

fn origins(i:&XdgIngress,live:&Live)->Vec<Origin> {
    live.iter().filter(|(_,c)|i.coordinator().mapped_size(c.window).is_some()).map(|(&id,c)|{
        let x=match id { 1|4=>0,2=>-100,3=>100,_=>unreachable!() };
        Origin{window:c.window,position:Point{x,y:0}}
    }).collect()
}
fn target(live:&Live,window:WindowId)->u32 {
    live.iter().find(|(_,c)|c.window==window).map(|(&id,_)|id).expect("live input target")
}
fn pointer(w:&mut impl Write,live:&Live,events:Vec<PtrEvent>)->io::Result<()> {
    for e in events {
        let (window,kind,x,y)=match e {
            PtrEvent::Enter(h)=>(h.window,'E',h.local.x,h.local.y),
            PtrEvent::Leave(window)=>(window,'L',0,0),
            PtrEvent::Motion(h)=>(h.window,'M',h.local.x,h.local.y),
            PtrEvent::Button{window,code,pressed}=>(window,'B',i64::from(code),i64::from(pressed)),
        };
        writeln!(w,"PTR {} {kind} {x} {y}",target(live,window))?;
    }
    Ok(())
}
fn keyboard(w:&mut impl Write,live:&Live,events:Vec<KeyEvent>)->io::Result<()> {
    for e in events {
        match e {
            KeyEvent::Leave(window)=>writeln!(w,"KEY {} L",target(live,window))?,
            KeyEvent::Enter{window,keys}=>{
                write!(w,"KEY {} E",target(live,window))?;
                for code in keys { write!(w," {code}")?; }
                writeln!(w)?;
            }
            KeyEvent::Key{window,code,pressed}=>writeln!(w,"KEY {} K {code} {}",target(live,window),u32::from(pressed))?,
            KeyEvent::Modifiers{window,state}=>writeln!(w,"KEY {} M {} {} {} {}",target(live,window),state.depressed,state.latched,state.locked,state.group)?,
        }
    }
    Ok(())
}
fn activate(i:&mut XdgIngress,live:&Live,id:u32,o:&[Origin]) {
    let hit=i.activate_at(OUTPUT,o,POS).unwrap().unwrap();
    assert_eq!(hit.window,live[&id].window);
}
impl Probe {
    pub(super) fn mapped(&mut self,i:&mut XdgIngress,live:&Live,id:u32,w:&mut impl Write)->io::Result<()> {
        if id==2||id==3 {
            assert_eq!(i.coordinator().focus(),Some(live[&1].window));
            return Ok(());
        }
        let o=origins(i,live);
        activate(i,live,id,&o);
        let c=i.coordinator();
        pointer(w,live,self.pointer.motion(c,OUTPUT,&o,POS).unwrap())?;
        keyboard(w,live,self.keyboard.sync(c))?;
        if id==1 {
            pointer(w,live,self.pointer.button(c,OUTPUT,&o,LEFT,true).unwrap())?;
            keyboard(w,live,self.keyboard.key(c,42,true,SHIFT).unwrap())?;
        } else {
            assert_eq!(id,4);
            keyboard(w,live,self.keyboard.key(c,30,true,NORMAL).unwrap())?;
            keyboard(w,live,self.keyboard.key(c,30,false,NORMAL).unwrap())?;
            pointer(w,live,self.pointer.button(c,OUTPUT,&o,LEFT,true).unwrap())?;
            pointer(w,live,self.pointer.button(c,OUTPUT,&o,LEFT,false).unwrap())?;
        }
        Ok(())
    }
    pub(super) fn retired(&mut self,i:&mut XdgIngress,live:&Live,id:u32,window:WindowId,w:&mut impl Write)->io::Result<()> {
        self.pointer.retire(window);
        self.keyboard.retire(window);
        if id==1 {
            let o=origins(i,live);
            activate(i,live,2,&o);
            let c=i.coordinator();
            assert!(self.pointer.motion(c,OUTPUT,&o,POS).unwrap().is_empty());
            // Drain A's dead grab. B receives enter, not A's release.
            pointer(w,live,self.pointer.button(c,OUTPUT,&o,LEFT,false).unwrap())?;
            keyboard(w,live,self.keyboard.sync(c))?;
            keyboard(w,live,self.keyboard.key(c,42,false,NORMAL).unwrap())?;
        } else if id==2||id==3 {
            assert_eq!(i.coordinator().focus(),Some(live[&4].window));
        } else {
            assert!(live.is_empty()&&i.coordinator().focus().is_none());
        }
        Ok(())
    }
    pub(super) fn unmapped(&mut self,i:&XdgIngress,live:&Live,id:u32,w:&mut impl Write)->io::Result<()> {
        pointer(w,live,self.pointer.unmap(live[&id].window))?;
        keyboard(w,live,self.keyboard.sync(i.coordinator()))
    }
}
