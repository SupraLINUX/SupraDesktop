//! Controlled seat probe keyed by canonical window, with exact wire surface
//! IDs only at the transport boundary. Single client, two live surfaces.
use super::{Surface,W,H};
use std::{collections::BTreeMap,io::{self,Write}};
use supra_window::{WindowId,Size,cpu_content::ingress::XdgIngress,input::{
    Origin,Point,pointer::{Pointer,Event as Ptr},keyboard::{Keyboard,Event as Key,Modifiers}}};

type Live=BTreeMap<u32,Surface>;
const OUTPUT:Size=Size{width:W,height:H};
const A:Point=Point{x:10,y:20};
const B:Point=Point{x:100,y:20};
const LEFT:u32=272;
const NORMAL:Modifiers=Modifiers{depressed:0,latched:0,locked:0,group:0};
const SHIFT:Modifiers=Modifiers{depressed:1,..NORMAL};

#[derive(Default)]
pub(super) struct Probe { pointer:Pointer,keyboard:Keyboard }

fn origins(i:&XdgIngress,live:&Live)->Vec<Origin> {
    live.values().filter(|s|i.coordinator().stacking().contains(&s.window)).map(|s|
        Origin{window:s.window,position:Point{x:if s.slot==2 {80} else {-80},y:0}}).collect()
}
fn object(live:&Live,window:WindowId)->u32 {
    live.iter().find(|(_,s)|s.window==window).map(|(&o,_)|o).expect("live surface input target")
}
fn window(live:&Live,slot:u32)->WindowId {
    live.values().find(|s|s.slot==slot).expect("surface slot").window
}
fn activate(i:&mut XdgIngress,live:&Live,origins:&[Origin],point:Point,slot:u32) {
    assert_eq!(i.activate_at(OUTPUT,origins,point).unwrap().unwrap().window,window(live,slot));
}
fn ptr(w:&mut impl Write,live:&Live,events:Vec<Ptr>)->io::Result<()> {
    for e in events {
        let (target,kind,x,y)=match e {
            Ptr::Enter(h)=>(h.window,'E',h.local.x,h.local.y),
            Ptr::Leave(id)=>(id,'L',0,0),
            Ptr::Motion(h)=>(h.window,'M',h.local.x,h.local.y),
            Ptr::Button{window,code,pressed}=>(window,'B',i64::from(code),i64::from(pressed)),
        };
        writeln!(w,"SPTR 1 {} {kind} {x} {y}",object(live,target))?;
    }
    Ok(())
}
fn key(w:&mut impl Write,live:&Live,events:Vec<Key>)->io::Result<()> {
    for e in events {
        match e {
            Key::Leave(id)=>writeln!(w,"SKEY 1 {} L",object(live,id))?,
            Key::Enter{window,keys}=>{
                write!(w,"SKEY 1 {} E",object(live,window))?;
                for code in keys { write!(w," {code}")?; }
                writeln!(w)?;
            }
            Key::Key{window,code,pressed}=>writeln!(w,"SKEY 1 {} K {code} {}",object(live,window),u32::from(pressed))?,
            Key::Modifiers{window,state}=>writeln!(w,"SKEY 1 {} M {} {} {} {}",object(live,window),state.depressed,state.latched,state.locked,state.group)?,
        }
    }
    Ok(())
}

impl Probe {
    pub(super) fn mapped(&mut self,i:&mut XdgIngress,live:&Live,slot:u32,frames:u32,w:&mut impl Write)->io::Result<()> {
        let o=origins(i,live);
        match (slot,frames) {
            (1,1)=>{
                activate(i,live,&o,A,1);
                let c=i.coordinator();
                ptr(w,live,self.pointer.motion(c,OUTPUT,&o,A).unwrap())?;
                key(w,live,self.keyboard.sync(c))?;
                ptr(w,live,self.pointer.button(c,OUTPUT,&o,LEFT,true).unwrap())?;
                key(w,live,self.keyboard.key(c,42,true,SHIFT).unwrap())?;
            }
            (2,1)=>{
                // The pointer grab stays with A even when keyboard moves to B.
                let c=i.coordinator();
                ptr(w,live,self.pointer.motion(c,OUTPUT,&o,B).unwrap())?;
                activate(i,live,&o,B,2);
                let c=i.coordinator();
                key(w,live,self.keyboard.sync(c))?;
                key(w,live,self.keyboard.key(c,42,false,NORMAL).unwrap())?;
                ptr(w,live,self.pointer.button(c,OUTPUT,&o,LEFT,false).unwrap())?;
            }
            (1,2)=>{
                activate(i,live,&o,A,1);
                let c=i.coordinator();
                ptr(w,live,self.pointer.motion(c,OUTPUT,&o,A).unwrap())?;
                key(w,live,self.keyboard.sync(c))?;
                ptr(w,live,self.pointer.button(c,OUTPUT,&o,LEFT,true).unwrap())?;
            }
            (3,1)=>{
                activate(i,live,&o,A,3);
                let c=i.coordinator();
                ptr(w,live,self.pointer.motion(c,OUTPUT,&o,A).unwrap())?;
                key(w,live,self.keyboard.sync(c))?;
                key(w,live,self.keyboard.key(c,30,true,NORMAL).unwrap())?;
                key(w,live,self.keyboard.key(c,30,false,NORMAL).unwrap())?;
                ptr(w,live,self.pointer.button(c,OUTPUT,&o,LEFT,true).unwrap())?;
                ptr(w,live,self.pointer.button(c,OUTPUT,&o,LEFT,false).unwrap())?;
            }
            (2,2)=>assert_eq!(i.coordinator().focus(),Some(window(live,3))),
            _=>unreachable!(),
        }
        Ok(())
    }
    pub(super) fn unmapped(&mut self,i:&mut XdgIngress,live:&Live,object:u32,w:&mut impl Write)->io::Result<()> {
        assert_eq!(live[&object].slot,1);
        let o=origins(i,live);
        ptr(w,live,self.pointer.unmap(live[&object].window))?;
        activate(i,live,&o,B,2);
        let c=i.coordinator();
        key(w,live,self.keyboard.sync(c))?;
        assert!(self.pointer.motion(c,OUTPUT,&o,B).unwrap().is_empty());
        // A no longer owns a mapped surface. Drain its held button without
        // delivering a false release to B; enter B only.
        ptr(w,live,self.pointer.button(c,OUTPUT,&o,LEFT,false).unwrap())
    }
    pub(super) fn retired(&mut self,window:WindowId) {
        self.pointer.retire(window);
        self.keyboard.retire(window);
    }
    pub(super) fn disconnected(&mut self,i:&XdgIngress,live:&Live) {
        for s in live.values() { self.retired(s.window); }
        assert!(self.keyboard.sync(i.coordinator()).is_empty());
        assert!(self.pointer.motion(i.coordinator(),OUTPUT,&[],A).unwrap().is_empty());
    }
}
