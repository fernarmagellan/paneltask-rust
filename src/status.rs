use std::{sync::mpsc::{self,Receiver},time::Duration};
use windows::{
    Devices::Radios::{Radio,RadioKind,RadioState},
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
    pub network:String, pub bluetooth:String, pub audio:String,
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

fn bluetooth()->windows::core::Result<&'static str> {
    let radios=Radio::GetRadiosAsync()?.get()?;
    for i in 0..radios.Size()? {
        let radio=radios.GetAt(i)?;
        if radio.Kind()?==RadioKind::Bluetooth {
            return Ok(match radio.State()? {
                RadioState::On=>"BT вкл",
                RadioState::Off|RadioState::Disabled=>"BT выкл",
                _=>"BT ?"
            })
        }
    }
    Ok("BT —")
}

fn volume()->windows::core::Result<String> {
    unsafe {
        let devices:IMMDeviceEnumerator=CoCreateInstance(&MMDeviceEnumerator,None,CLSCTX_ALL)?;
        let device=devices.GetDefaultAudioEndpoint(eRender,eMultimedia)?;
        let endpoint:IAudioEndpointVolume=device.Activate(CLSCTX_ALL,None)?;
        if endpoint.GetMute()?.as_bool() { return Ok("Без звука".into()) }
        Ok(format!("Звук {:.0}%",endpoint.GetMasterVolumeLevelScalar()?*100.))
    }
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
                network:network(), bluetooth:bluetooth().unwrap_or("BT ?").into(),
                audio:volume().unwrap_or_else(|_|"Звук —".into()), ..Status::default()
            };
            let mut power=[0u32;3];
            if GetSystemPowerStatus(power.as_mut_ptr().cast())!=0 {
                let [ac,flags,percent,_]=power[0].to_le_bytes();
                if flags&128==0 && percent<=100 {
                    s.power=format!("{} {}%",if ac==1 {"AC"} else {"АКБ"},percent);
                }
            }
            let mut mem=[0u64;8];
            mem[0]=64;
            if GlobalMemoryStatusEx(mem.as_mut_ptr())!=0 { s.memory=format!("RAM {}%",mem[0]>>32); }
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
