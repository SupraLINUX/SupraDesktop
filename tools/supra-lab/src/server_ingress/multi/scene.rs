//! Independent multi-window presentation boundary. Placements are explicit
//! trusted lab policy, never a client request or desktop window manager.
use super::{ppm,W,H};
use super::super::host::Host;
use std::{io,path::Path};
use supra_render_cpu::presentation::{CpuPresentation,Placement};
use supra_window::{WindowId,Size,cpu_content::ingress::XdgIngress,input::{self,Origin,Point,Hit}};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum Shot { Stacked, Reversed, Retired, Updated }

impl Shot {
    fn name(self)->&'static str {
        match self { Self::Stacked=>"stacked",Self::Reversed=>"reversed",Self::Retired=>"retired",Self::Updated=>"updated" }
    }
}

pub(super) struct Scene {
    presenter:CpuPresentation,
    host:Option<Host>,
}

impl Scene {
    pub(super) fn new(ingress:&XdgIngress,dir:&Path)->io::Result<Self> {
        Ok(Self{presenter:CpuPresentation::new(ingress.coordinator(),W,H,(W*H) as usize).unwrap(),
            host:Host::from_environment(dir,4)?})
    }
    pub(super) fn finish(mut self)->io::Result<()> {
        if let Some(host)=&mut self.host { host.finish()?; }
        Ok(())
    }

    pub(super) fn capture(&mut self,ingress:&mut XdgIngress,a:Option<WindowId>,b:WindowId,
        shot:Shot,callback:Option<u64>,dir:&Path)->io::Result<()> {
        let mut origins=Vec::new();
        if let Some(window)=a { origins.push(Origin{window,position:Point{x:-17,y:0}}); }
        origins.push(Origin{window:b,position:Point{x:37,y:19}});
        let output=Size{width:W,height:H};
        let (point,target,local)=match shot {
            Shot::Stacked=>(Point{x:40,y:20},b,Point{x:3,y:1}),
            Shot::Reversed=>(Point{x:10,y:10},a.unwrap(),Point{x:27,y:10}),
            Shot::Retired=>{
                assert_eq!(input::keyboard_target(ingress.coordinator()),None);
                assert_eq!(input::hit_test(ingress.coordinator(),output,&origins,Point{x:10,y:10}).unwrap(),None);
                (Point{x:40,y:20},b,Point{x:3,y:1})
            }
            Shot::Updated=>(Point{x:40,y:20},b,Point{x:3,y:1}),
        };
        let hit=ingress.activate_at(output,&origins,point).unwrap();
        assert_eq!(hit,Some(Hit{window:target,local}));
        assert_eq!(input::keyboard_target(ingress.coordinator()),Some(target));
        let overlap=input::hit_test(ingress.coordinator(),output,&origins,Point{x:40,y:20}).unwrap().unwrap();
        assert_eq!(overlap.window,target);
        let placements:Vec<_>=ingress.coordinator().stacking().iter().map(|&window|{
            let o=origins.iter().find(|o|o.window==window).unwrap();
            Placement{window,x:o.position.x,y:o.position.y,callback_eligible:window==b&&callback.is_some()}
        }).collect();
        std::fs::write(dir.join(format!("input-{}.txt",shot.name())),
            format!("target={} local={},{} overlap={} focus={}\n",if target==b{"B"}else{"A"},local.x,local.y,
                if overlap.window==b{"B"}else{"A"},if input::keyboard_target(ingress.coordinator())==Some(b){"B"}else{"A"}))?;
        let submission=self.presenter.submit(ingress.coordinator(),&placements).unwrap();
        assert!(submission.recomposited_pixels>0);
        let pixels=self.presenter.pixels(&submission.token).unwrap();
        assert!(pixels.iter().all(|p|p[3]==255));
        std::fs::write(dir.join(format!("scene-{}.ppm",shot.name())),ppm(pixels))?;
        if let Some(host)=&mut self.host {
            let n=match shot { Shot::Stacked=>1,Shot::Reversed=>2,Shot::Retired=>3,Shot::Updated=>4 };
            // Complete canonical callback only after the actual host frame.
            host.present(pixels,n,dir)?;
        }
        let expected=callback.map_or_else(Vec::new,|cb|vec![(b,vec![cb])]);
        assert_eq!(self.presenter.complete_ingress(ingress,&submission.token).unwrap(),expected);
        // Re-submit identical scene: no new damage or callbacks.
        let unchanged=self.presenter.submit(ingress.coordinator(),&placements).unwrap();
        assert_eq!(unchanged.recomposited_pixels,0);
        assert!(self.presenter.complete_ingress(ingress,&unchanged.token).unwrap().is_empty());
        Ok(())
    }
}
