// A separate instance owns the temporary change. Wait on the UI process
// and a stop event so a UI crash also restores Explorer's taskbar.
use crate::win;
use std::{io,process::{Child,Command}};

#[link(name="kernel32")]
extern "system" {
    fn CreateEventW(attrs:usize,manual:i32,initial:i32,name:*const u16)->isize;
    fn OpenEventW(access:u32,inherit:i32,name:*const u16)->isize;
    fn SetEvent(event:isize)->i32;
    fn OpenProcess(access:u32,inherit:i32,pid:u32)->isize;
    fn CloseHandle(handle:isize)->i32;
    fn WaitForMultipleObjects(count:u32,handles:*const isize,all:i32,ms:u32)->u32;
}

fn name(pid:u32)->Vec<u16> {
    format!(r"Local\PanelTask.Stop.{pid}").encode_utf16().chain([0]).collect()
}

pub fn watch(pid:u32) {
    const SYNCHRONIZE:u32=0x100000;
    unsafe {
        let parent=OpenProcess(SYNCHRONIZE,0,pid);
        let event=OpenEventW(SYNCHRONIZE,0,name(pid).as_ptr());
        if parent==0 || event==0 { return }
        let handles=[parent,event];
        let mut hidden=0;
        while WaitForMultipleObjects(2,handles.as_ptr(),0,180)==258 {
            let hwnd=win::shell();
            if win::visible(hwnd) {
                hidden=hwnd;
                win::show(hwnd,false);
            }
        }
        if hidden!=0 && hidden==win::shell() { win::show(hidden,true); }
        CloseHandle(parent);
        CloseHandle(event);
    }
}

#[derive(Default)]
pub struct Guard(Option<(Child,isize)>);
impl Guard {
    pub fn sync(&mut self,enabled:bool)->io::Result<()> {
        if let Some((child,_))=self.0.as_mut() {
            if child.try_wait()?.is_some() {
                self.stop();
                win::show(win::shell(),true);
                return Err(io::Error::other("Ошибка восстановления панели Windows"))
            }
        }
        if !enabled { self.stop(); }
        else if self.0.is_none() {
            let pid=std::process::id();
            let exe=std::env::current_exe()?;
            let event=unsafe { CreateEventW(0,1,0,name(pid).as_ptr()) };
            if event==0 { return Err(io::Error::last_os_error()) }
            match Command::new(exe).arg("--taskbar-guard").arg(pid.to_string()).spawn() {
                Ok(child)=>self.0=Some((child,event)),
                Err(e)=>{ unsafe { CloseHandle(event); } return Err(e) }
            }
        }
        Ok(())
    }
    fn stop(&mut self) {
        if let Some((mut child,event))=self.0.take() {
            unsafe { SetEvent(event); CloseHandle(event); }
            let _=child.wait();
        }
    }
}
impl Drop for Guard { fn drop(&mut self) { self.stop(); } }
