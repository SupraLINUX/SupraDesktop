//! Backend-independent resize geometry and one-shot press authorization.
//! Trusted transport records the serial it actually delivered; it must
//! independently validate the requesting seat and wire resource ownership.
//! Only suggestions are returned: no window geometry, focus, or buffer
//! state is changed until the existing configure/ack/commit path acts.
use super::{Point,SceneView,pointer::{GrabPress,Pointer}};
use crate::{Size,WindowId};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Edge { Top,Bottom,Left,Right,TopLeft,TopRight,BottomLeft,BottomRight }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Geometry { pub origin:Point, pub size:Size }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Limits { pub min:Size,pub max:Size }
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Request {
    pub window:WindowId,
    pub serial:u32,
    pub origin:Point,
    pub edge:Edge,
    pub limits:Limits,
}
#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Error { InvalidPress, Unauthorized, Busy, InvalidGeometry, Overflow }

#[derive(Clone,Copy)]
struct Session { press:GrabPress, initial:Geometry, edge:Edge, limits:Limits }
#[derive(Default)]
pub struct Resize {
    grant:Option<(GrabPress,u32)>,
    last_epoch:u64,
    active:Option<Session>,
}
impl Resize {
    /// Record once, at delivery of the actual initiating button press.
    /// Re-recording the same physical press cannot replenish a consumed grant.
    pub fn record_press(&mut self,pointer:&Pointer,window:WindowId,code:u32,serial:u32)->Result<(),Error>{
        let press=pointer.grab_press().ok_or(Error::InvalidPress)?;
        if press.window!=window||press.code!=code||press.epoch<=self.last_epoch||serial==0 {
            return Err(Error::InvalidPress);
        }
        self.last_epoch=press.epoch;
        self.grant=Some((press,serial));
        Ok(())
    }
    pub fn begin(&mut self,pointer:&Pointer,core:&impl SceneView,request:Request)->Result<(),Error>{
        let Request{window,serial,origin,edge,limits}=request;
        if self.active.is_some(){return Err(Error::Busy);}
        let (press,delivered)=self.grant.ok_or(Error::Unauthorized)?;
        if press.window!=window||delivered!=serial||pointer.grab_press()!=Some(press){
            return Err(Error::Unauthorized);
        }
        let size=core.mapped_size(window).ok_or(Error::InvalidGeometry)?;
        if !limits.min.valid()||!limits.max.valid()||limits.min.width>size.width||
            limits.min.height>size.height||limits.max.width<size.width||limits.max.height<size.height {
            return Err(Error::InvalidGeometry);
        }
        self.active=Some(Session{press,initial:Geometry{origin,size},edge,limits});
        self.grant=None;
        Ok(())
    }
    pub fn active_window(&self)->Option<WindowId>{self.active.map(|s|s.press.window)}
    /// Call after input/retirement transitions. A released initiating
    /// button ends the resize even if another physical button stays held.
    pub fn sync(&mut self,pointer:&Pointer,core:&impl SceneView)->Option<WindowId>{
        let live=|press:GrabPress|pointer.grab_press()==Some(press)&&core.mapped_size(press.window).is_some();
        if self.grant.is_some_and(|(p,_)|!live(p)){self.grant=None;}
        if self.active.is_some_and(|s|!live(s.press)){
            return self.active.take().map(|s|s.press.window);
        }
        None
    }
    pub fn retire(&mut self,window:WindowId){
        if self.grant.is_some_and(|(p,_)|p.window==window){self.grant=None;}
        if self.active_window()==Some(window){self.active=None;}
    }
    pub fn suggestion(&self,pointer:&Pointer,core:&impl SceneView)->Result<Option<Geometry>,Error>{
        let Some(s)=self.active else{return Ok(None)};
        if pointer.grab_press()!=Some(s.press)||core.mapped_size(s.press.window).is_none(){return Ok(None);}
        let pos=pointer.position().ok_or(Error::InvalidPress)?;
        // i128 makes differences at opposing i64 extremes safe. Clamping
        // the size before calculating the anchored origin prevents drift.
        let dx=i128::from(pos.x)-i128::from(s.press.position.x);
        let dy=i128::from(pos.y)-i128::from(s.press.position.y);
        let left=matches!(s.edge,Edge::Left|Edge::TopLeft|Edge::BottomLeft);
        let right=matches!(s.edge,Edge::Right|Edge::TopRight|Edge::BottomRight);
        let top=matches!(s.edge,Edge::Top|Edge::TopLeft|Edge::TopRight);
        let bottom=matches!(s.edge,Edge::Bottom|Edge::BottomLeft|Edge::BottomRight);
        let axis=|old:u32,min:u32,max:u32,delta:i128,negative:bool,positive:bool|{
            (i128::from(old)+if negative{-delta}else if positive{delta}else{0})
                .clamp(i128::from(min),i128::from(max)) as u32
        };
        let size=Size{
            width:axis(s.initial.size.width,s.limits.min.width,s.limits.max.width,dx,left,right),
            height:axis(s.initial.size.height,s.limits.min.height,s.limits.max.height,dy,top,bottom),
        };
        let anchored=|old:i64,before:u32,after:u32,negative:bool|{
            i64::try_from(i128::from(old)+if negative{i128::from(before)-i128::from(after)}else{0})
                .map_err(|_|Error::Overflow)
        };
        Ok(Some(Geometry{origin:Point{
            x:anchored(s.initial.origin.x,s.initial.size.width,size.width,left)?,
            y:anchored(s.initial.origin.y,s.initial.size.height,size.height,top)?,
        },size}))
    }
}
