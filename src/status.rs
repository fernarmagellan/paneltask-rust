use std::{sync::mpsc::{self,Receiver},time::Duration};
use windows::{
    Devices::Radios::{Radio,RadioKind,RadioState,RadioAccessStatus},
    Networking::Connectivity::{NetworkConnectivityLevel,NetworkInformation},
    Win32::{Media::Audio::{Endpoints::IAudioEndpointVolume,IMMDeviceEnumerator,MMDeviceEnumerator,eRender,eMultimedia},
        System::Com::{CoCreateInstance,CLSCTX_ALL}},
};

#[link(name="runtimeobject")]
extern "system" { fn RoInitialize(kind:u32)->i32; fn RoUninitialize(); }
#[link(name="kernel32")]
extern "system" {
    fn GetSystemPowerStatus(data:*mut u8)->i32;
    fn GlobalMemoryStatusEx(data:*mut u64)->i32;
    fn GetSystemTimes(idle:*mut u64,kernel:*mut u64,user:*mut u64)->i32;
}

#[derive(Default)]
pub struct Status {
    pub network:String, pub profile:String, pub bluetooth:Option<bool>, pub wifi:Option<bool>,
    pub volume:Option<(f32,bool)>, pub memory_gb:String, pub remaining:String,
    pub power:String, pub memory:String, pub cpu:String,
}

fn network()->String {
    let Ok(profile)=NetworkInformation::GetInternetConnectionProfile() else { return "Сеть —".into() };
    match profile.GetNetworkConnectivityLevel() {
        Ok(NetworkConnectivityLevel::InternetAccess)=>{
            if profile.IsWlanConnectionProfile().unwrap_or(false) { "Wi-Fi".into() }
            else { "Онлайн".into() }
        }
        Ok(NetworkConnectivityLevel::None)=>"Офлайн".into(),
        Ok(_)=>"Без интернета".into(),
        Err(_)=>"Сеть ?".into()
    }
}

pub struct UiApartment(bool);
impl UiApartment {
    pub fn new()->Self { Self(unsafe { RoInitialize(0)>=0 }) }
}
impl Drop for UiApartment {
    fn drop(&mut self) { if self.0 { unsafe { RoUninitialize(); } } }
}

fn radio(kind:RadioKind)->Option<Radio> {
    let radios=Radio::GetRadiosAsync().ok()?.get().ok()?;
    (0..radios.Size().ok()?).filter_map(|i|radios.GetAt(i).ok())
        .find(|device|device.Kind().ok()==Some(kind))
}

fn enabled(kind:RadioKind)->Option<bool> {
    match radio(kind)?.State().ok()? {
        RadioState::On=>Some(true),
        RadioState::Off=>Some(false),
        _=>None
    }
}

pub fn set_radio(wifi:bool,on:bool)->Receiver<bool> {
    let (tx,rx)=mpsc::channel();
    // Windows requires the permission request to start on the UI thread.
    let access=Radio::RequestAccessAsync();
    std::thread::spawn(move || {
        if unsafe { RoInitialize(1) }<0 { let _=tx.send(false); return }
        let result=(||{
            let kind=if wifi {RadioKind::WiFi} else {RadioKind::Bluetooth};
            if access.ok()?.get().ok()?!=RadioAccessStatus::Allowed { return None }
            let state=if on {RadioState::On} else {RadioState::Off};
            let outcome=radio(kind)?.SetStateAsync(state).ok()?.get().ok()?;
            Some(outcome==RadioAccessStatus::Allowed)
        })();
        let _=tx.send(result==Some(true));
        unsafe { RoUninitialize(); }
    });
    rx
}

fn endpoint()->windows::core::Result<IAudioEndpointVolume> {
    unsafe {
        let devices:IMMDeviceEnumerator=CoCreateInstance(&MMDeviceEnumerator,None,CLSCTX_ALL)?;
        let device=devices.GetDefaultAudioEndpoint(eRender,eMultimedia)?;
        device.Activate(CLSCTX_ALL,None)
    }
}

pub fn volume()->Option<(f32,bool)> {
    unsafe {
        let device=endpoint().ok()?;
        Some((device.GetMasterVolumeLevelScalar().ok()?*100.,device.GetMute().ok()?.as_bool()))
    }
}

pub fn set_audio(level:Option<f32>,mute:Option<bool>)->windows::core::Result<()> {
    let device=endpoint()?;
    unsafe {
        if let Some(n)=level { device.SetMasterVolumeLevelScalar(n.clamp(0.,100.)/100.,std::ptr::null())?; }
        if let Some(m)=mute { device.SetMute(m,std::ptr::null())?; }
    }
    Ok(())
}

fn cpu_percent(previous:(u64,u64),current:(u64,u64))->Option<u64> {
    let total=current.1.checked_sub(previous.1)?;
    let idle=current.0.checked_sub(previous.0)?;
    if previous.1==0 || total==0 { return None }
    Some(total.saturating_sub(idle)*100/total)
}

pub fn start()->Receiver<Status> {
    let (tx,rx)=mpsc::sync_channel(1);
    std::thread::spawn(move || unsafe {
        if RoInitialize(1)<0 { return }
        let mut prev=(0,0);
        loop {
            let mut s=Status {
                network:network(), bluetooth:enabled(RadioKind::Bluetooth),wifi:enabled(RadioKind::WiFi),
                profile:NetworkInformation::GetInternetConnectionProfile().and_then(|p|p.ProfileName())
                    .map(|name|name.to_string()).unwrap_or_default(),
                volume:volume(), ..Status::default()
            };
            let mut power=[0u32;3];
            if GetSystemPowerStatus(power.as_mut_ptr().cast())!=0 {
                let [ac,flags,percent,_]=power[0].to_le_bytes();
                if flags&128==0 && percent<=100 {
                    if power[1]!=u32::MAX && ac==0 {
                        s.remaining=format!("Осталось около {} ч {} мин",power[1]/3600,power[1]%3600/60);
                    }
                    s.power=format!("{} {}%",if ac==1 {"AC"} else {"АКБ"},percent);
                }
            }
            let mut mem=[0u64;8];
            mem[0]=64;
            if GlobalMemoryStatusEx(mem.as_mut_ptr())!=0 {
                s.memory=format!("RAM {}%",mem[0]>>32);
                let gb=1073741824.0;
                s.memory_gb=format!("{:.1} из {:.1} ГБ",(mem[1]-mem[2]) as f64/gb,mem[1] as f64/gb);
            }
            let (mut idle,mut kernel,mut user)=(0,0,0);
            if GetSystemTimes(&mut idle,&mut kernel,&mut user)!=0 {
                let now=(idle,kernel+user);
                if let Some(n)=cpu_percent(prev,now) { s.cpu=format!("CPU {n}%"); }
                prev=now;
            }
            if tx.send(s).is_err() { break }
            std::thread::sleep(Duration::from_secs(2));
        }
        RoUninitialize();
    });
    rx
}

#[test]
fn cpu_excludes_idle_and_warmup() {
    assert_eq!(cpu_percent((0,0),(30,50)),None);
    assert_eq!(cpu_percent((30,50),(70,150)),Some(60));
    assert_eq!(cpu_percent((70,150),(70,150)),None);
}
