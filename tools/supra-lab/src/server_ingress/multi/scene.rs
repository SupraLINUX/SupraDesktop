//! Independent multi-window presentation boundary. Placements are explicit
//! trusted lab policy, never a client request or desktop window manager.
use super::{ppm,W,H};
use std::{io,path::Path};
use supra_render_cpu::presentation::{CpuPresentation,Placement};
use supra_window::{WindowId,cpu_content::ingress::XdgIngress};

#[derive(Clone,Copy,Debug,PartialEq,Eq)]
pub(super) enum Shot { Stacked, Reversed, Retired, Updated }

impl Shot {
    fn name(self)->&'static str {
        match self { Self::Stacked=>"stacked",Self::Reversed=>"reversed",Self::Retired=>"retired",Self::Updated=>"updated" }
    }
}

pub(super) struct Scene {
    presenter:CpuPresentation,
}

impl Scene {
    pub(super) fn new(ingress:&XdgIngress)->Self {
        Self{presenter:CpuPresentation::new(ingress.coordinator(),W,H,(W*H) as usize).unwrap()}
    }

    pub(super) fn capture(&mut self,ingress:&mut XdgIngress,a:Option<WindowId>,b:WindowId,
        shot:Shot,callback:Option<u64>,dir:&Path)->io::Result<()> {
        let mut placements=Vec::new();
        if let Some(window)=a { placements.push(Placement{window,x:-17,y:0,callback_eligible:false}); }
        placements.push(Placement{window:b,x:37,y:19,callback_eligible:callback.is_some()});
        if shot==Shot::Reversed { placements.reverse(); }
        let submission=self.presenter.submit(ingress.coordinator(),&placements).unwrap();
        assert!(submission.recomposited_pixels>0);
        let pixels=self.presenter.pixels(&submission.token).unwrap();
        assert!(pixels.iter().all(|p|p[3]==255));
        std::fs::write(dir.join(format!("scene-{}.ppm",shot.name())),ppm(pixels))?;
        let expected=callback.map_or_else(Vec::new,|cb|vec![(b,vec![cb])]);
        assert_eq!(self.presenter.complete_ingress(ingress,&submission.token).unwrap(),expected);
        // Re-submit identical scene: no new damage or callbacks.
        let unchanged=self.presenter.submit(ingress.coordinator(),&placements).unwrap();
        assert_eq!(unchanged.recomposited_pixels,0);
        assert!(self.presenter.complete_ingress(ingress,&unchanged.token).unwrap().is_empty());
        Ok(())
    }
}
