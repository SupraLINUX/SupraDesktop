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

/// Holds backing even after the protocol object or connection disappears.
/// The ledger is authoritative for use counts and retirement dispositions.
/// Capacity is by number of resources/uses; byte, plane, and device budgets
/// belong to an import adapter, not this module.
pub struct LeasedBuffers<T> {
    ledger:Buffers,
    backing:BTreeMap<BufferId,Arc<T>>,
    identity:Arc<()>,
    max_buffers:usize,
    max_uses:usize,
    active_uses:usize,
}
impl<T> LeasedBuffers<T> {
    pub fn new(max_buffers:usize,max_uses:usize)->Self {
        Self {ledger:Buffers::default(),backing:BTreeMap::new(),identity:Arc::new(()),
              max_buffers,max_uses,active_uses:0}
    }
    pub fn retained_buffers(&self)->usize { self.backing.len() }
    pub fn active_uses(&self)->usize { self.active_uses }

    pub fn register(&mut self,client:ClientId,object:u32,backing:T)->Result<BufferId,Error> {
        if self.backing.len()>=self.max_buffers { return Err(Error::BufferCapacity); }
        let id=self.ledger.register(client,object)?;
        self.backing.insert(id,Arc::new(backing));
        Ok(id)
    }

    /// Stable attachment identity, not a potentially recycled object number.
    /// Call only for an actual committed consumer, not a pending attachment.
    pub fn begin(&mut self,client:ClientId,id:BufferId)->Result<Lease<T>,Error> {
        if self.active_uses>=self.max_uses { return Err(Error::UseCapacity); }
        let backing=self.backing.get(&id).ok_or(LedgerError::UnknownBuffer)?;
        let token=self.ledger.begin_use_id(client,id)?;
        self.active_uses+=1;
        Ok(Lease{registry:Arc::clone(&self.identity),token,buffer:id,backing:Arc::clone(backing)})
    }

    /// Only a completion from this registry can consume a use. On rejection,
    /// the obligation is returned intact, not silently dropped or completed.
    pub fn complete(&mut self,lease:Lease<T>)->Result<Completion,(Error,Lease<T>)> {
        if !Arc::ptr_eq(&self.identity,&lease.registry) {
            return Err((Error::ForeignLease,lease));
        }
        let disposition=match self.ledger.complete(lease.token) {
            Ok(value)=>value,
            Err(error)=>return Err((error.into(),lease)),
        };
        self.active_uses-=1;
        // Drop consumer ownership before publishing a release/retirement
        // disposition to the serialized transport.
        drop(lease);
        if let Completion::Retired{buffer}=disposition {
            self.backing.remove(&buffer).expect("retired backing");
        }
        Ok(disposition)
    }

    fn retire(&mut self,disposition:Destroy) {
        if let Destroy::Retired(id)=disposition {
            self.backing.remove(&id).expect("idle backing");
        }
    }

    pub fn destroy(&mut self,client:ClientId,object:u32)->Result<Destroy,Error> {
        let disposition=self.ledger.destroy(client,object)?;
        self.retire(disposition);
        Ok(disposition)
    }

    pub fn disconnect(&mut self,client:ClientId)->Result<Vec<Destroy>,Error> {
        let dispositions=self.ledger.disconnect(client)?;
        for &disposition in &dispositions { self.retire(disposition); }
        Ok(dispositions)
    }
}
