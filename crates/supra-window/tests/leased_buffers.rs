use std::{sync::{Arc,atomic::{AtomicUsize,Ordering},mpsc},thread};
use supra_window::{clients::Connections,buffers::{Completion,Destroy,Error as LedgerError},leased_buffers::{LeasedBuffers,Error}};

#[derive(Debug)]
struct Backing { bytes:Vec<u8>, drops:Arc<AtomicUsize> }
impl Drop for Backing {
    fn drop(&mut self) { self.drops.fetch_add(1,Ordering::SeqCst); }
}
fn backing(bytes:&[u8],drops:&Arc<AtomicUsize>)->Backing {
    Backing{bytes:bytes.to_vec(),drops:Arc::clone(drops)}
}
fn count(drops:&Arc<AtomicUsize>)->usize { drops.load(Ordering::SeqCst) }

#[test]
fn workers_finish_out_of_order_after_resource_destruction_and_id_reuse() {
    let mut connections=Connections::default();
    let c=connections.connect().unwrap();
    let drops=Arc::new(AtomicUsize::new(0));
    let mut registry=LeasedBuffers::new(3,4);
    let old=registry.register(c,7,backing(b"old",&drops)).unwrap();
    let first=registry.begin(c,old).unwrap();
    let second=registry.begin(c,old).unwrap();
    let (start1,wait1)=mpsc::channel();
    let (start2,wait2)=mpsc::channel();
    let (done,recv)=mpsc::channel();
    let done1=done.clone();
    let a=thread::spawn(move||{
        wait1.recv().unwrap();
        assert_eq!(first.backing().bytes,b"old");
        done1.send(first).unwrap();
    });
    let b=thread::spawn(move||{
        wait2.recv().unwrap();
        assert_eq!(second.backing().bytes,b"old");
        done.send(second).unwrap();
    });
    assert_eq!(registry.destroy(c,7),Ok(Destroy::Deferred(old)));
    let new=registry.register(c,7,backing(b"new",&drops)).unwrap();
    assert_ne!(old,new);
    let current=registry.begin(c,new).unwrap();
    assert_eq!(count(&drops),0);
    assert_eq!(registry.retained_buffers(),2);
    assert_eq!(registry.active_uses(),3);
    start2.send(()).unwrap();
    assert_eq!(registry.complete(recv.recv().unwrap()).unwrap(),Completion::StillInUse);
    assert_eq!(count(&drops),0);
    assert_eq!(registry.complete(current).unwrap(),Completion::Release{client:c,object:7,buffer:new});
    assert_eq!(count(&drops),0);
    start1.send(()).unwrap();
    assert_eq!(registry.complete(recv.recv().unwrap()).unwrap(),Completion::Retired{buffer:old});
    a.join().unwrap();b.join().unwrap();
    assert_eq!(count(&drops),1);
    assert_eq!(registry.retained_buffers(),1);
    assert_eq!(registry.active_uses(),0);
    assert_eq!(registry.destroy(c,7),Ok(Destroy::Retired(new)));
    assert_eq!(count(&drops),2);
}

#[test]
fn foreign_registry_completion_returns_obligation_without_mutating_either() {
    let mut connections=Connections::default();
    let c=connections.connect().unwrap();
    let mut a=LeasedBuffers::new(1,1);
    let mut b=LeasedBuffers::new(1,1);
    let aa=a.register(c,7,1u8).unwrap();
    let bb=b.register(c,7,2u8).unwrap();
    let old=a.begin(c,aa).unwrap();
    let new=b.begin(c,bb).unwrap();
    let (error,returned)=b.complete(old).unwrap_err();
    assert_eq!(error,Error::ForeignLease);
    assert_eq!(*returned.backing(),1);
    assert_eq!((a.active_uses(),b.active_uses()),(1,1));
    assert_eq!(a.complete(returned).unwrap(),Completion::Release{client:c,object:7,buffer:aa});
    assert_eq!(b.complete(new).unwrap(),Completion::Release{client:c,object:7,buffer:bb});
}

#[test]
fn disconnect_preserves_other_owner_and_bounded_retired_backing() {
    let mut connections=Connections::default();
    let a=connections.connect().unwrap();
    let b=connections.connect().unwrap();
    let drops=Arc::new(AtomicUsize::new(0));
    let mut registry=LeasedBuffers::new(3,2);
    let old=registry.register(a,7,backing(b"old",&drops)).unwrap();
    let idle=registry.register(a,8,backing(b"idle",&drops)).unwrap();
    let other=registry.register(b,7,backing(b"peer",&drops)).unwrap();
    assert!(matches!(registry.begin(b,old),Err(Error::Ledger(LedgerError::UnknownBuffer))));
    let first=registry.begin(a,old).unwrap();
    let peer=registry.begin(b,other).unwrap();
    assert!(matches!(registry.begin(a,idle),Err(Error::UseCapacity)));
    assert_eq!(registry.disconnect(a).unwrap(),vec![Destroy::Deferred(old),Destroy::Retired(idle)]);
    assert_eq!(count(&drops),1);
    assert_eq!(registry.retained_buffers(),2);
    assert_eq!(registry.complete(peer).unwrap(),Completion::Release{client:b,object:7,buffer:other});
    assert!(matches!(registry.begin(a,old),Err(Error::Ledger(LedgerError::UnknownBuffer))));
    assert_eq!(registry.complete(first).unwrap(),Completion::Retired{buffer:old});
    assert_eq!(count(&drops),2);
    assert_eq!(registry.disconnect(b).unwrap(),vec![Destroy::Retired(other)]);
    assert_eq!(count(&drops),3);
}

#[test]
fn lost_completion_is_fail_closed_and_capacity_does_not_recycle_live_backing() {
    let mut connections=Connections::default();
    let a=connections.connect().unwrap();
    let drops=Arc::new(AtomicUsize::new(0));
    let mut registry=LeasedBuffers::new(1,1);
    let id=registry.register(a,7,backing(b"held",&drops)).unwrap();
    let lease=registry.begin(a,id).unwrap();
    drop(lease);
    assert_eq!(registry.destroy(a,7),Ok(Destroy::Deferred(id)));
    assert_eq!(count(&drops),0);
    assert_eq!(registry.active_uses(),1);
    assert_eq!(registry.register(a,7,backing(b"rejected",&drops)),Err(Error::BufferCapacity));
    assert_eq!(count(&drops),1); // rejected import was not retained
    assert_eq!(registry.retained_buffers(),1);
    // Fixture has no active worker or GPU work. Safe teardown is the caller's
    // responsibility; it is not equivalent to a release or device fence.
    drop(registry);
    assert_eq!(count(&drops),2);
}
