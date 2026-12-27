use serde::{Serialize,Deserialize};
use std::{collections::BTreeMap,fs,path::PathBuf};

#[derive(Clone,Serialize,Deserialize,PartialEq)]
#[serde(default)]
pub struct Config {
    pub glass:bool, pub blur:bool, pub tint:[u8;3], pub accent:[u8;3],
    pub opacity:u8, pub shine:u8, pub radius:f32, pub size:f32, pub gap:f32,
    pub padding:f32, pub offset:f32, pub align:usize,
    pub motion:bool, pub zoom:f32, pub speed:f32, pub clock:bool,
    pub running:bool, pub replace:bool, pub bar:bool, pub bar_height:f32,
    pub bar_inset:f32, pub bar_top:f32, pub bar_radius:f32,
    pub date:bool, pub seconds:bool, pub network:bool, pub bluetooth:bool,
    pub audio:bool, pub battery:bool, pub language:bool, pub resources:bool,
     pub pins:Vec<PathBuf>,
    pub icons:BTreeMap<PathBuf,PathBuf>,
}
impl Default for Config {
    fn default()->Self {
        let windows=PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(||r"C:\Windows".into()));
        let system=windows.join("System32");
        Self {
            glass:false, blur:false, tint:[22,20,30], accent:[244,160,113],
            opacity:255, shine:35, radius:10., size:24., gap:6., padding:8.,
            offset:4., align:1, motion:true, zoom:1.22,speed:0.16,
            clock:true, running:true, replace:true, bar:true, bar_height:40.,
            bar_inset:14., bar_top:9., bar_radius:13.,
            date:true, seconds:false, network:true, bluetooth:true, audio:true,
            battery:true, language:true, resources:true,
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
        self.glass=index!=2;
        self.blur=index!=2;
        self.shine=35;
        (self.tint,self.accent,self.opacity,self.radius)=match index {
            0=>([18,28,54],[105,228,234],185,20.),
            1=>([231,241,255],[28,76,173],212,18.),
            _=>([22,20,30],[244,160,113],255,10.)
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn older_settings_get_defaults() {
        let cfg:Config=serde_json::from_str(r#"{"size":42}"#).unwrap();
        assert_eq!(cfg.size,42.);
        assert!(!cfg.glass && cfg.bar && cfg.replace);

    }
    #[test]
    fn presets_preserve_shortcuts() {
        let mut cfg=Config::default();
        cfg.pins.push("D:/Тест/demo.exe".into());
        cfg.icons.insert(cfg.pins[3].clone(),"logo.png".into());
        cfg.replace=false;
        cfg.clock=false;
        cfg.preset(0);
        assert!(!cfg.replace && !cfg.clock && cfg.blur);
        cfg.preset(2);
        assert!(!cfg.blur && !cfg.glass && cfg.opacity==255);
        let copy:Config=serde_json::from_slice(&serde_json::to_vec(&cfg).unwrap()).unwrap();
        assert!(copy==cfg && copy.icons.contains_key(&copy.pins[3]));
    }
}

#[test]
fn upgrade_keeps_graphite_and_moves_clock_to_system_bar() {
    let old=r#"{"shell_radius":22,"top":true,"clock":true,"tint":[22,20,30],"glass":false,"blur":false,"pins":[]}"#;
    let c:Config=serde_json::from_str(old).unwrap();
    assert!(c.replace && c.bar && c.clock && c.pins.is_empty());
    assert_eq!(c.tint,[22,20,30]);
    let saved=serde_json::to_string(&c).unwrap();
    assert!(!saved.contains("shell_radius"));
}
