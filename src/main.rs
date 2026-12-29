#![windows_subsystem = "windows"]
mod config;
mod status;
mod shell;
mod bar;
mod quick;
mod glyph;
mod glass;
mod start;
mod actions;
mod win;
mod settings;

use config::Config;
use eframe::egui::*;
use raw_window_handle::{HasWindowHandle,RawWindowHandle};
use std::{collections::HashMap,path::{Path,PathBuf},time::{Duration,Instant}};

fn main()->eframe::Result<()> {
    let mut args=std::env::args().skip(1);
    match args.next().as_deref() {
        Some("--taskbar-guard")=>{
            if let Some(pid)=args.next().and_then(|s|s.parse().ok()) { shell::watch(pid); }
            return Ok(())
        }
        Some("--restore")=>{ win::recover_shell(); return Ok(()) }
        _=>()
    }
    if !win::first_instance() {
        shell::SettingsSignal::new().request();
        return Ok(())
    }
    let _apartment=status::UiApartment::new();
    let viewport=ViewportBuilder::default().with_title("PanelTask")
        .with_decorations(false).with_transparent(true).with_resizable(false)
        .with_always_on_top().with_taskbar(false).with_inner_size([320.,64.]);
    eframe::run_native("PanelTask",eframe::NativeOptions{viewport,..Default::default()},
        Box::new(|cc|{
            let mut panel=Panel::new();
            panel.reflection=cc.gl.as_deref().and_then(glass::GlReflection::new);
            Ok(Box::new(panel))
        }))
}

struct Panel {
    settings_signal:shell::SettingsSignal, quick:quick::Quick,
    hwnd:isize, raise:bool, start:start::Start, tray_until:Option<Instant>,
    cfg:Config, open:bool, page:usize, message:String,
    icons:HashMap<PathBuf,Option<TextureHandle>>, tasks:Vec<win::Task>,
    poll:Instant, active:isize, appbar:win::AppBar,
    guard:shell::Guard, dirty:Option<Instant>, language:String,
    status:status::Status, updates:std::sync::mpsc::Receiver<status::Status>,
    dock_blur:win::Backdrop, bar_blur:win::Backdrop,
    reflection:Option<std::sync::Arc<glass::GlReflection>>, quit:bool,
}

impl Panel {
    fn new()->Self {
        let (cfg,message)=match Config::load() {
            Ok(c)=>(c,String::new()),
            Err(e)=>(Config::default(),format!("Ошибка чтения настроек: {e}"))
        };
        Self { quick:quick::Quick::default(),settings_signal:shell::SettingsSignal::new(),hwnd:0,raise:false,start:start::Start::default(),tray_until:None,
            cfg,open:!message.is_empty(),page:0,message,icons:HashMap::new(),
            tasks:vec![],poll:Instant::now()-Duration::from_secs(1),active:0,
            appbar:win::AppBar::default(),guard:shell::Guard::default(),dirty:None,
            status:status::Status::default(),updates:status::start(),language:String::new(),
            dock_blur:win::Backdrop::default(),bar_blur:win::Backdrop::default(),reflection:None,quit:false }
    }

    fn refresh(&mut self) {
        self.poll=Instant::now();
        self.tasks=if self.cfg.running { win::tasks() } else { vec![] };
        self.language=win::language();
        if let Ok(status)=self.updates.try_recv() {
            self.quick.record(&status);
            self.status=status;
        }
        if self.icons.len()>256 { self.icons.clear(); }
    }

    fn position(&mut self,ctx:&Context,frame:&eframe::Frame) {
        let c=&self.cfg;
        let scale=ctx.pixels_per_point();
        let [width_px,height_px]=win::screen();
        let [left,_,right,bottom]=if c.replace && self.tray_until.is_none() { [0,0,width_px,height_px] } else { win::work_area() };
        let count=(c.pins.len()+self.tasks.len()+1) as f32;
        let width=((count*(c.size+12.+c.gap)-c.gap+2.*c.padding)*scale).ceil() as i32;
        let width=width.clamp(1,(right-left).max(1));
        let height=((c.size+2.*c.padding+12.)*scale).round() as i32;
        let offset=(c.offset*scale).round() as i32;
        let x=match c.align {0=>left+offset,2=>right-width-offset,_=>(left+right-width)/2};
        let Ok(handle)=frame.window_handle() else { return };
        let RawWindowHandle::Win32(raw)=handle.as_raw() else { return };
        self.hwnd=raw.hwnd.get();
        win::place(raw.hwnd.get(),x.clamp(left,(right-width).max(left)),bottom-height-offset,width,height);
        let actual=ctx.screen_rect().size();
        let key=Id::new("region");
        let region=(self.hwnd,actual,c.radius,scale);
        if ctx.data(|d|d.get_temp::<(isize,Vec2,f32,f32)>(key))!=Some(region)
                && win::round(self.hwnd,c.radius) {
            ctx.data_mut(|d|d.insert_temp(key,region));
        }
        self.dock_blur.sync(self.hwnd,c.blur);
    }

    fn texture(&mut self,ctx:&Context,path:&Path)->Option<(TextureId,[usize;2])> {
        let source=self.cfg.icons.get(path).map(PathBuf::as_path).unwrap_or(path);
        self.icons.entry(source.to_owned()).or_insert_with(|| {
            let img=if source.extension().is_some_and(|s|s.eq_ignore_ascii_case("exe")) {
                win::icon(source)
            } else {
                image::open(source).ok().map(|im|{
                    let im=im.thumbnail(128,128).into_rgba8();
                    ColorImage::from_rgba_unmultiplied([im.width() as usize,im.height() as usize],&im)
                })
            }?;
            Some(ctx.load_texture("app",img,TextureOptions::LINEAR))
        }).as_ref().map(|texture|(texture.id(),texture.size()))
    }

    fn button(&mut self,ui:&mut Ui,path:Option<&Path>,title:&str,active:bool)->Response {
        let tex=path.and_then(|p|self.texture(ui.ctx(),p));
        let c=&self.cfg;
        let (rect,r)=ui.allocate_exact_size(Vec2::splat(c.size+12.),Sense::click());
        r.widget_info(||WidgetInfo::labeled(WidgetType::Button,true,title));
        let hover=if c.motion {ui.ctx().animate_bool_with_time(r.id,r.hovered(),c.speed)}
            else if r.hovered() {1.} else {0.};
        let motion=if c.motion {hover} else {0.};
        let pressed=r.is_pointer_button_down_on();
        let center=rect.center()+vec2(0.,if pressed {1.} else {-motion*2.});
        let size=(c.size*(1.+motion*(c.zoom-1.))).min(rect.width()-8.);
        let p=ui.painter();
        let fg=ink(c);
        let tone=Color32::from_rgba_unmultiplied(fg.r(),fg.g(),fg.b(),
            if pressed {46} else if active {18+(hover*22.) as u8} else {(hover*32.) as u8});
        p.rect_filled(rect.shrink(1.),10.,tone);
        if r.has_focus() {
            p.rect_stroke(rect.shrink(1.),10.,Stroke::new(1_f32,glass::readable_accent(c)),StrokeKind::Inside);
        }
        if let Some((t,source_size))=tex {
            p.image(t,fit_icon(center,size,source_size),
                Rect::from_min_max(Pos2::ZERO,pos2(1.,1.)),Color32::WHITE);
        } else if path.is_none() {
            for i in -1..=1 { p.circle_filled(center+vec2(i as f32*size*0.26,0.),size*0.075,ink(c)); }
        } else {
            let ch=title.chars().next().unwrap_or('?');
            p.text(center,Align2::CENTER_CENTER,ch,FontId::proportional(size*0.75),ink(c));
        }
        if active {
            p.rect_filled(Rect::from_center_size(rect.center_bottom()-vec2(0.,2.5),vec2(15.,3.)),2.,Color32::from_rgb(c.accent[0],c.accent[1],c.accent[2]));
        }
        r.on_hover_text(title)
    }

    fn dock(&mut self,ui:&mut Ui) {
        let rect=ui.max_rect();
        let c=&self.cfg;
        glass::paint(ui.painter(),rect,c,c.radius,glass::Surface::Dock,self.dock_blur.available(),self.reflection.as_ref());
        glass::visuals(ui,c);
        let padding=c.padding;
        ui.spacing_mut().item_spacing.x=c.gap;
        ui.horizontal_centered(|ui|{
            ui.add_space(padding);
            let menu=self.button(ui,None,"Настройки · правая кнопка открывает меню",false);
            if menu.secondary_clicked() || (menu.clicked() && ui.input(|i|i.modifiers.ctrl)) {
                self.dock_menu();
            } else if menu.clicked() {
                self.preferences();
            }
            ScrollArea::horizontal().id_salt("dock-items").scroll_bar_visibility(scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
                .show(ui,|ui|{
                ui.horizontal_centered(|ui|{
                    for path in self.cfg.pins.clone() {
                        ui.push_id(("pin",&path),|ui|self.dock_item(ui,&path,None));
                    }
                    for task in self.tasks.clone() {
                        ui.push_id(("task",task.id,task.pid),|ui|self.dock_item(ui,&task.path,Some(&task)));
                    }
                    ui.add_space(padding);
                });
            });
        });
    }
}

fn ink(c:&Config)->Color32 { glass::foreground(c.tint) }

fn fit_icon(center:Pos2,side:f32,[width,height]:[usize;2])->Rect {
    let [w,h]=[width.max(1) as f32,height.max(1) as f32];
    Rect::from_center_size(center,vec2(w,h)*(side/w.max(h)))
}

fn tracked_window(old:isize, foreground:isize, own_focus:bool, tasks:&[win::Task])->isize {
    let candidate=if own_focus {old} else {foreground};
    if tasks.iter().any(|task|task.id==candidate) {candidate} else {0}
}

fn popup_bounds(work:[f32;4],preferred:Vec2,origin:Pos2)->(Vec2,Pos2) {
    let [l,t,r,b]=work;
    let size=preferred.min(vec2((r-l).max(1.),(b-t).max(1.))).max(Vec2::splat(1.));
    let pos=pos2(origin.x.clamp(l,(r-size.x).max(l)),origin.y.clamp(t,(b-size.y).max(t)));
    (size,pos)
}

impl eframe::App for Panel {
    fn on_exit(&mut self,gl:Option<&eframe::glow::Context>) {
        if let (Some(gl),Some(shader))=(gl,self.reflection.take()) { shader.destroy(gl); }
    }
    fn clear_color(&self,_:&Visuals)->[f32;4] { [0.;4] }
    fn update(&mut self,ctx:&Context,frame:&mut eframe::Frame) {
        if self.settings_signal.take() { self.preferences(); }
        if self.tray_until.is_some_and(|end|Instant::now()>=end) || !self.cfg.replace {
            self.tray_until=None;
        }
        if self.poll.elapsed()>=Duration::from_millis(500) { self.refresh(); }
        let foreground=win::active();
        self.active=tracked_window(self.active,foreground,win::owned_by_us(foreground),&self.tasks);
        self.quick.track_target();
        self.position(ctx,frame);
        CentralPanel::default().frame(Frame::NONE).show(ctx,|ui|self.dock(ui));
        self.bar(ctx);
        self.show_start(ctx);
        self.quick_menu(ctx);
        if self.open {
            let title="PanelTask • Настройки";
            let raise=std::mem::take(&mut self.raise);
            let work=win::work_area().map(|n|n as f32/ctx.pixels_per_point());
            let (size,pos)=popup_bounds(work,vec2(570.,550.),pos2(work[0]+90.,work[1]+90.));
            ctx.show_viewport_immediate(ViewportId::from_hash_of("preferences"),
                ViewportBuilder::default().with_title(title).with_active(true)
                .with_always_on_top().with_taskbar(true)
                .with_inner_size(size).with_min_inner_size(size.min(vec2(440.,390.)))
                .with_position(pos),|ctx,_|{
                    if raise {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                    }
                    let before=self.cfg.clone();
                    self.settings(ctx);
                    if self.cfg!=before {
                        self.dirty=Some(Instant::now());
                        self.message="Применено".into();
                        self.poll=Instant::now()-Duration::from_secs(1);
                        ctx.request_repaint_of(ViewportId::ROOT);
                    }
                    if ctx.input(|i|i.viewport().close_requested() || i.key_pressed(Key::Escape)) { self.open=false; }
                });
            if raise { win::focus_title(title); }
        }
        if self.dirty.is_some_and(|at|at.elapsed()>=Duration::from_millis(350)) || self.quit && self.dirty.is_some() {
            self.persist();
        }
        if let Err(e)=self.guard.sync(self.cfg.replace && !self.quit,self.tray_until.is_some()) {
            self.cfg.replace=false;
            self.message=e.to_string();
            self.preferences();
        }
        if self.quit { ctx.send_viewport_cmd(ViewportCommand::Close); }
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}
impl Drop for Panel {
    fn drop(&mut self) {
        if self.dirty.is_some() { self.persist(); }
    }
}

#[cfg(test)]
mod interaction_tests {
    use super::*;

    #[test]
    fn active_task_only_survives_our_own_focus_and_a_live_window() {
        let task=win::Task{id:12,pid:3,title:"App".into(),path:PathBuf::from("app.exe")};
        let tasks=[task];
        assert_eq!(tracked_window(0,12,false,&tasks),12);
        assert_eq!(tracked_window(12,99,true,&tasks),12);
        assert_eq!(tracked_window(12,99,false,&tasks),0);
        assert_eq!(tracked_window(12,99,true,&[]),0);
    }

    #[test]
    fn fitted_icons_and_popovers_remain_in_bounds() {
        let rect=fit_icon(pos2(10.,10.),32.,[96,48]);
        assert_eq!(rect.size(),vec2(32.,16.));
        assert_eq!(rect.center(),pos2(10.,10.));
        let (size,pos)=popup_bounds([0.,0.,290.,270.],vec2(332.,393.),pos2(270.,110.));
        assert_eq!(size,vec2(290.,270.));
        assert_eq!(pos,pos2(0.,0.));
    }

    #[test]
    fn dock_button_opens_preferences_and_requests_focus() {
        let ctx=Context::default();
        let mut panel=Panel::new();
        panel.cfg=Config::default();
        panel.cfg.pins.clear();
        panel.open=false;
        let at=pos2(26.,26.);
        let mut frame=|events| {
            let input=RawInput {
                screen_rect:Some(Rect::from_min_size(Pos2::ZERO,vec2(220.,52.))),
                events,..Default::default()
            };
            let _=ctx.run(input,|ctx|{
                CentralPanel::default().frame(Frame::NONE).show(ctx,|ui|panel.dock(ui));
            });
        };
        frame(vec![Event::PointerMoved(at)]);
        for pressed in [true,false] {
            frame(vec![Event::PointerButton{ pos:at,button:PointerButton::Primary,
                pressed,modifiers:Modifiers::default() }]);
        }
        assert!(panel.open && panel.raise);
    }
}
