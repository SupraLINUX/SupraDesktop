use supra_window::{Size,WindowId,clients::ClientId,cpu_content::{Format,Layout,View,ingress::XdgIngress},
    input::{self,Origin,Point,Hit,Error},surface::Transform};

const OUTPUT:Size=Size{width:20,height:20};
fn point(x:i64,y:i64)->Point { Point{x,y} }
fn origin(window:WindowId,x:i64,y:i64)->Origin { Origin{window,position:point(x,y)} }

fn mapped(ingress:&mut XdgIngress,serial:u32,rotated:bool)->(ClientId,WindowId) {
    let client=ingress.connect().unwrap();
    let window=ingress.create_toplevel(client,1).unwrap();
    ingress.commit(client,1,None).unwrap();
    let size=if rotated { Size{width:3,height:4} } else { Size{width:8,height:6} };
    ingress.configure(window,serial,size).unwrap();
    ingress.acknowledge(client,1,serial).unwrap();
    if rotated {
        ingress.set_scale(client,1,2).unwrap();
        ingress.set_transform(client,1,Transform::Rotate90).unwrap();
    }
    let buffer=ingress.register_buffer(client,2).unwrap();
    ingress.attach(client,1,Some(buffer)).unwrap();
    ingress.commit(client,1,Some(View{buffer,layout:Layout{width:8,height:6,stride:32,offset:0,format:Format::Xrgb8888},bytes:&[0;192]})).unwrap();
    (client,window)
}

#[test]
fn hit_stack_focus_and_retire() {
    let mut i=XdgIngress::new(2048);
    let (ca,a)=mapped(&mut i,1,false);
    let (cb,b)=mapped(&mut i,2,false);
    let origins=[origin(a,-2,0),origin(b,3,2)];
    assert_eq!(input::hit_test(i.coordinator(),OUTPUT,&origins,point(4,3)).unwrap(),Some(Hit{window:b,local:point(1,1)}));
    assert_eq!(input::keyboard_target(i.coordinator()),None);
    assert_eq!(i.activate_at(OUTPUT,&origins,point(0,0)).unwrap(),Some(Hit{window:a,local:point(2,0)}));
    assert_eq!(i.coordinator().stacking(),&[b,a]);
    assert_eq!(input::hit_test(i.coordinator(),OUTPUT,&origins,point(4,3)).unwrap().unwrap().window,a);
    assert_eq!(i.activate_at(OUTPUT,&origins,point(19,19)).unwrap(),None);
    assert_eq!(input::keyboard_target(i.coordinator()),Some(a));
    i.disconnect(ca).unwrap();
    assert_eq!(input::keyboard_target(i.coordinator()),None);
    assert_eq!(input::hit_test(i.coordinator(),OUTPUT,&origins,point(4,3)),Err(Error::InvalidLayout));
    let remaining=[origin(b,3,2)];
    assert_eq!(i.activate_at(OUTPUT,&remaining,point(4,3)).unwrap().unwrap().window,b);
    i.attach(cb,1,None).unwrap();
    i.commit(cb,1,None).unwrap();
    assert_eq!(input::keyboard_target(i.coordinator()),None);
    assert_eq!(input::hit_test(i.coordinator(),OUTPUT,&[],point(4,3)).unwrap(),None);
}
#[test]
fn transformed_size_half_open_and_extreme_positions() {
    let mut i=XdgIngress::new(2048);
    let (_,a)=mapped(&mut i,1,true);
    let origins=[origin(a,4,5)];
    let hit=|p|input::hit_test(i.coordinator(),OUTPUT,&origins,p).unwrap();
    assert_eq!(hit(point(6,8)),Some(Hit{window:a,local:point(2,3)}));
    for p in [point(7,8),point(6,9),point(3,5),point(-1,5),point(20,5)] { assert_eq!(hit(p),None); }
    for x in [i64::MIN,i64::MAX] {
        assert_eq!(input::hit_test(i.coordinator(),OUTPUT,&[origin(a,x,0)],point(0,0)).unwrap(),None);
    }
    assert_eq!(input::hit_test(i.coordinator(),OUTPUT,&[],point(-1,0)),Err(Error::InvalidLayout));
    assert_eq!(input::hit_test(i.coordinator(),Size{width:0,height:1},&origins,point(0,0)),Err(Error::InvalidOutput));
    assert_eq!(input::hit_test(i.coordinator(),OUTPUT,&[origin(a,0,0),origin(a,1,1)],point(0,0)),Err(Error::InvalidLayout));
}

#[test]
fn pointer_grab_multiple_buttons_and_retirement() {
    use input::pointer::{Event,Pointer};
    let mut i=XdgIngress::new(2048);
    let (ca,a)=mapped(&mut i,1,false);
    let (_,b)=mapped(&mut i,2,false);
    let origins=[origin(a,0,0),origin(b,10,0)];
    let mut pointer=Pointer::default();
    let hit=|window,x,y|Hit{window,local:point(x,y)};
    let button=|window,code,pressed|Event::Button{window,code,pressed};
    let c=i.coordinator();
    assert!(pointer.button(c,OUTPUT,&origins,272,true).is_err());
    assert_eq!(pointer.motion(c,OUTPUT,&origins,point(1,2)).unwrap(),vec![Event::Enter(hit(a,1,2))]);
    assert_eq!(pointer.button(c,OUTPUT,&origins,272,true).unwrap(),vec![button(a,272,true)]);
    assert!(pointer.button(c,OUTPUT,&origins,272,true).is_err());
    assert_eq!(pointer.button(c,OUTPUT,&origins,273,true).unwrap(),vec![button(a,273,true)]);
    assert_eq!(pointer.motion(c,OUTPUT,&origins,point(11,3)).unwrap(),vec![Event::Motion(hit(a,11,3))]);
    assert_eq!(pointer.button(c,OUTPUT,&origins,272,false).unwrap(),vec![button(a,272,false)]);
    assert_eq!(pointer.button(c,OUTPUT,&origins,273,false).unwrap(),vec![
        button(a,273,false),Event::Leave(a),Event::Enter(hit(b,1,3))]);
    assert!(pointer.button(c,OUTPUT,&origins,273,false).is_err());
    assert_eq!(pointer.motion(c,OUTPUT,&origins,point(2,2)).unwrap(),vec![Event::Leave(b),Event::Enter(hit(a,2,2))]);
    assert_eq!(pointer.button(c,OUTPUT,&origins,272,true).unwrap(),vec![button(a,272,true)]);
    i.disconnect(ca).unwrap();
    pointer.retire(a);
    let remaining=[origin(b,10,0)];
    let c=i.coordinator();
    assert!(pointer.motion(c,OUTPUT,&remaining,point(11,3)).unwrap().is_empty());
    assert_eq!(pointer.button(c,OUTPUT,&remaining,272,false).unwrap(),vec![Event::Enter(hit(b,1,3))]);
    assert_eq!(pointer.unmap(b),vec![Event::Leave(b)]);
    assert!(pointer.unmap(b).is_empty());
}

#[test]
fn keyboard_held_focus_transfer_and_live_unmap() {
    use input::keyboard::{Event,Keyboard,Modifiers,Error as KeyError};
    let mut i=XdgIngress::new(2048);
    let (_,a)=mapped(&mut i,1,false);
    let (cb,b)=mapped(&mut i,2,false);
    let origins=[origin(a,0,0),origin(b,10,0)];
    let mut k=Keyboard::default();
    let normal=Modifiers::default();
    let shift=Modifiers{depressed:1,..normal};
    let enter=|window,keys|Event::Enter{window,keys};
    let mods=|window,state|Event::Modifiers{window,state};
    let key=|window,code,pressed|Event::Key{window,code,pressed};
    // No focus: track held keys, do not emit a client key event.
    assert!(k.key(i.coordinator(),42,true,shift).unwrap().is_empty());
    assert_eq!(k.key(i.coordinator(),42,true,normal),Err(KeyError::UnbalancedKey));
    i.activate_at(OUTPUT,&origins,point(1,1)).unwrap();
    assert_eq!(k.sync(i.coordinator()),vec![enter(a,vec![42]),mods(a,shift)]);
    assert!(k.sync(i.coordinator()).is_empty());
    assert_eq!(k.key(i.coordinator(),30,true,shift).unwrap(),vec![key(a,30,true)]);
    i.activate_at(OUTPUT,&origins,point(11,1)).unwrap();
    assert_eq!(k.sync(i.coordinator()),vec![Event::Leave(a),enter(b,vec![30,42]),mods(b,shift)]);
    assert_eq!(k.key(i.coordinator(),30,false,shift).unwrap(),vec![key(b,30,false)]);
    assert_eq!(k.key(i.coordinator(),42,false,normal).unwrap(),vec![key(b,42,false),mods(b,normal)]);
    i.attach(cb,1,None).unwrap();
    i.commit(cb,1,None).unwrap();
    assert_eq!(k.sync(i.coordinator()),vec![Event::Leave(b)]);
    assert!(k.sync(i.coordinator()).is_empty());
}

#[test]
fn keyboard_destroy_and_unsynchronised_focus_are_distinct_from_pointer_grab() {
    use input::keyboard::{Event,Keyboard,Modifiers,Error as KeyError};
    let mut i=XdgIngress::new(2048);
    let (ca,a)=mapped(&mut i,1,false);
    let (_,b)=mapped(&mut i,2,false);
    let origins=[origin(a,0,0),origin(b,10,0)];
    let mut k=Keyboard::default();
    let normal=Modifiers::default();
    let locked=Modifiers{locked:2,..normal};
    i.activate_at(OUTPUT,&origins,point(1,1)).unwrap();
    assert_eq!(k.key(i.coordinator(),30,true,normal).unwrap(),vec![
        Event::Enter{window:a,keys:vec![]},Event::Modifiers{window:a,state:normal},
        Event::Key{window:a,code:30,pressed:true}]);
    i.disconnect(ca).unwrap();
    k.retire(a);
    assert!(k.sync(i.coordinator()).is_empty());
    assert!(k.modifiers(i.coordinator(),locked).is_empty());
    i.activate_at(OUTPUT,&[origin(b,10,0)],point(11,1)).unwrap();
    // Invalid input must not even consume the pending focus transition.
    assert_eq!(k.key(i.coordinator(),0,true,normal),Err(KeyError::InvalidCode));
    assert_eq!(k.key(i.coordinator(),31,false,normal),Err(KeyError::UnbalancedKey));
    assert_eq!(k.key(i.coordinator(),30,false,locked).unwrap(),vec![
        Event::Enter{window:b,keys:vec![30]},Event::Modifiers{window:b,state:locked},
        Event::Key{window:b,code:30,pressed:false}]);
    assert_eq!(k.modifiers(i.coordinator(),normal),vec![Event::Modifiers{window:b,state:normal}]);
    assert!(k.modifiers(i.coordinator(),normal).is_empty());
}

#[test]
fn keyboard_bounds_and_modifier_state_survive_rejected_input() {
    use input::keyboard::{Event,Keyboard,Modifiers,Error as KeyError};
    let mut i=XdgIngress::new(2048);
    let (_,a)=mapped(&mut i,1,false);
    let mut k=Keyboard::default();
    let normal=Modifiers::default();
    for code in 1..=256 {
        assert!(k.key(i.coordinator(),code,true,normal).unwrap().is_empty());
    }
    let wrong=Modifiers{group:1,..normal};
    assert_eq!(k.key(i.coordinator(),257,true,wrong),Err(KeyError::TooManyKeys));
    assert_eq!(k.key(i.coordinator(),768,true,wrong),Err(KeyError::InvalidCode));
    i.activate_at(OUTPUT,&[origin(a,0,0)],point(1,1)).unwrap();
    assert_eq!(k.sync(i.coordinator()),vec![
        Event::Enter{window:a,keys:(1..=256).collect()},
        Event::Modifiers{window:a,state:normal}]);
    assert_eq!(k.key(i.coordinator(),256,false,normal).unwrap(),vec![
        Event::Key{window:a,code:256,pressed:false}]);
    assert_eq!(k.key(i.coordinator(),257,true,normal).unwrap(),vec![
        Event::Key{window:a,code:257,pressed:true}]);
}

#[test]
fn leased_keyboard_uses_canonical_focus_across_three_client_lifetimes() {
    use supra_window::async_commit::AsyncCoordinator;
    use input::keyboard::{Event,Keyboard,Modifiers,Error as KeyError};
    let mut c=AsyncCoordinator::new(3,3);
    let size=Size{width:8,height:6};
    let map=|c:&mut AsyncCoordinator<u8>,serial:u32| {
        let client=c.connect().unwrap();
        let window=c.create(client,1).unwrap();
        c.configure(window,serial,size).unwrap();
        c.acknowledge(client,1,serial).unwrap();
        let buffer=c.register_buffer(client,2,0).unwrap();
        c.attach(client,1,Some(buffer)).unwrap();
        let lease=c.commit(client,1,Some(size)).unwrap().lease.unwrap();
        c.complete(lease).unwrap();
        (client,window)
    };
    let (ca,a)=map(&mut c,1);
    let (cb,b)=map(&mut c,2);
    let origins=[origin(a,0,0),origin(b,10,0)];
    let mut k=Keyboard::default();
    let normal=Modifiers::default();
    let shift=Modifiers{depressed:1,..normal};
    let enter=|window,keys|Event::Enter{window,keys};
    let mods=|window,state|Event::Modifiers{window,state};
    let key=|window,code,pressed|Event::Key{window,code,pressed};

    assert!(k.key(c.coordinator(),42,true,shift).unwrap().is_empty());
    c.activate_at(OUTPUT,&origins,point(1,1)).unwrap();
    assert_eq!(k.sync(c.coordinator()),vec![enter(a,vec![42]),mods(a,shift)]);
    assert_eq!(k.key(c.coordinator(),30,true,shift).unwrap(),vec![key(a,30,true)]);
    c.activate_at(OUTPUT,&origins,point(11,1)).unwrap();
    assert_eq!(k.sync(c.coordinator()),vec![Event::Leave(a),enter(b,vec![30,42]),mods(b,shift)]);
    c.disconnect(cb).unwrap();
    k.retire(b);
    assert_eq!(input::keyboard_target(c.coordinator()),None);
    assert!(k.sync(c.coordinator()).is_empty());
    assert!(k.key(c.coordinator(),30,false,shift).unwrap().is_empty());

    let (cc,z)=map(&mut c,3);
    assert_ne!(z,b);
    assert_ne!(z,a);
    c.activate_at(OUTPUT,&[origin(a,0,0),origin(z,10,0)],point(11,1)).unwrap();
    assert_eq!(k.key(c.coordinator(),31,false,normal),Err(KeyError::UnbalancedKey));
    assert_eq!(k.sync(c.coordinator()),vec![enter(z,vec![42]),mods(z,shift)]);
    assert_eq!(k.key(c.coordinator(),42,false,normal).unwrap(),vec![key(z,42,false),mods(z,normal)]);
    c.attach(cc,1,None).unwrap();
    let detached=c.commit(cc,1,None).unwrap();
    assert!(detached.lease.is_none());
    assert_eq!(k.sync(c.coordinator()),vec![Event::Leave(z)]);
    assert!(k.sync(c.coordinator()).is_empty());
    c.disconnect(cc).unwrap();
    c.disconnect(ca).unwrap();
    assert_eq!(input::keyboard_target(c.coordinator()),None);
    assert_eq!((c.active_uses(),c.retained_buffers()),(0,0));
}

#[test]
fn interactive_resize_authorization_is_one_shot_and_bound_to_live_press() {
    use input::{pointer::Pointer,resize::{Resize,Edge,Limits,Geometry,Request,Error as ResizeError}};
    let mut i=XdgIngress::new(2048);
    let (ca,a)=mapped(&mut i,1,false);
    let (_,b)=mapped(&mut i,2,false);
    let origins=[origin(a,0,0),origin(b,10,0)];
    let limits=Limits{min:Size{width:2,height:2},max:Size{width:16,height:12}};
    let mut p=Pointer::default();
    let mut r=Resize::default();
    let c=i.coordinator();
    p.motion(c,OUTPUT,&origins,point(7,2)).unwrap();
    assert_eq!(r.begin(&p,c,Request{window:a,serial:7,origin:point(0,0),edge:Edge::Right,limits}),Err(ResizeError::Unauthorized));
    p.button(c,OUTPUT,&origins,272,true).unwrap();
    assert_eq!(r.record_press(&p,b,272,7),Err(ResizeError::InvalidPress));
    r.record_press(&p,a,272,7).unwrap();
    assert_eq!(r.begin(&p,c,Request{window:b,serial:7,origin:point(10,0),edge:Edge::Right,limits}),Err(ResizeError::Unauthorized));
    assert_eq!(r.begin(&p,c,Request{window:a,serial:6,origin:point(0,0),edge:Edge::Right,limits}),Err(ResizeError::Unauthorized));
    r.begin(&p,c,Request{window:a,serial:7,origin:point(0,0),edge:Edge::Right,limits}).unwrap();
    assert_eq!(r.record_press(&p,a,272,8),Err(ResizeError::InvalidPress));
    assert_eq!(r.begin(&p,c,Request{window:a,serial:7,origin:point(0,0),edge:Edge::Right,limits}),Err(ResizeError::Busy));
    p.motion(c,OUTPUT,&origins,point(15,2)).unwrap();
    assert_eq!(r.suggestion(&p,c).unwrap(),Some(Geometry{origin:point(0,0),size:Size{width:16,height:6}}));
    assert_eq!(input::SceneView::mapped_size(c,a),Some(Size{width:8,height:6}));
    p.button(c,OUTPUT,&origins,273,true).unwrap();
    p.button(c,OUTPUT,&origins,272,false).unwrap();
    assert_eq!(r.sync(&p,c),Some(a));
    assert_eq!(r.suggestion(&p,c).unwrap(),None);
    assert_eq!(r.begin(&p,c,Request{window:a,serial:7,origin:point(0,0),edge:Edge::Right,limits}),Err(ResizeError::Unauthorized));
    p.button(c,OUTPUT,&origins,273,false).unwrap();
    p.motion(c,OUTPUT,&origins,point(7,2)).unwrap();
    p.button(c,OUTPUT,&origins,272,true).unwrap();
    r.record_press(&p,a,272,9).unwrap();
    r.begin(&p,c,Request{window:a,serial:9,origin:point(0,0),edge:Edge::Right,limits}).unwrap();
    i.disconnect(ca).unwrap();
    assert_eq!(r.sync(&p,i.coordinator()),Some(a));
    p.retire(a);
    assert_eq!(r.suggestion(&p,i.coordinator()).unwrap(),None);
}

#[test]
fn interactive_resize_edges_anchor_and_clamp_without_mutating_scene() {
    use input::{pointer::Pointer,resize::{Resize,Edge,Limits,Geometry,Request}};
    let mut i=XdgIngress::new(2048);
    let (_,a)=mapped(&mut i,1,false);
    let origins=[origin(a,4,4)];
    let limits=Limits{min:Size{width:2,height:2},max:Size{width:16,height:12}};
    let c=i.coordinator();
    for (edge,x,y,w,h) in [
        (Edge::Top,4,7,8,3),(Edge::Bottom,4,4,8,9),
        (Edge::Left,6,4,6,6),(Edge::Right,4,4,10,6),
        (Edge::TopLeft,6,7,6,3),(Edge::TopRight,4,7,10,3),
        (Edge::BottomLeft,6,4,6,9),(Edge::BottomRight,4,4,10,9),
    ] {
        let mut p=Pointer::default();let mut r=Resize::default();
        p.motion(c,OUTPUT,&origins,point(5,5)).unwrap();
        p.button(c,OUTPUT,&origins,272,true).unwrap();
        r.record_press(&p,a,272,1).unwrap();
        r.begin(&p,c,Request{window:a,serial:1,origin:point(4,4),edge,limits}).unwrap();
        p.motion(c,OUTPUT,&origins,point(7,8)).unwrap();
        assert_eq!(r.suggestion(&p,c).unwrap(),Some(Geometry{origin:point(x,y),size:Size{width:w,height:h}}));
        if edge==Edge::TopLeft {
            p.motion(c,OUTPUT,&origins,point(i64::MAX,i64::MAX)).unwrap();
            assert_eq!(r.suggestion(&p,c).unwrap(),Some(Geometry{origin:point(10,8),size:Size{width:2,height:2}}));
            // Use the opposite extreme without overflowing local pointer coordinates.
            p.motion(c,OUTPUT,&origins,point(i64::MIN+4,i64::MIN+4)).unwrap();
            assert_eq!(r.suggestion(&p,c).unwrap(),Some(Geometry{origin:point(-4,-2),size:Size{width:16,height:12}}));
        }
        assert_eq!(input::SceneView::mapped_size(c,a),Some(Size{width:8,height:6}));
        p.retire(a);r.retire(a);
        assert_eq!(r.active_window(),None);
    }
}
