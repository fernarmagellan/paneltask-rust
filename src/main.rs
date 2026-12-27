#![windows_subsystem = "windows"]
mod config;
mod status;
mod shell;
mod bar;
mod quick;
mod glyph;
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
        Box::new(|_|Ok(Box::new(Panel::new()))))
}

struct Panel {
    settings_signal:shell::SettingsSignal, quick:quick::Quick,
    hwnd:isize, raise:bool, start:start::Start, tray_until:Option<Instant>,
    cfg:Config, open:bool, page:usize, message:String,
    icons:HashMap<PathBuf,Option<TextureHandle>>, tasks:Vec<win::Task>,
    poll:Instant, active:isize, appbar:win::AppBar,
    guard:shell::Guard, dirty:Option<Instant>, language:String,
    status:status::Status, updates:std::sync::mpsc::Receiver<status::Status>,
    blurred:Option<bool>,  quit:bool,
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
            blurred:None,quit:false }
    }

    fn refresh(&mut self) {
        self.poll=Instant::now();
        self.tasks=if self.cfg.running { win::tasks() } else { vec![] };
        let fg=win::active();
        if self.tasks.iter().any(|t|t.id==fg) { self.active=fg; }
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
        let handle=frame.window_handle().unwrap();
        let RawWindowHandle::Win32(raw)=handle.as_raw() else { return };
        self.hwnd=raw.hwnd.get();
        win::place(raw.hwnd.get(),x.clamp(left,(right-width).max(left)),bottom-height-offset,width,height);
        let actual=ctx.screen_rect().size();
        let key=Id::new("region");
        let region=(actual,c.radius,scale);
        if ctx.data(|d|d.get_temp::<(Vec2,f32,f32)>(key))!=Some(region) {
            win::round(raw.hwnd.get(),c.radius);
            ctx.data_mut(|d|d.insert_temp(key,region));
        }
        if self.blurred!=Some(c.blur) {
            let result=if c.blur { window_vibrancy::apply_blur(frame,None) }
                else { window_vibrancy::clear_blur(frame) };
            if result.is_err() { self.message="Системный блюр недоступен".into(); }
            self.blurred=Some(c.blur);
        }
    }

    fn texture(&mut self,ctx:&Context,path:&Path)->Option<TextureId> {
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
        }).as_ref().map(TextureHandle::id)
    }

    fn button(&mut self,ui:&mut Ui,path:Option<&Path>,title:&str,active:bool)->Response {
        let tex=path.and_then(|p|self.texture(ui.ctx(),p));
        let c=&self.cfg;
        let (rect,r)=ui.allocate_exact_size(Vec2::splat(c.size+12.),Sense::click());
        let hover=if c.motion {ui.ctx().animate_bool_with_time(r.id,r.hovered(),c.speed)} else {0.};
        let center=rect.center()-vec2(0.,hover*2.);
        let size=(c.size*(1.+hover*(c.zoom-1.))).min(c.size+10.);
        let p=ui.painter();
        p.rect_filled(rect,10.,Color32::from_white_alpha((hover*38.) as u8));
        if let Some(t)=tex {
            p.image(t,Rect::from_center_size(center,Vec2::splat(size)),
                Rect::from_min_max(Pos2::ZERO,pos2(1.,1.)),Color32::WHITE);
        } else if path.is_none() {
            for i in -1..=1 { p.circle_filled(center+vec2(i as f32*size*0.26,0.),size*0.075,ink(c)); }
        } else {
            let ch=title.chars().next().unwrap_or('?');
            p.text(center,Align2::CENTER_CENTER,ch,FontId::proportional(size*0.75),ink(c));
        }
        if active {
            p.rect_filled(Rect::from_center_size(rect.center_bottom()-vec2(0.,1.),vec2(15.,3.)),2.,Color32::from_rgb(c.accent[0],c.accent[1],c.accent[2]));
        }
        r.on_hover_text(title)
    }

    fn dock(&mut self,ui:&mut Ui) {
        let rect=ui.max_rect();
        let c=&self.cfg;
        let [r,g,b]=c.tint;
        ui.painter().rect_filled(rect,c.radius,Color32::from_rgba_unmultiplied(r,g,b,c.opacity));
        if c.glass {
            let p=ui.painter();
            let edge=Color32::from_rgba_unmultiplied(205,216,235,c.shine.min(90));
            p.rect_stroke(rect.shrink(0.5),c.radius,Stroke::new(1_f32,edge),StrokeKind::Inside);
        }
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
            ScrollArea::horizontal().scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui,|ui|{
                ui.horizontal_centered(|ui|{
                    for path in self.cfg.pins.clone() {
                        self.dock_item(ui,&path,None);
                    }
                    for task in self.tasks.clone() {
                        self.dock_item(ui,&task.path,Some(&task));
                    }
                    ui.add_space(padding);
                });
            });
        });
    }
}

fn ink(c:&Config)->Color32 {
    if c.tint[1]>160 {Color32::from_rgb(22,32,48)} else {Color32::WHITE}
}

impl eframe::App for Panel {
    fn clear_color(&self,_:&Visuals)->[f32;4] { [0.;4] }
    fn update(&mut self,ctx:&Context,frame:&mut eframe::Frame) {
        if self.settings_signal.take() { self.preferences(); }
        if self.tray_until.is_some_and(|end|Instant::now()>=end) || !self.cfg.replace {
            self.tray_until=None;
        }
        if self.poll.elapsed()>=Duration::from_millis(500) { self.refresh(); }
        self.quick.track_target();
        self.position(ctx,frame);
        CentralPanel::default().frame(Frame::NONE).show(ctx,|ui|self.dock(ui));
        self.bar(ctx);
        self.show_start(ctx);
        self.quick_menu(ctx);
        if self.open {
            let title="PanelTask • Настройки";
            let raise=std::mem::take(&mut self.raise);
            ctx.show_viewport_immediate(ViewportId::from_hash_of("preferences"),
                ViewportBuilder::default().with_title(title).with_active(true)
                .with_always_on_top().with_taskbar(true)
                .with_inner_size([570.,550.]).with_min_inner_size([440.,390.])
                .with_position([90.,90.]),|ctx,_|{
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
