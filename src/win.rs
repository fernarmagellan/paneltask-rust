// Small Win32 boundary. Window handles are borrowed, regions transfer on success.
use raw_window_handle::{HandleError,HasWindowHandle,RawWindowHandle,Win32WindowHandle,WindowHandle};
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
    fn GetWindowLongW(hwnd:isize,index:i32)->i32;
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
pub struct Task { pub id:isize, pub pid:u32, pub title:String, pub path:PathBuf }

unsafe extern "system" fn collect(hwnd:isize,data:isize)->i32 {
    let mut pid=0;
    GetWindowThreadProcessId(hwnd,&mut pid);
    let mut hidden=0;
    if pid==std::process::id() || IsWindowVisible(hwnd)==0 || GetWindow(hwnd,4)!=0 || GetWindowLongW(hwnd,-20)&0x80!=0 {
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
            id:hwnd,pid,title,path:String::from_utf16_lossy(&path[..len as usize]).into()
        });
    }
    1
}

pub fn tasks()->Vec<Task> {
    let mut list:Vec<Task>=vec![];
    unsafe { EnumWindows(collect,&mut list as *mut _ as isize); }
    let bar=shell();
    list.retain(|t|t.id!=bar);
    list.sort_by_key(|t| t.id);
    list
}
pub fn active()->isize { unsafe { GetForegroundWindow() } }
pub fn owned_by_us(hwnd:isize)->bool {
    let mut pid=0;
    hwnd!=0 && unsafe { GetWindowThreadProcessId(hwnd,&mut pid) }!=0 && pid==std::process::id()
}

pub fn select(task:&Task,minimize:bool) {
    unsafe {
        let mut pid=0;
        let hwnd=task.id;
        if GetWindowThreadProcessId(hwnd,&mut pid)==0 || pid==0 || pid!=task.pid { return }
        if minimize { ShowWindowAsync(hwnd,6); }
        else {
            if IsIconic(hwnd)!=0 { ShowWindowAsync(hwnd,9); }
            SetForegroundWindow(hwnd);
        }
    }
}

struct NativeWindow(std::num::NonZeroIsize);
impl HasWindowHandle for NativeWindow {
    fn window_handle(&self)->Result<WindowHandle<'_>,HandleError> {
        // Only wrapped immediately after the caller obtains the live window
        // handle of its own dock or AppBar on this UI thread.
        Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Win32(Win32WindowHandle::new(self.0))) })
    }
}

#[derive(Default)]
pub struct Backdrop {
    key:Option<(isize,bool)>,
    available:bool,
}
impl Backdrop {
    pub fn available(&self)->bool { self.available }

    pub fn sync(&mut self,hwnd:isize,enabled:bool) {
        let key=Some((hwnd,enabled));
        if self.key==key { return }
        let previous=self.key;
        self.key=key;
        self.available=false;
        let Some(handle)=std::num::NonZeroIsize::new(hwnd) else { return };
        let window=NativeWindow(handle);
        if enabled {
            self.available=window_vibrancy::apply_blur(&window,None).is_ok();
        } else if previous==Some((hwnd,true)) {
            let _=window_vibrancy::clear_blur(&window);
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

#[link(name="user32")]
extern "system" {
    fn GetSystemMetrics(index:i32)->i32;
    fn SetWindowPos(hwnd:isize,after:isize,x:i32,y:i32,w:i32,h:i32,flags:u32)->i32;
    fn GetKeyboardLayout(thread:u32)->isize;
    fn keybd_event(key:u8,scan:u8,flags:u32,extra:usize);
}
#[link(name="kernel32")]
extern "system" {
    fn CreateMutexW(attributes:usize, owner:i32, name:*const u16)->isize;
    fn GetLastError()->u32;
    fn GetLocaleInfoW(locale:u32,kind:u32,buffer:*mut u16,size:i32)->i32;
}
#[link(name="shell32")]
extern "system" {
    fn SHAppBarMessage(message:u32,data:*mut AppBarData)->usize;
    fn ShellExecuteW(hwnd:isize,op:usize,file:*const u16,args:usize,dir:usize,show:i32)->isize;
}

pub fn first_instance()->bool {
    // The process keeps the named handle until exit.
    let name=wide(OsStr::new(r"Local\PanelTask.Graphite"));
    unsafe { CreateMutexW(0,0,name.as_ptr())!=0 && GetLastError()!=183 }
}

pub fn screen()->[i32;2] {
    unsafe { [GetSystemMetrics(0),GetSystemMetrics(1)] }
}

pub fn place(hwnd:isize,x:i32,y:i32,w:i32,h:i32) {
    let mut r=Rect::default();
    unsafe {
        if GetWindowRect(hwnd,&mut r)!=0 && (r.left,r.top,r.right-r.left,r.bottom-r.top)!=(x,y,w,h) {
            SetWindowPos(hwnd,-1,x,y,w,h,0x0010 | 0x0200);
        }
    }
}

pub fn language()->String {
    unsafe {
        let thread=GetWindowThreadProcessId(active(),std::ptr::null_mut());
        let lang=GetKeyboardLayout(thread) as u32 & 0xffff;
        let mut name=[0;12];
        let n=GetLocaleInfoW(lang,0x59,name.as_mut_ptr(),12);
        if n>1 { String::from_utf16_lossy(&name[..n as usize-1]).to_uppercase() }
        else { "—".into() }
    }
}

pub fn settings(uri:&'static str) {
    unsafe { ShellExecuteW(0,0,wide(OsStr::new(uri)).as_ptr(),0,0,1); }
}

pub fn shortcut(key:u8) {
    unsafe {
        keybd_event(0x5b,0,0,0);
        if key!=0 { keybd_event(key,0,0,0); keybd_event(key,0,2,0); }
        keybd_event(0x5b,0,2,0);
    }
}

pub fn visible(hwnd:isize)->bool { hwnd!=0 && unsafe { IsWindowVisible(hwnd)!=0 } }
pub fn show(hwnd:isize,visible:bool) {
    if hwnd!=0 { unsafe { ShowWindowAsync(hwnd,if visible {8} else {0}); } }
}

#[repr(C)]
struct AppBarData {
    size:u32, hwnd:isize, callback:u32, edge:u32, rect:Rect, param:isize
}
pub const BAR_TITLE:&str="PanelTask · System";
#[derive(Default)]
pub struct AppBar {
    hwnd:isize, explorer:isize, dimensions:[i32;2], clip:Option<(i32,i32,f32,f32)>, y:i32, registered:bool
}
impl AppBar {
    fn data(&self)->AppBarData {
        AppBarData { size:std::mem::size_of::<AppBarData>() as u32, hwnd:self.hwnd,
            callback:0x8001, edge:1, rect:Rect{left:0,top:0,right:self.dimensions[0],bottom:self.dimensions[1]},param:0 }
    }
    pub fn remove(&mut self) {
        if self.registered { unsafe { SHAppBarMessage(1,&mut self.data()); } }
        self.registered=false;
        *self=Self::default();
    }
    pub fn handle(&self)->isize { self.hwnd }
    pub fn focused(&self)->bool { self.hwnd!=0 && active()==self.hwnd }
    pub fn bottom(&self)->i32 { self.y+self.dimensions[1] }
    pub fn sync(&mut self,width:i32,bar_height:i32,inset:i32,top:i32,radius:f32,scale:f32) {
        let height=bar_height+top;
        unsafe {
            let id=FindWindowW(std::ptr::null(),wide(OsStr::new(BAR_TITLE)).as_ptr());
            let mut pid=0;
            GetWindowThreadProcessId(id,&mut pid);
            if id==0 || pid!=std::process::id() { return }
            let explorer=shell();
            if self.hwnd!=id || self.explorer!=explorer {
                self.remove();
                self.hwnd=id;
                self.explorer=explorer;
                self.registered=SHAppBarMessage(0,&mut self.data())!=0;
            }
            if self.dimensions!=[width,height] {
                self.dimensions=[width,height];
                let mut data=self.data();
                if self.registered && SHAppBarMessage(2,&mut data)!=0 {
                    data.rect.bottom=data.rect.top+height;
                    SHAppBarMessage(3,&mut data);
                    self.y=data.rect.top;
                }
            }
            let w=width-2*inset;
            place(id,inset,self.y+top,w,bar_height);
            let clip=(w,bar_height,radius,scale);
            if self.clip!=Some(clip) && round(id,radius) { self.clip=Some(clip); }
        }
    }
}
impl Drop for AppBar {
    fn drop(&mut self) {
        if self.registered { unsafe { SHAppBarMessage(1,&mut self.data()); } }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[link(name="user32")]
    extern "system" {
        fn CreateWindowExW(ex:u32,class:*const u16,title:*const u16,style:u32,
            x:i32,y:i32,w:i32,h:i32,parent:isize,menu:isize,instance:isize,param:usize)->isize;
        fn GetWindowRgn(hwnd:isize,region:isize)->i32;
        fn DestroyWindow(hwnd:isize)->i32;
    }
    #[link(name="gdi32")]
    extern "system" { fn PtInRegion(region:isize,x:i32,y:i32)->i32; }

    #[test]
    fn native_dock_resizes_and_clips_corners() {
        // Never target Explorer in CI. Use a hidden, borderless Win32 window.
        unsafe {
            let class=wide(OsStr::new("STATIC"));
            let hwnd=CreateWindowExW(0,class.as_ptr(),std::ptr::null(),0x80000000,
                0,0,90,50,0,0,0,0);
            assert_ne!(hwnd,0);
            place(hwnd,32,90,420,64);
            let mut rect=Rect::default();
            assert_ne!(GetWindowRect(hwnd,&mut rect),0);
            assert_eq!((rect.left,rect.top,rect.right,rect.bottom),(32,90,452,154));
            let region=CreateRoundRectRgn(0,0,1,1,1,1);
            assert!(round(hwnd,20.));
            assert!(GetWindowRgn(hwnd,region)>0);
            assert_eq!(PtInRegion(region,0,0),0);
            assert_ne!(PtInRegion(region,210,32),0);
            assert!(round(hwnd,0.));
            assert_eq!(GetWindowRgn(hwnd,region),0);
            DeleteObject(region);
            DestroyWindow(hwnd);
        }
    }
}

#[link(name="user32")]
extern "system" {
    fn SetPropW(hwnd:isize,key:*const u16,value:isize)->i32;
    fn RemovePropW(hwnd:isize,key:*const u16)->isize;
    fn CreatePopupMenu()->isize;
    fn DestroyMenu(menu:isize)->i32;
    fn AppendMenuW(menu:isize,flags:u32,id:usize,text:*const u16)->i32;
    fn TrackPopupMenuEx(menu:isize,flags:u32,x:i32,y:i32,owner:isize,params:usize)->i32;
    fn GetCursorPos(point:*mut [i32;2])->i32;
    fn PostMessageW(hwnd:isize,msg:u32,w:usize,l:isize)->i32;
    fn FindWindowExW(parent:isize,after:isize,class:*const u16,title:*const u16)->isize;
    fn GetWindowRgn(hwnd:isize,region:isize)->i32;
}
#[link(name="gdi32")]
extern "system" {
    fn CreateRectRgn(left:i32,top:i32,right:i32,bottom:i32)->isize;
    fn EqualRgn(first:isize,second:isize)->i32;
}

pub fn popup(owner:isize,items:&[String])->Option<usize> {
    unsafe {
        let menu=CreatePopupMenu();
        if menu==0 { return None }
        for (i,item) in items.iter().enumerate() {
            let label=wide(OsStr::new(&item.replace('&',"&&")));
            AppendMenuW(menu,if item.is_empty() {0x800} else {0},i+1,label.as_ptr());
        }
        let mut at=[0;2];
        GetCursorPos(&mut at);
        SetForegroundWindow(owner);
        // Return the chosen command directly, without sending WM_COMMAND.
        let choice=TrackPopupMenuEx(menu,0x100|0x80|2,at[0],at[1],owner,0);
        PostMessageW(owner,0,0,0);
        DestroyMenu(menu);
        (choice as usize).checked_sub(1)
    }
}

pub fn request_close(task:&Task)->bool {
    unsafe {
        let mut pid=0;
        GetWindowThreadProcessId(task.id,&mut pid);
        pid==task.pid && pid!=0 && PostMessageW(task.id,0x0010,0,0)!=0
    }
}

pub fn launch(path:&std::path::Path)->bool {
    unsafe { ShellExecuteW(0,0,wide(path.as_os_str()).as_ptr(),0,0,1)>32 }
}

pub fn focus_title(title:&str) {
    focus_popup(title,None);
}

pub fn focus_popup(title:&str,radius:Option<f32>) {
    unsafe {
        let hwnd=FindWindowW(std::ptr::null(),wide(OsStr::new(title)).as_ptr());
        let mut pid=0;
        GetWindowThreadProcessId(hwnd,&mut pid);
        if hwnd!=0 && pid==std::process::id() {
            if let Some(radius)=radius { round(hwnd,radius); }
            if IsIconic(hwnd)!=0 { ShowWindowAsync(hwnd,9); }
            SetForegroundWindow(hwnd);
        }
    }
}

// Owned by the guard process. Temporarily expose the real notification area
// so Explorer continues to handle app-specific clicks, menus and overflow.
fn clip_marker()->Vec<u16> { wide(OsStr::new("PanelTask.RuntimeTray")) }

pub fn recover_shell() {
    let hwnd=shell();
    if hwnd!=0 {
        unsafe {
            if RemovePropW(hwnd,clip_marker().as_ptr())!=0 { SetWindowRgn(hwnd,0,1); }
        }
        show(hwnd,true);
    }
}

pub struct TrayClip { hwnd:isize, expected:isize }
impl TrayClip {
    pub fn install(hwnd:isize)->Option<Self> {
        unsafe {
            let child=FindWindowExW(hwnd,0,wide(OsStr::new("TrayNotifyWnd")).as_ptr(),std::ptr::null());
            let mut bar=Rect::default();
            let mut tray=Rect::default();
            if child==0 || GetWindowRect(hwnd,&mut bar)==0 || GetWindowRect(child,&mut tray)==0 {
                return None
            }
            let x=tray.left-bar.left;
            let w=bar.right-bar.left;
            let h=bar.bottom-bar.top;
            if x<=w/2 || x>=w-32 || h<=0 || tray.right<=tray.left { return None }
            let expected=CreateRectRgn(x,0,w,h);
            if expected==0 { return None }
            // Leave another shell customizer's existing region untouched.
            let previous=CreateRectRgn(0,0,0,0);
            if previous==0 || GetWindowRgn(hwnd,previous)!=0 {
                DeleteObject(previous);
                DeleteObject(expected);
                return None
            }
            DeleteObject(previous);
            let region=CreateRectRgn(x,0,w,h);
            if region==0 || SetPropW(hwnd,clip_marker().as_ptr(),1)==0 || SetWindowRgn(hwnd,region,1)==0 {
                RemovePropW(hwnd,clip_marker().as_ptr());
                DeleteObject(region);
                DeleteObject(expected);
                return None
            }
            Some(Self{hwnd,expected})
        }
    }
}
impl Drop for TrayClip {
    fn drop(&mut self) {
        unsafe {
            let current=CreateRectRgn(0,0,0,0);
            if shell()==self.hwnd && current!=0 && GetWindowRgn(self.hwnd,current)>0
                && EqualRgn(current,self.expected)!=0 {
                SetWindowRgn(self.hwnd,0,1);
            }
            if shell()==self.hwnd { RemovePropW(self.hwnd,clip_marker().as_ptr()); }
            DeleteObject(current);
            DeleteObject(self.expected);
        }
    }
}

#[cfg(test)]
mod close_tests {
    use super::*;
    #[link(name="user32")]
    extern "system" {
        fn CreateWindowExW(ex:u32,class:*const u16,title:*const u16,style:u32,
            x:i32,y:i32,w:i32,h:i32,parent:isize,menu:isize,instance:isize,param:usize)->isize;
        fn DestroyWindow(hwnd:isize)->i32;
        fn PeekMessageW(msg:*mut usize,hwnd:isize,first:u32,last:u32,remove:u32)->i32;
    }

    #[test]
    fn close_posts_wm_close_only_to_matched_process() {
        unsafe {
            let class=wide(OsStr::new("STATIC"));
            let hwnd=CreateWindowExW(0,class.as_ptr(),std::ptr::null(),0x80000000,
                0,0,90,50,0,0,0,0);
            assert_ne!(hwnd,0);
            let mut task=Task { id:hwnd,pid:0,title:String::new(),path:PathBuf::new() };
            let mut msg=[0usize;12];
            assert!(!request_close(&task));
            assert_eq!(PeekMessageW(msg.as_mut_ptr(),hwnd,16,16,1),0);
            task.pid=std::process::id();
            assert!(request_close(&task));
            assert_ne!(PeekMessageW(msg.as_mut_ptr(),hwnd,16,16,1),0);
            DestroyWindow(hwnd);
        }
    }
}

#[link(name="user32")]
extern "system" {
    fn GetKeyboardLayoutList(count:i32,list:*mut isize)->i32;
}

#[link(name="kernel32")]
extern "system" { fn SetThreadExecutionState(state:u32)->u32; }

pub fn keep_awake(on:bool)->bool {
    unsafe { SetThreadExecutionState(if on {0x80000003} else {0x80000000})!=0 }
}

pub fn foreground_app()->Option<(isize,u32)> {
    let hwnd=active();
    let mut pid=0;
    unsafe { GetWindowThreadProcessId(hwnd,&mut pid); }
    (pid!=0 && pid!=std::process::id()).then_some((hwnd,pid))
}

pub fn layouts()->Vec<(isize,String)> {
    let mut list=[0isize;64];
    unsafe {
        let count=GetKeyboardLayoutList(64,list.as_mut_ptr()).clamp(0,64);
        list[..count as usize].iter().map(|&h|{
            let mut text=[0;128];
            let n=GetLocaleInfoW(h as u32 & 0xffff,2,text.as_mut_ptr(),128);
            let name=if n>1 { String::from_utf16_lossy(&text[..n as usize-1]) }
                else { format!("{:04X}",h & 0xffff) };
            (h,name)
        }).collect()
    }
}

pub fn choose_layout((hwnd,original):(isize,u32),layout:isize)->bool {
    let mut pid=0;
    unsafe {
        GetWindowThreadProcessId(hwnd,&mut pid);
        if pid==0 || pid!=original { return false }
        SetForegroundWindow(hwnd);
        PostMessageW(hwnd,0x0050,0,layout)!=0
    }
}
