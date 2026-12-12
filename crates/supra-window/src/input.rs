//! Trusted compositor rectangular input policy. The canonical window model
//! owns stacking/focus and mapped size; the layout caller supplies positions
//! in logical output coordinates. No wire authorization or input regions.
pub mod pointer;
pub mod keyboard;
pub mod resize;
use crate::{Size,WindowId,cpu_content::{CpuCoordinator,Error as CoreError}};
use std::collections::BTreeMap;

const MAX_ORIGINS:usize=256;

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Point { pub x:i64,pub y:i64 }

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Origin { pub window:WindowId,pub position:Point }

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub struct Hit { pub window:WindowId,pub local:Point }

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Error { InvalidOutput,InvalidLayout,Core(CoreError) }

/// Frontmost mapped rectangle, half-open bounds, no overflow at signed
/// extremes. Reject stale, missing or duplicate layout entries even on miss.
/// A click on empty output leaves existing keyboard focus unchanged.
pub fn hit_test(core:&impl SceneView,output:Size,origins:&[Origin],point:Point)->Result<Option<Hit>,Error> {
    if !output.valid() { return Err(Error::InvalidOutput); }
    let stacking=core.stacking();
    if origins.len()>MAX_ORIGINS||origins.len()!=stacking.len() { return Err(Error::InvalidLayout); }
    let mut layout=BTreeMap::new();
    for origin in origins {
        let size=core.mapped_size(origin.window).ok_or(Error::InvalidLayout)?;
        if layout.insert(origin.window,(origin.position,size)).is_some() { return Err(Error::InvalidLayout); }
    }
    if stacking.iter().any(|id|!layout.contains_key(id)) { return Err(Error::InvalidLayout); }
    if point.x<0||point.y<0||point.x>=i64::from(output.width)||point.y>=i64::from(output.height) {
        return Ok(None);
    }
    for &window in stacking.iter().rev() {
        let (origin,size)=layout[&window];
        let Some(x)=point.x.checked_sub(origin.x) else { continue; };
        let Some(y)=point.y.checked_sub(origin.y) else { continue; };
        if (0..i64::from(size.width)).contains(&x)&&(0..i64::from(size.height)).contains(&y) {
            return Ok(Some(Hit{window,local:Point{x,y}}));
        }
    }
    Ok(None)
}

/// No second focus owner. Destroy/unmap/disconnect clears canonical focus.
pub fn keyboard_target(core:&impl FocusView)->Option<WindowId> { core.focused_window() }

/// Read-only canonical keyboard focus shared across import paths.
/// The seat does not own or mutate this focus.
pub trait FocusView {
    fn focused_window(&self)->Option<WindowId>;
}
impl FocusView for CpuCoordinator {
    fn focused_window(&self)->Option<WindowId> { self.focus() }
}
impl FocusView for crate::commit::Coordinator {
    fn focused_window(&self)->Option<WindowId> { self.focus() }
}

/// Read-only canonical geometry shared by synchronous and leased import paths.
pub trait SceneView {
    fn stacking(&self)->&[WindowId];
    fn mapped_size(&self,id:WindowId)->Option<Size>;
}
impl SceneView for CpuCoordinator {
    fn stacking(&self)->&[WindowId] { self.stacking() }
    fn mapped_size(&self,id:WindowId)->Option<Size> { self.mapped_size(id) }
}
impl SceneView for crate::commit::Coordinator {
    fn stacking(&self)->&[WindowId] { self.stacking() }
    fn mapped_size(&self,id:WindowId)->Option<Size> { self.window(id)?.committed() }
}
