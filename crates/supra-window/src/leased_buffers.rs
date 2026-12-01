//! Experimental bounded backing leases for serialized transport ownership.
//!
//! Reuses the stable BufferId/UseId ledger, without importing GPU handles,
//! touching CPU presentation, or emitting protocol events. A consumer can
//! move a lease to a worker but must return it only after its actual access
//! (including device work, if any) has ended. No implicit completion on Drop.
//! The owning transport must validate client liveness and serialize changes.
use crate::{buffers::{BufferId,Buffers,Completion,Destroy,Error as LedgerError,UseId},clients::ClientId};
use std::{collections::BTreeMap,sync::Arc};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub enum Error {
    Ledger(LedgerError),
    BufferCapacity,
    UseCapacity,
    ForeignLease,
}
impl From<LedgerError> for Error {
    fn from(value:LedgerError)->Self { Self::Ledger(value) }
}

/// A unique consumer obligation. No Clone, no public token construction.
/// Returning it to the originating registry is the completion boundary.
/// A dropped lease does not report completion; the registry stays fail-closed
/// and retains its bounded allocation until the backend is torn down safely.
#[must_use = "return the lease after actual consumer completion"]
#[derive(Debug)]
pub struct Lease<T> {
    registry:Arc<()>,
    token:UseId,
    buffer:BufferId,
    backing:Arc<T>,
}
impl<T> Lease<T> {
    pub fn buffer(&self)->BufferId { self.buffer }
    pub fn backing(&self)->&T { &self.backing }
}

/// Shared backing ownership mechanism. The caller's authoritative ledger
/// supplies the stable IDs, validated use token and retirement disposition.
/// No second ledger is needed by an adapter around Coordinator.
pub(crate) struct BackingStore<T> {
    backing:BTreeMap<BufferId,Arc<T>>,
    identity:Arc<()>,
    max_buffers:usize,
    max_uses:usize,
    active_uses:usize,
}
impl<T> BackingStore<T> {
    pub(crate) fn new(max_buffers:usize,max_uses:usize)->Self {
        Self {backing:BTreeMap::new(),identity:Arc::new(()),max_buffers,max_uses,active_uses:0}
    }
    pub(crate) fn retained_buffers(&self)->usize { self.backing.len() }
    pub(crate) fn active_uses(&self)->usize { self.active_uses }
    pub(crate) fn check_capacity(&self)->Result<(),Error> {
        if self.backing.len()>=self.max_buffers { return Err(Error::BufferCapacity); }
        Ok(())
    }
    pub(crate) fn insert(&mut self,id:BufferId,backing:T) {
        assert!(self.backing.insert(id,Arc::new(backing)).is_none());
    }
    // All fallible admission checks precede the logical commit. The adapter
    // retains an exclusive borrow across preparation and token creation.
    pub(crate) fn prepare(&self,id:BufferId)->Result<Arc<T>,Error> {
        if self.active_uses>=self.max_uses { return Err(Error::UseCapacity); }
        Ok(Arc::clone(self.backing.get(&id).ok_or(LedgerError::UnknownBuffer)?))
    }
    pub(crate) fn issue(&mut self,id:BufferId,token:UseId,backing:Arc<T>)->Lease<T> {
        self.active_uses+=1;
        Lease{registry:Arc::clone(&self.identity),token,buffer:id,backing}
    }
    pub(crate) fn token(&self,lease:&Lease<T>)->Result<UseId,Error> {
        if !Arc::ptr_eq(&self.identity,&lease.registry) { return Err(Error::ForeignLease); }
        Ok(lease.token)
    }
    pub(crate) fn finish(&mut self,lease:Lease<T>,disposition:Completion) {
        self.active_uses-=1;
        // Drop consumer ownership before making disposition observable.
        drop(lease);
        if let Completion::Retired{buffer}=disposition {
            self.backing.remove(&buffer).expect("retired backing");
        }
    }
    pub(crate) fn retire(&mut self,disposition:Destroy) {
        if let Destroy::Retired(id)=disposition {
            self.backing.remove(&id).expect("idle backing");
        }
    }
}

/// Standalone ledger adapter, with the same backing ownership implementation
/// as the serialized commit adapter. Transport validates client liveness.
pub struct LeasedBuffers<T> {
    ledger:Buffers,
    store:BackingStore<T>,
}
impl<T> LeasedBuffers<T> {
    pub fn new(max_buffers:usize,max_uses:usize)->Self {
        Self {ledger:Buffers::default(),store:BackingStore::new(max_buffers,max_uses)}
    }
    pub fn retained_buffers(&self)->usize { self.store.retained_buffers() }
    pub fn active_uses(&self)->usize { self.store.active_uses() }
    pub fn register(&mut self,client:ClientId,object:u32,backing:T)->Result<BufferId,Error> {
        self.store.check_capacity()?;
        let id=self.ledger.register(client,object)?;
        self.store.insert(id,backing);
        Ok(id)
    }
    pub fn begin(&mut self,client:ClientId,id:BufferId)->Result<Lease<T>,Error> {
        let backing=self.store.prepare(id)?;
        let token=self.ledger.begin_use_id(client,id)?;
        Ok(self.store.issue(id,token,backing))
    }
    pub fn complete(&mut self,lease:Lease<T>)->Result<Completion,(Error,Lease<T>)> {
        let token=match self.store.token(&lease) {
            Ok(value)=>value,Err(error)=>return Err((error,lease)),
        };
        let disposition=match self.ledger.complete(token) {
            Ok(value)=>value,Err(error)=>return Err((error.into(),lease)),
        };
        self.store.finish(lease,disposition);
        Ok(disposition)
    }
    pub fn destroy(&mut self,client:ClientId,object:u32)->Result<Destroy,Error> {
        let disposition=self.ledger.destroy(client,object)?;
        self.store.retire(disposition);
        Ok(disposition)
    }
    pub fn disconnect(&mut self,client:ClientId)->Result<Vec<Destroy>,Error> {
        let dispositions=self.ledger.disconnect(client)?;
        for &disposition in &dispositions { self.store.retire(disposition); }
        Ok(dispositions)
    }
}
