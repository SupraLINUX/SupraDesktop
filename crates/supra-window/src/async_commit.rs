//! Experimental asynchronous import-consumer boundary for logical commits.
//! One lease per committed attachment. The consumer must finish all accesses
//! before returning it; any retained scene content must then be independent
//! of client storage. This is not a zero-copy persistent scanout contract,
//! GPU fence implementation, or a Wayland transport.
use crate::{Configure,Size,WindowId,buffers::{BufferId,Completion,Destroy},
    clients::ClientId,commit::{Committed,Coordinator,Disconnected},
    leased_buffers::{BackingStore,Lease},surface::{Attachment,Transform}};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Error {
    Logical(crate::commit::Error),
    Ownership(crate::leased_buffers::Error),
}
impl From<crate::commit::Error> for Error {
    fn from(value:crate::commit::Error)->Self {Self::Logical(value)}
}
impl From<crate::leased_buffers::Error> for Error {
    fn from(value:crate::leased_buffers::Error)->Self {Self::Ownership(value)}
}

#[must_use]
pub struct Submission<T> {
    pub committed:Committed,
    pub lease:Option<Lease<T>>,
}

pub struct AsyncCoordinator<T> {
    logical:Coordinator,
    store:BackingStore<T>,
}
impl<T> AsyncCoordinator<T> {
    pub fn new(max_buffers:usize,max_uses:usize)->Self {
        Self {logical:Coordinator::default(),store:BackingStore::new(max_buffers,max_uses)}
    }
    pub fn coordinator(&self)->&Coordinator {&self.logical}
    /// Trusted compositor policy; never a client authorization.
    pub fn activate_at(&mut self,output:Size,origins:&[crate::input::Origin],point:crate::input::Point)
        ->Result<Option<crate::input::Hit>,crate::input::Error> {
        let hit=crate::input::hit_test(&self.logical,output,origins,point)?;
        if let Some(target)=hit {
            self.logical.activate(target.window).map_err(|e|crate::input::Error::Core(e.into()))?;
        }
        Ok(hit)
    }
    pub fn retained_buffers(&self)->usize {self.store.retained_buffers()}
    pub fn active_uses(&self)->usize {self.store.active_uses()}
    pub fn connect(&mut self)->Result<ClientId,Error> {Ok(self.logical.connect()?)}
    pub fn create(&mut self,c:ClientId,object:u32)->Result<WindowId,Error> {Ok(self.logical.create(c,object)?)}
    pub fn register_buffer(&mut self,c:ClientId,object:u32,backing:T)->Result<BufferId,Error> {
        self.store.check_capacity()?;
        let id=self.logical.register_buffer(c,object)?;
        self.store.insert(id,backing);
        Ok(id)
    }
    pub fn destroy_buffer(&mut self,c:ClientId,object:u32)->Result<Destroy,Error> {
        let result=self.logical.destroy_buffer(c,object)?;
        self.store.retire(result);
        Ok(result)
    }
    pub fn configure(&mut self,id:WindowId,serial:u32,size:Size)->Result<Configure,Error> {
        Ok(self.logical.configure(id,serial,size)?)
    }
    pub fn acknowledge(&mut self,c:ClientId,object:u32,serial:u32)->Result<(),Error> {
        Ok(self.logical.acknowledge(c,object,serial)?)
    }
    pub fn attach(&mut self,c:ClientId,object:u32,buffer:Option<BufferId>)->Result<(),Error> {
        Ok(self.logical.attach(c,object,buffer)?)
    }
    pub fn set_scale(&mut self,c:ClientId,object:u32,scale:i32)->Result<(),Error> {
        Ok(self.logical.set_scale(c,object,scale)?)
    }
    pub fn set_transform(&mut self,c:ClientId,object:u32,transform:Transform)->Result<(),Error> {
        Ok(self.logical.set_transform(c,object,transform)?)
    }
    pub fn frame(&mut self,c:ClientId,object:u32,callback:u64)->Result<(),Error> {
        Ok(self.logical.frame(c,object,callback)?)
    }
    /// Trusted adapter has validated actual imported geometry before calling.
    /// Rejected admission does not advance generation, map, or consume callbacks.
    pub fn commit(&mut self,c:ClientId,object:u32,actual:Option<Size>)->Result<Submission<T>,Error> {
        let window=self.logical.resolve(c,object)?;
        let surface=self.logical.surface(window).ok_or(crate::commit::Error::InconsistentContent)?;
        let prepared=match surface.pending_attachment() {
            Attachment::Attached(id)=>Some((id,self.store.prepare(id)?)),
            _=>None,
        };
        let committed=self.logical.commit(c,object,actual)?;
        let lease=match (prepared,committed.new_use) {
            (Some((id,backing)),Some(token))=>Some(self.store.issue(id,token,backing)),
            (None,None)=>None,
            _=>unreachable!("logical attachment/use mismatch"),
        };
        Ok(Submission{committed,lease})
    }
    pub fn complete(&mut self,lease:Lease<T>)->Result<Completion,(Error,Lease<T>)> {
        let token=match self.store.token(&lease) {
            Ok(value)=>value,Err(error)=>return Err((error.into(),lease)),
        };
        let disposition=match self.logical.complete(token) {
            Ok(value)=>value,Err(error)=>return Err((error.into(),lease)),
        };
        self.store.finish(lease,disposition);
        Ok(disposition)
    }
    pub fn frame_ready(&mut self,id:WindowId,generation:u64,visible:bool)->Result<Vec<u64>,Error> {
        Ok(self.logical.frame_ready(id,generation,visible)?)
    }
    pub fn destroy(&mut self,c:ClientId,object:u32)->Result<Vec<u64>,Error> {
        Ok(self.logical.destroy(c,object)?)
    }
    pub fn disconnect(&mut self,c:ClientId)->Result<Disconnected,Error> {
        let result=self.logical.disconnect(c)?;
        for &disposition in &result.buffers { self.store.retire(disposition); }
        Ok(result)
    }
}
