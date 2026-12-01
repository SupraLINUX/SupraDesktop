use std::{sync::{Arc,atomic::{AtomicUsize,Ordering},mpsc},thread};
use supra_window::{Size,async_commit::{AsyncCoordinator,Error},
    buffers::{Completion,Destroy},leased_buffers::Error as OwnershipError};

const SIZE:Size=Size{width:160,height:96};

#[derive(Debug)]
struct Backing { bytes:Vec<u8>, drops:Arc<AtomicUsize> }
impl Drop for Backing {fn drop(&mut self){self.drops.fetch_add(1,Ordering::SeqCst);}}
fn backing(bytes:&[u8],drops:&Arc<AtomicUsize>)->Backing {Backing{bytes:bytes.to_vec(),drops:Arc::clone(drops)}}

#[test]
fn committed_worker_survives_surface_and_buffer_destruction_without_false_release() {
    let drops=Arc::new(AtomicUsize::new(0));
    let mut c=AsyncCoordinator::new(3,3);
    let client=c.connect().unwrap();
    let a=c.create(client,2).unwrap();
    c.configure(a,1,SIZE).unwrap();c.acknowledge(client,2,1).unwrap();
    let old=c.register_buffer(client,7,backing(b"old",&drops)).unwrap();
    c.attach(client,2,Some(old)).unwrap();c.frame(client,2,101).unwrap();
    let first=c.commit(client,2,Some(SIZE)).unwrap();
    let generation=first.committed.surface.generation;
    let lease=first.lease.unwrap();
    let (go,wait)=mpsc::channel();
    let worker=thread::spawn(move||{wait.recv().unwrap();assert_eq!(lease.backing().bytes,b"old");lease});
    // Callback does not imply release or completion of another consumer.
    assert_eq!(c.frame_ready(a,generation,true).unwrap(),vec![101]);
    assert_eq!(c.active_uses(),1);
    assert_eq!(c.destroy_buffer(client,7).unwrap(),Destroy::Deferred(old));
    assert!(c.destroy(client,2).unwrap().is_empty());
    let b=c.create(client,2).unwrap();
    assert_ne!(a,b);
    let new=c.register_buffer(client,7,backing(b"new",&drops)).unwrap();
    assert_ne!(old,new);
    c.configure(b,2,SIZE).unwrap();c.acknowledge(client,2,2).unwrap();
    c.attach(client,2,Some(new)).unwrap();
    c.frame(client,2,102).unwrap();
    let current=c.commit(client,2,Some(SIZE)).unwrap();
    assert_eq!(c.complete(current.lease.unwrap()).unwrap(),Completion::Release{client,object:7,buffer:new});
    assert_eq!(drops.load(Ordering::SeqCst),0);
    go.send(()).unwrap();
    assert_eq!(c.complete(worker.join().unwrap()).unwrap(),Completion::Retired{buffer:old});
    assert_eq!(drops.load(Ordering::SeqCst),1);
    assert!(c.frame_ready(a,generation,true).is_err());
    assert_eq!(c.frame_ready(b,current.committed.surface.generation,true).unwrap(),vec![102]);
    assert_eq!(c.disconnect(client).unwrap().buffers,vec![Destroy::Retired(new)]);
    assert_eq!(drops.load(Ordering::SeqCst),2);
}

#[test]
fn capacity_rejection_preserves_pending_attachment_and_callback_until_retry() {
    let mut c=AsyncCoordinator::new(2,1);
    let client=c.connect().unwrap();
    let a=c.create(client,2).unwrap();
    let b=c.create(client,3).unwrap();
    c.configure(a,1,SIZE).unwrap();c.acknowledge(client,2,1).unwrap();
    c.configure(b,2,SIZE).unwrap();c.acknowledge(client,3,2).unwrap();
    let x=c.register_buffer(client,7,1u8).unwrap();
    let y=c.register_buffer(client,8,2u8).unwrap();
    c.attach(client,2,Some(x)).unwrap();
    let first=c.commit(client,2,Some(SIZE)).unwrap().lease.unwrap();
    c.attach(client,3,Some(y)).unwrap();c.frame(client,3,201).unwrap();
    assert!(matches!(c.commit(client,3,Some(SIZE)),Err(Error::Ownership(OwnershipError::UseCapacity))));
    assert_eq!(c.coordinator().surface(b).unwrap().generation(),0);
    assert!(!c.coordinator().window(b).unwrap().mapped());
    assert_eq!(c.complete(first).unwrap(),Completion::Release{client,object:7,buffer:x});
    let second=c.commit(client,3,Some(SIZE)).unwrap();
    assert_eq!(second.committed.surface.frame_requests,vec![201]);
    let lease=second.lease.unwrap();
    assert_eq!(*lease.backing(),2);
    let gone=c.disconnect(client).unwrap();
    assert_eq!(gone.committed_callbacks,vec![201]);
    assert_eq!(gone.buffers,vec![Destroy::Retired(x),Destroy::Deferred(y)]);
    assert_eq!(c.complete(lease).unwrap(),Completion::Retired{buffer:y});
    assert_eq!((c.active_uses(),c.retained_buffers()),(0,0));
}

#[test]
fn invalid_commit_does_not_allocate_use_and_foreign_completion_returns_lease() {
    let mut a=AsyncCoordinator::new(1,1);
    let mut b=AsyncCoordinator::new(1,1);
    let ca=a.connect().unwrap();let cb=b.connect().unwrap();
    let wa=a.create(ca,2).unwrap();
    let ba=a.register_buffer(ca,7,5u8).unwrap();
    let bb=b.register_buffer(cb,7,9u8).unwrap();
    assert_eq!(ba,bb); // numeric identity alone cannot validate provenance
    a.attach(ca,2,Some(ba)).unwrap();
    assert!(a.commit(ca,2,Some(SIZE)).is_err());
    assert_eq!(a.active_uses(),0);
    a.configure(wa,1,SIZE).unwrap();a.acknowledge(ca,2,1).unwrap();
    let lease=a.commit(ca,2,Some(SIZE)).unwrap().lease.unwrap();
    let (err,lease)=b.complete(lease).unwrap_err();
    assert_eq!(err,Error::Ownership(OwnershipError::ForeignLease));
    assert_eq!(*lease.backing(),5);
    assert_eq!(b.active_uses(),0);
    assert_eq!(a.complete(lease).unwrap(),Completion::Release{client:ca,object:7,buffer:ba});
    assert_eq!(b.destroy_buffer(cb,7).unwrap(),Destroy::Retired(bb));
}
