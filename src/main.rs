#![windows_subsystem = "windows"]
mod config;
mod win;
mod settings;

use config::Config;
use eframe::egui::*;
use raw_window_handle::{HasWindowHandle,RawWindowHandle};
use std::{collections::HashMap,path::{Path,PathBuf},time::{Duration,Instant}};

fn main()->eframe::Result<()> {
    let viewport=ViewportBuilder::default().with_title("PanelTask")
        .with_decorations(false).with_transparent(true).with_resizable(false)
        .with_always_on_top().with_taskbar(false).with_inner_size([320.,64.]);
    eframe::run_native("PanelTask",eframe::NativeOptions{viewport,..Default::default()},
        Box::new(|_|Ok(Box::new(Panel::new()))))
}

struct Panel {
    cfg:Config, open:bool, page:usize, message:String,
    icons:HashMap<PathBuf,Option<TextureHandle>>, tasks:Vec<win::Task>,
    poll:Instant, active:isize, layout:Option<(Pos2,Vec2,f32,f32)>,
    blurred:Option<bool>, shell:isize, applied:f32, quit:bool,
}

impl Panel {
    fn new()->Self {
        let (cfg,message)=match Config::load() {
            Ok(c)=>(c,String::new()),
            Err(e)=>(Config::default(),format!("Ошибка чтения настроек: {e}"))
        };
        Self { cfg,open:!message.is_empty(),page:0,message,icons:HashMap::new(),
            tasks:vec![],poll:Instant::now()-Duration::from_secs(1),active:0,
            layout:None,blurred:None,shell:0,applied:0.,quit:false }
    }

    fn refresh(&mut self) {
        self.poll=Instant::now();
        self.tasks=if self.cfg.running { win::tasks() } else { vec![] };
        let fg=win::active();
        if self.tasks.iter().any(|t|t.id==fg) { self.active=fg; }
        let shell=win::shell();
        if self.applied!=self.cfg.shell_radius || self.shell!=shell {
            if self.cfg.shell_radius==0. && self.applied==0. ||
                win::round(shell,self.cfg.shell_radius) {
                self.applied=self.cfg.shell_radius;
                self.shell=shell;
            } else { self.message="Windows отклонила изменение панели задач".into(); }
        }
        if self.icons.len()>256 { self.icons.clear(); }
    }

    fn position(&mut self,ctx:&Context,frame:&eframe::Frame) {
        let c=&self.cfg;
        let [left,top,right,bottom]=win::work_area().map(|v|v as f32/ctx.pixels_per_point());
        let count=(c.pins.len()+self.tasks.len()+1) as f32;
        let width=(count*(c.size+12.+c.gap)+2.*c.padding+if c.clock {60.} else {0.})
            .min(right-left);
        let height=c.size+2.*c.padding+12.;
        let x=match c.align {0=>left+c.offset,2=>right-width-c.offset,_=>(left+right-width)/2.};
        let pos=pos2(x.clamp(left,(right-width).max(left)),if c.top {top+c.offset} else {bottom-height-c.offset});
        let size=vec2(width,height);
        let layout=(pos,size,c.radius,ctx.pixels_per_point());
        let handle=frame.window_handle().unwrap();
        let RawWindowHandle::Win32(raw)=handle.as_raw() else { return };
        if self.layout!=Some(layout) {
            ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos));
            self.layout=Some(layout);
            ctx.request_repaint();
        }
        let actual=ctx.screen_rect().size();
        let key=Id::new("region");
        let region=(actual,c.radius,ctx.pixels_per_point());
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

    fn button(&mut self,ui:&mut Ui,path:Option<&Path>,title:&str,active:bool)->bool {
        let tex=path.and_then(|p|self.texture(ui.ctx(),p));
        let c=&self.cfg;
        let (rect,r)=ui.allocate_exact_size(Vec2::splat(c.size+12.),Sense::click());
        let hover=if c.motion {ui.ctx().animate_bool_with_time(r.id,r.hovered(),c.speed)}
            else if r.hovered() {1.} else {0.};
        let center=rect.center()-vec2(0.,hover*2.);
        let size=c.size*(1.+hover*(c.zoom-1.));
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
        r.on_hover_text(title).clicked()
    }

    fn dock(&mut self,ui:&mut Ui) {
        let rect=ui.max_rect();
        let c=&self.cfg;
        let [r,g,b]=c.tint;
        ui.painter().rect_filled(rect,c.radius,Color32::from_rgba_unmultiplied(r,g,b,c.opacity));
        if c.glass {
            let p=ui.painter();
            let light=Color32::from_white_alpha(c.shine);
            p.rect_stroke(rect.shrink(0.7),c.radius,Stroke::new(1.3_f32,light),StrokeKind::Inside);
            let cursor=ui.ctx().pointer_hover_pos().unwrap_or(rect.center());
            for i in 1..=16 {
                p.circle_filled(pos2(cursor.x,rect.top()-10.),i as f32*7.,Color32::from_white_alpha(c.shine/22));
            }
            let inset=c.radius.min(rect.height()/2.)+4.;
            p.line_segment([rect.left_top()+vec2(inset,2.),rect.right_top()+vec2(-inset,2.)],Stroke::new(1_f32,light));
        }
        let padding=c.padding;
        ui.spacing_mut().item_spacing.x=c.gap;
        ui.horizontal_centered(|ui|{
            ui.add_space(padding);
            if self.button(ui,None,"Настройки PanelTask",false) { self.open=true; }
            if self.cfg.clock {
                ui.label(RichText::new(chrono::Local::now().format("%H:%M").to_string()).color(ink(&self.cfg)).size(16.));
            }
            ScrollArea::horizontal().scroll_bar_visibility(scroll_area::ScrollBarVisibility::AlwaysHidden)
                .show(ui,|ui|{
                ui.horizontal_centered(|ui|{
                    for path in self.cfg.pins.clone() {
                        let title=path.file_stem().unwrap_or_default().to_string_lossy();
                        if self.button(ui,Some(&path),&title,false) {
                            if let Err(e)=std::process::Command::new(&path).spawn() {
                                self.message=format!("{title}: {e}"); self.open=true;
                            }
                        }
                    }
                    for task in self.tasks.clone() {
                        let active=self.active==task.id;
                        if self.button(ui,Some(&task.path),&task.title,active) {
                            win::select(task.id,active);
                            self.active=if active {0} else {task.id};
                        }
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
        if self.poll.elapsed()>=Duration::from_millis(500) { self.refresh(); }
        self.position(ctx,frame);
        CentralPanel::default().frame(Frame::NONE).show(ctx,|ui|self.dock(ui));
        if self.open {
            ctx.show_viewport_immediate(ViewportId::from_hash_of("preferences"),
                ViewportBuilder::default().with_title("PanelTask • Настройки")
                .with_inner_size([540.,530.]).with_min_inner_size([420.,370.])
                .with_position([90.,90.]),|ctx,_|{
                    self.settings(ctx);
                    if ctx.input(|i|i.viewport().close_requested()) { self.open=false; }
                });
        }
        if self.quit { ctx.send_viewport_cmd(ViewportCommand::Close); }
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}
impl Drop for Panel {
    fn drop(&mut self) {
        if self.applied>0. && self.shell==win::shell() { win::round(self.shell,0.); }
    }
}
