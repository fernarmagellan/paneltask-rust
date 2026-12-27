use serde::{Serialize,Deserialize};
use std::{collections::BTreeMap,fs,path::PathBuf};

#[derive(Clone,Serialize,Deserialize,PartialEq)]
#[serde(default)]
pub struct Config {
    pub glass:bool, pub blur:bool, pub tint:[u8;3], pub accent:[u8;3],
    pub opacity:u8, pub shine:u8, pub radius:f32, pub size:f32, pub gap:f32,
    pub padding:f32, pub offset:f32, pub align:usize, pub top:bool,
    pub motion:bool, pub zoom:f32, pub speed:f32, pub clock:bool,
    pub running:bool, pub shell_radius:f32, pub pins:Vec<PathBuf>,
    pub icons:BTreeMap<PathBuf,PathBuf>,
}
impl Default for Config {
    fn default()->Self {
        let windows=PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(||r"C:\Windows".into()));
        let system=windows.join("System32");
        Self {
            glass:true, blur:true, tint:[18,28,54], accent:[105,228,234],
            opacity:155, shine:90, radius:26., size:32., gap:6., padding:12.,
            offset:10., align:1, top:false, motion:true, zoom:1.22,speed:0.16,
            clock:true, running:true, shell_radius:0.,
            pins:vec![windows.join("explorer.exe"),system.join("notepad.exe"),system.join("calc.exe")],
            icons:BTreeMap::new()
        }
    }
}
fn file()->PathBuf {
    PathBuf::from(std::env::var_os("APPDATA").unwrap_or_else(||".".into()))
        .join("PanelTask").join("settings.json")
}
impl Config {
    pub fn load()->Result<Self,String> {
        match fs::read(file()) {
            Ok(bytes)=>serde_json::from_slice(&bytes).map_err(|e|e.to_string()),
            Err(e) if e.kind()==std::io::ErrorKind::NotFound=>Ok(Self::default()),
            Err(e)=>Err(e.to_string())
        }
    }
    pub fn save(&self)->std::io::Result<()> {
        let path=file();
        fs::create_dir_all(path.parent().unwrap())?;
        let temp=path.with_extension("tmp");
        fs::write(&temp,serde_json::to_vec_pretty(self)?)?;
        fs::rename(temp,path)
    }
    pub fn preset(&mut self,index:usize) {
        let mut p=Self::default();
        match index {
            1=>{ p.tint=[231,241,255]; p.accent=[28,76,173]; p.opacity=212; p.radius=18.; }
            2=>{ p.tint=[22,20,30]; p.accent=[244,160,113]; p.opacity=255;
                 p.glass=false; p.blur=false; p.size=24.; p.padding=8.; p.radius=10.; }
            _=>()
        }
        p.pins=self.pins.clone();
        p.icons=self.icons.clone();
        p.shell_radius=self.shell_radius;
        *self=p;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn older_settings_get_defaults() {
        let cfg:Config=serde_json::from_str(r#"{"size":42}"#).unwrap();
        assert_eq!(cfg.size,42.);
        assert!(cfg.glass);
        assert_eq!(cfg.shell_radius,0.);
    }
    #[test]
    fn presets_preserve_shortcuts() {
        let mut cfg=Config::default();
        cfg.pins.push("D:/Тест/demo.exe".into());
        cfg.icons.insert(cfg.pins[3].clone(),"logo.png".into());
        cfg.preset(2);
        let copy:Config=serde_json::from_slice(&serde_json::to_vec(&cfg).unwrap()).unwrap();
        assert!(copy==cfg && copy.icons.contains_key(&copy.pins[3]));
    }
}
