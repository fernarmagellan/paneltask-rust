// Small Win32 boundary. Window handles are borrowed, regions transfer on success.
use std::{ffi::OsStr, os::windows::ffi::OsStrExt, path::PathBuf};

#[repr(C)]
#[derive(Default)]
struct Rect { left: i32, top: i32, right: i32, bottom: i32 }

#[link(name="user32")]
extern "system" {
    fn SystemParametersInfoW(action:u32, param:u32, data:*mut Rect, flags:u32)->i32;
    fn FindWindowW(class:*const u16, title:*const u16)->isize;
    fn GetWindowRect(hwnd:isize, rect:*mut Rect)->i32;
    fn SetWindowRgn(hwnd:isize, region:isize, redraw:i32)->i32;
    fn GetDpiForWindow(hwnd:isize)->u32;
    fn EnumWindows(callback:unsafe extern "system" fn(isize,isize)->i32, data:isize)->i32;
    fn GetWindowTextW(hwnd:isize, text:*mut u16, size:i32)->i32;
    fn GetWindowThreadProcessId(hwnd:isize, pid:*mut u32)->u32;
    fn GetWindow(hwnd:isize, cmd:u32)->isize;
    fn IsWindowVisible(hwnd:isize)->i32;
    fn IsIconic(hwnd:isize)->i32;
    fn ShowWindowAsync(hwnd:isize, cmd:i32)->i32;
    fn SetForegroundWindow(hwnd:isize)->i32;
    fn GetForegroundWindow()->isize;
    fn DestroyIcon(icon:isize)->i32;
    fn DrawIconEx(dc:isize,x:i32,y:i32,icon:isize,w:i32,h:i32,step:u32,brush:isize,flags:u32)->i32;
}
#[link(name="gdi32")]
extern "system" {
    fn CreateRoundRectRgn(x:i32,y:i32,r:i32,b:i32,w:i32,h:i32)->isize;
    fn DeleteObject(obj:isize)->i32;
    fn CreateCompatibleDC(dc:isize)->isize;
    fn DeleteDC(dc:isize)->i32;
    fn CreateDIBSection(dc:isize,info:*const u32,usage:u32,bits:*mut *mut u8,section:isize,offset:u32)->isize;
    fn SelectObject(dc:isize,obj:isize)->isize;
    fn GdiFlush()->i32;
}
#[link(name="kernel32")]
extern "system" {
    fn OpenProcess(access:u32, inherit:i32, pid:u32)->isize;
    fn QueryFullProcessImageNameW(process:isize,flags:u32,path:*mut u16,len:*mut u32)->i32;
    fn CloseHandle(handle:isize)->i32;
}
#[link(name="shell32")]
extern "system" {
    fn ExtractIconExW(path:*const u16,index:i32,large:*mut isize,small:*mut isize,count:u32)->u32;
}
#[link(name="dwmapi")]
extern "system" {
    fn DwmGetWindowAttribute(hwnd:isize,attr:u32,value:*mut u32,size:u32)->i32;
}

fn wide(s:&OsStr)->Vec<u16> { s.encode_wide().chain([0]).collect() }

pub fn work_area()->[i32;4] {
    let mut r=Rect::default();
    if unsafe { SystemParametersInfoW(48,0,&mut r,0) } == 0 { return [0,0,1024,720] }
    [r.left,r.top,r.right,r.bottom]
}

pub fn shell()->isize {
    unsafe { FindWindowW(wide(OsStr::new("Shell_TrayWnd")).as_ptr(),std::ptr::null()) }
}

pub fn round(hwnd:isize, radius:f32)->bool {
    unsafe {
        if hwnd==0 { return false }
        if radius<=0.0 { return SetWindowRgn(hwnd,0,1)!=0 }
        let mut rect=Rect::default();
        if GetWindowRect(hwnd,&mut rect)==0 { return false }
        let w=rect.right-rect.left;
        let h=rect.bottom-rect.top;
        let d=((radius*GetDpiForWindow(hwnd) as f32/48.0) as i32).min(w).min(h);
        let region=CreateRoundRectRgn(0,0,w+1,h+1,d,d);
        if region==0 { return false }
        if SetWindowRgn(hwnd,region,1)==0 { DeleteObject(region); return false }
        true
    }
}

#[derive(Clone)]
pub struct Task { pub id:isize, pub title:String, pub path:PathBuf }

unsafe extern "system" fn collect(hwnd:isize,data:isize)->i32 {
    let mut pid=0;
    GetWindowThreadProcessId(hwnd,&mut pid);
    let mut hidden=0;
    if pid==std::process::id() || IsWindowVisible(hwnd)==0 || GetWindow(hwnd,4)!=0 {
        return 1
    }
    DwmGetWindowAttribute(hwnd,14,&mut hidden,4);
    let mut title=[0;512];
    let n=GetWindowTextW(hwnd,title.as_mut_ptr(),512);
    if n<=0 || hidden!=0 { return 1 }
    let title=String::from_utf16_lossy(&title[..n as usize]);
    if title=="Program Manager" { return 1 }
    let mut path=[0;1024];
    let mut len=1024;
    let process=OpenProcess(0x1000,0,pid);
    if process==0 { return 1 }
    let ok=QueryFullProcessImageNameW(process,0,path.as_mut_ptr(),&mut len);
    CloseHandle(process);
    if ok!=0 {
        (*(data as *mut Vec<Task>)).push(Task {
            id:hwnd,title,path:String::from_utf16_lossy(&path[..len as usize]).into()
        });
    }
    1
}

pub fn tasks()->Vec<Task> {
    let mut list:Vec<Task>=vec![];
    unsafe { EnumWindows(collect,&mut list as *mut _ as isize); }
    list.sort_by_key(|t| t.id);
    list
}
pub fn active()->isize { unsafe { GetForegroundWindow() } }
pub fn select(hwnd:isize,minimize:bool) {
    unsafe {
        if minimize { ShowWindowAsync(hwnd,6); }
        else {
            if IsIconic(hwnd)!=0 { ShowWindowAsync(hwnd,9); }
            SetForegroundWindow(hwnd);
        }
    }
}

pub fn icon(path:&std::path::Path)->Option<eframe::egui::ColorImage> {
    unsafe {
        let mut icon=0;
        ExtractIconExW(wide(path.as_os_str()).as_ptr(),0,&mut icon,std::ptr::null_mut(),1);
        if icon==0 { return None }
        let dc=CreateCompatibleDC(0);
        let info=[40u32,32,(-32i32) as u32,0x200001,0,0,0,0,0,0,0];
        let mut bits=std::ptr::null_mut();
        let bmp=CreateDIBSection(dc,info.as_ptr(),0,&mut bits,0,0);
        let mut result=None;
        if dc!=0 && bmp!=0 && !bits.is_null() {
            let old=SelectObject(dc,bmp);
            bits.write_bytes(0,4096);
            if DrawIconEx(dc,0,0,icon,32,32,0,0,3)!=0 {
                GdiFlush();
                let rgba=std::slice::from_raw_parts_mut(bits,4096);
                for px in rgba.chunks_exact_mut(4) { px.swap(0,2); }
                if rgba.chunks_exact(4).any(|p|p[3]!=0) {
                    result=Some(eframe::egui::ColorImage::from_rgba_premultiplied([32,32],rgba));
                }
            }
            SelectObject(dc,old);
        }
        DeleteDC(dc);
        DeleteObject(bmp);
        DestroyIcon(icon);
        result
    }
}
