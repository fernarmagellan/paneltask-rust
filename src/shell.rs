// A separate instance owns the temporary change. Wait on the UI process
// and a stop event so a UI crash also restores Explorer's taskbar.
use crate::win;
use std::{io,process::{Child,Command}};

#[link(name="kernel32")]
extern "system" {
    fn CreateEventW(attrs:usize,manual:i32,initial:i32,name:*const u16)->isize;
    fn OpenEventW(access:u32,inherit:i32,name:*const u16)->isize;
    fn ResetEvent(event:isize)->i32;
    fn WaitForSingleObject(handle:isize,ms:u32)->u32;
    fn SetEvent(event:isize)->i32;
    fn OpenProcess(access:u32,inherit:i32,pid:u32)->isize;
    fn CloseHandle(handle:isize)->i32;
    fn WaitForMultipleObjects(count:u32,handles:*const isize,all:i32,ms:u32)->u32;
}

fn name(pid:u32)->Vec<u16> {
    format!(r"Local\PanelTask.Stop.{pid}").encode_utf16().chain([0]).collect()
}

fn tray_name(pid:u32)->Vec<u16> {
    format!(r"Local\PanelTask.Tray.{pid}").encode_utf16().chain([0]).collect()
}

pub fn watch(pid:u32) {
    const SYNCHRONIZE:u32=0x100000;
    unsafe {
        let parent=OpenProcess(SYNCHRONIZE,0,pid);
        let event=OpenEventW(SYNCHRONIZE,0,name(pid).as_ptr());
        let tray=OpenEventW(SYNCHRONIZE,0,tray_name(pid).as_ptr());
        if tray==0 || parent==0 || event==0 { return }
        let handles=[parent,event];
        manage(|| WaitForMultipleObjects(2,handles.as_ptr(),0,180)==258,
            win::shell,win::visible,win::show,
            ||WaitForSingleObject(tray,0)==0,win::TrayClip::install);
        CloseHandle(tray);
        CloseHandle(parent);
        CloseHandle(event);
    }
}

#[derive(Default)]
pub struct Guard(Option<(Child,isize,isize)>);
impl Guard {
    pub fn sync(&mut self,enabled:bool,tray_open:bool)->io::Result<()> {
        if let Some((child,_,_))=self.0.as_mut() {
            if child.try_wait()?.is_some() {
                self.stop();
                win::recover_shell();
                return Err(io::Error::other("Ошибка восстановления панели Windows"))
            }
        }
        if !enabled { self.stop(); }
        else if self.0.is_none() {
            let pid=std::process::id();
            let exe=std::env::current_exe()?;
            let event=unsafe { CreateEventW(0,1,0,name(pid).as_ptr()) };
            if event==0 { return Err(io::Error::last_os_error()) }
            let tray=unsafe { CreateEventW(0,1,0,tray_name(pid).as_ptr()) };
            if tray==0 {
                let error=io::Error::last_os_error();
                unsafe { CloseHandle(event); }
                return Err(error)
            }
            match Command::new(exe).arg("--taskbar-guard").arg(pid.to_string()).spawn() {
                Ok(child)=>self.0=Some((child,event,tray)),
                Err(e)=>{ unsafe { CloseHandle(tray); CloseHandle(event); } return Err(e) }
            }
        }
        if let Some((_,_,tray))=self.0.as_ref() {
            unsafe {
                if tray_open { SetEvent(*tray); } else { ResetEvent(*tray); }
            }
        }
        Ok(())
    }
    fn stop(&mut self) {
        if let Some((mut child,event,tray))=self.0.take() {
            unsafe { SetEvent(event); CloseHandle(event); CloseHandle(tray); }
            let _=child.wait();
        }
    }
}
impl Drop for Guard { fn drop(&mut self) { self.stop(); } }

fn manage<T>(mut running:impl FnMut()->bool,mut shell:impl FnMut()->isize,
          visible:impl Fn(isize)->bool,mut show:impl FnMut(isize,bool),
          mut tray_open:impl FnMut()->bool,clip:impl Fn(isize)->Option<T>) {
    let mut hidden=0;
    let mut preview=None;
    while running() {
        let hwnd=shell();
        if preview.is_some() && hwnd!=hidden { preview=None; }
        if tray_open() && hwnd!=0 && (hidden==hwnd || visible(hwnd)) {
            if preview.is_none() {
                hidden=hwnd;
                // Remember even a failed clip: show the intact taskbar as fallback.
                preview=Some(clip(hwnd));
                show(hwnd,true);
            }
            continue
        }
        if preview.is_some() {
            show(hidden,false);
            preview=None;
            continue
        }
        if visible(hwnd) {
            hidden=hwnd;
            show(hwnd,false);
        }
    }
    drop(preview);
    if hidden!=0 && hidden==shell() { show(hidden,true); }
}

#[test]
fn watch_restores_only_the_current_taskbar_after_explorer_restart() {
    let mut handles=[12,12,34,34].into_iter();
    let mut ticks=0..3;
    let mut calls=vec![];
    manage(||ticks.next().is_some(),||handles.next().unwrap(),|_|true,
        |hwnd,visible|calls.push((hwnd,visible)),||false,|_|Some(()));
    assert_eq!(calls,[(12,false),(12,false),(34,false),(34,true)]);
}

#[test]
fn watch_leaves_previously_hidden_taskbar_alone() {
    let mut ticks=0..2;
    manage(||ticks.next().is_some(),||12,|_|false,|_,_|panic!("unowned window"),||false,|_|Some(()));
}

#[test]
fn tray_preview_returns_to_dock_and_restores_on_exit() {
    let mut ticks=0..4;
    let mut preview=[false,true,true,false].into_iter();
    let mut calls=vec![];
    manage(||ticks.next().is_some(),||7,|_|true,|_,v|calls.push(v),
        ||preview.next().unwrap(),|_|None::<()>);
    assert_eq!(calls,[false,true,false,true]);
}

// A second launch asks the running UI to restore its settings window.
pub struct SettingsSignal(isize);
impl SettingsSignal {
    pub fn new()->Self {
        let key:Vec<u16>=r"Local\PanelTask.ShowSettings".encode_utf16().chain([0]).collect();
        Self(unsafe { CreateEventW(0,0,0,key.as_ptr()) })
    }
    pub fn request(&self) {
        if self.0!=0 { unsafe { SetEvent(self.0); } }
    }
    pub fn take(&self)->bool {
        self.0!=0 && unsafe { WaitForSingleObject(self.0,0)==0 }
    }
}
impl Drop for SettingsSignal {
    fn drop(&mut self) { if self.0!=0 { unsafe { CloseHandle(self.0); } } }
}
