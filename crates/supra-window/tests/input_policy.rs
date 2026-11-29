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
