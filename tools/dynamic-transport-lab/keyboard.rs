//! Bounded private host keyboard transport. No second focus or key state.
use std::{collections::BTreeMap,fs::File,io::{Read,Seek,SeekFrom},os::fd::AsFd,path::Path};
use supra_window::{WindowId,commit::Coordinator,input::keyboard::{Keyboard,Event,Modifiers}};
use wayland_server::{Resource,protocol::{wl_keyboard,wl_surface}};
use super::emit;

type Surfaces=BTreeMap<WindowId,(usize,wl_surface::WlSurface)>;
pub(super) struct KeySeat {
    policy:Keyboard,
    pub(super) resources:BTreeMap<usize,wl_keyboard::WlKeyboard>,
    map:File,size:u32,events:usize,
}
impl KeySeat {
    pub(super) fn new(path:&Path)->Result<Self,String>{
        let mut map=File::open(path).map_err(|e|e.to_string())?;
        let meta=map.metadata().map_err(|e|e.to_string())?;
        if !meta.is_file()||!(2..=1048576).contains(&meta.len()){return Err("invalid fixture keymap size".into());}
        let mut bytes=Vec::new();
        (&mut map).take(1048577).read_to_end(&mut bytes).map_err(|e|e.to_string())?;
        if bytes.len()!=meta.len() as usize||bytes.last()!=Some(&0)||bytes[..bytes.len()-1].contains(&0){
            return Err("invalid fixture keymap bytes".into());
        }
        map.seek(SeekFrom::Start(0)).map_err(|e|e.to_string())?;
        Ok(Self{policy:Keyboard::default(),resources:BTreeMap::new(),map,size:bytes.len() as u32,events:0})
    }
    pub(super) fn register(&mut self,ordinal:usize,resource:wl_keyboard::WlKeyboard)->Result<(),String>{
        if self.resources.contains_key(&ordinal){return Err("duplicate keyboard".into());}
        resource.keymap(wl_keyboard::KeymapFormat::XkbV1,self.map.as_fd(),self.size);
        self.resources.insert(ordinal,resource);
        emit(format!("KEYMAP {ordinal} {}",self.size));
        Ok(())
    }
    pub(super) fn retire(&mut self,id:WindowId){self.policy.retire(id);}
    fn deliver(&self,events:Vec<Event>,surfaces:&Surfaces,serial:&mut u32)->Result<(),String>{
        for event in events {
            let id=match &event {Event::Leave(id)|Event::Enter{window:id,..}|Event::Key{window:id,..}|Event::Modifiers{window:id,..}=>*id};
            let (ordinal,surface)=surfaces.get(&id).ok_or("missing keyboard surface")?;
            let keyboard=self.resources.get(ordinal).ok_or("missing keyboard resource")?;
            if !surface.is_alive()||!keyboard.is_alive(){return Err("dead keyboard target".into());}
            *serial=serial.checked_add(1).ok_or("keyboard serial overflow")?;
            let n=*serial;
            match event {
                Event::Leave(_)=>{keyboard.leave(n,surface);emit(format!("KEY {ordinal} L"));}
                Event::Enter{keys,..}=>{
                    let bytes=keys.iter().flat_map(|k|k.to_ne_bytes()).collect();
                    keyboard.enter(n,surface,bytes);
                    let tail=keys.iter().map(|k|format!(" {k}")).collect::<String>();
                    emit(format!("KEY {ordinal} E{tail}"));
                }
                Event::Key{code,pressed,..}=>{
                    keyboard.key(n,n,code,if pressed{wl_keyboard::KeyState::Pressed}else{wl_keyboard::KeyState::Released});
                    emit(format!("KEY {ordinal} K {code} {}",u8::from(pressed)));
                }
                Event::Modifiers{state,..}=>{
                    keyboard.modifiers(n,state.depressed,state.latched,state.locked,state.group);
                    emit(format!("KEY {ordinal} M {} {} {} {}",state.depressed,state.latched,state.locked,state.group));
                }
            }
        }
        Ok(())
    }
    pub(super) fn sync(&mut self,core:&Coordinator,surfaces:&Surfaces,serial:&mut u32)->Result<(),String>{
        let events=self.policy.sync(core);
        self.deliver(events,surfaces,serial)
    }
    pub(super) fn host_event(&mut self,core:&Coordinator,surfaces:&Surfaces,serial:&mut u32,command:&str)->Result<(),String>{
        if self.events>=8{return Err("too many keyboard events".into());}
        let fields=command.split_ascii_whitespace().collect::<Vec<_>>();
        let events=match fields.as_slice(){
            ["key","K",code @ ("42"|"30"|"48"),state @ ("0"|"1")]=>{
                self.policy.key_with_current_modifiers(core,code.parse().map_err(|_|"invalid key")?,*state=="1").map_err(|e|format!("{e:?}"))?
            }
            ["key","M",depressed @ ("0"|"1"),"0","0","0"]=>{
                self.policy.modifiers(core,Modifiers{depressed:depressed.parse().map_err(|_|"invalid modifier")?,..Modifiers::default()})
            }
            _=>return Err("unsupported host keyboard fixture event".into()),
        };
        self.deliver(events,surfaces,serial)?;
        self.events+=1;Ok(())
    }
    pub(super) fn finish(&self)->Result<(),String>{
        if self.events!=8||!self.resources.is_empty(){return Err("incomplete keyboard fixture".into());}
        emit("KEYBOARD_CLEAN".into());Ok(())
    }
}
