use super::*;
use chrono::{Datelike,Local,NaiveDate,Months};
use glyph::Icon;
use std::{collections::VecDeque,sync::mpsc::Receiver};

const TITLE:&str="PanelTask · Действия";
const WIDTH:f32=332.;

#[derive(Default)]
pub struct Quick {
    pub menu:Option<Icon>, anchor:f32, opening:bool, focused:bool,
    target:Option<(isize,u32)>, month:Option<NaiveDate>, awake:bool,
    history:VecDeque<[f32;2]>, notice:String,
    radio:Option<(bool,bool,Receiver<bool>)>,
}

impl Quick {
    pub fn close(&mut self) { self.menu=None; }
    pub fn track_target(&mut self) {
        if let Some(target)=win::foreground_app() { self.target=Some(target); }
    }
    pub fn toggle(&mut self,item:Icon,x:f32) {
        if self.menu==Some(item) { self.close(); return }
        self.menu=Some(item);
        self.anchor=x;
        self.notice.clear();
        self.month=None;
        self.opening=true;
        self.focused=false;
    }
    pub fn record(&mut self,s:&status::Status) {
        let number=|text:&str|text.split_whitespace().last()?.trim_end_matches('%').parse::<f32>().ok();
        if let (Some(cpu),Some(mem))=(number(&s.cpu),number(&s.memory)) {
            if self.history.len()>=40 { self.history.pop_front(); }
            self.history.push_back([cpu,mem]);
        }
    }
}

fn heading(icon:Icon)->&'static str {
    use Icon::*;
    match icon {
        Audio|Muted=>"Громкость",Network=>"Сеть и Wi-Fi",Bluetooth=>"Bluetooth",
        Power=>"Питание",Clock=>"Календарь",Language=>"Раскладка",Cpu|Ram=>"Нагрузка",
        Tray=>"Системный трей",_=>"Быстрые действия"
    }
}
fn row(ui:&mut Ui,text:&str)->bool {
    ui.add_sized([ui.available_width(),32.],Button::new(text).corner_radius(8.)).clicked()
}

fn shift_month(date:NaiveDate,forward:bool)->NaiveDate {
    let first=date.with_day(1).unwrap();
    if forward {first.checked_add_months(Months::new(1))} else {first.checked_sub_months(Months::new(1))}
        .unwrap_or(first)
}

fn calendar(ui:&mut Ui,month:&mut Option<NaiveDate>,accent:Color32,accent_ink:Color32) {
    let today=Local::now().date_naive();
    let first=month.unwrap_or(today).with_day(1).unwrap();
    let months=["Январь","Февраль","Март","Апрель","Май","Июнь","Июль","Август","Сентябрь","Октябрь","Ноябрь","Декабрь"];
    ui.horizontal(|ui|{
        if ui.button(" ◀ ").clicked() { *month=Some(shift_month(first,false)); }
        ui.add_sized([(ui.available_width()-43.).clamp(30.,205.),25.],Label::new(RichText::new(format!("{}  {}",months[first.month0() as usize],first.year())).strong()));
        if ui.button(" ▶ ").clicked() { *month=Some(shift_month(first,true)); }
    });
    let (rect,_)=ui.allocate_exact_size(vec2(ui.available_width(),172.),Sense::hover());
    let width=rect.width()/7.;
    let offset=first.weekday().num_days_from_monday() as usize;
    for (i,name) in ["Пн","Вт","Ср","Чт","Пт","Сб","Вс"].iter().enumerate() {
        let point=rect.min+vec2((i as f32+0.5)*width,10.);
        ui.painter().text(point,Align2::CENTER_CENTER,*name,FontId::proportional(12.),ui.visuals().weak_text_color());
    }
    for d in 1..=31 {
        let Some(date)=first.with_day(d) else { break };
        let i=offset+d as usize-1;
        let point=rect.min+vec2((i%7) as f32*width+width/2.,34.+(i/7) as f32*25.);
        if date==today { ui.painter().circle_filled(point,12.,accent); }
        let color=if date==today {accent_ink} else {ui.visuals().text_color()};
        ui.painter().text(point,Align2::CENTER_CENTER,d.to_string(),FontId::proportional(13.),color);
    }
    if row(ui,"Сегодня") { *month=None; }
}

impl Panel {
    fn quick_audio(&mut self,ui:&mut Ui) {
        if let Some((mut level,mute))=self.status.volume {
            ui.label(if mute {"Звук отключён"} else {"Устройство вывода по умолчанию"});
            ui.spacing_mut().slider_width=224.;
            let moved=ui.add(Slider::new(&mut level,0.0..=100.).integer().suffix("%")).changed();
            let toggle=row(ui,if mute {"Включить звук"} else {"Выключить звук"});
            if moved || toggle {
                let muted=if toggle {!mute} else {false};
                if status::set_audio(moved.then_some(level),Some(muted)).is_ok() {
                    self.status.volume=Some((level,muted));
                    self.quick.notice.clear();
                } else { self.quick.notice="Устройство вывода недоступно".into(); }
            }
        } else {
            ui.label("Нет доступного устройства вывода");
            if row(ui,"Проверить снова") { self.status.volume=status::volume(); }
        }
    }

    fn quick_radio(&mut self,ui:&mut Ui,wifi:bool) {
        let enabled=if wifi {self.status.wifi} else {self.status.bluetooth};
        let name=if wifi {"Wi-Fi"} else {"Bluetooth"};
        if wifi {
            ui.label(&self.status.network);
            if !self.status.profile.is_empty() { ui.strong(&self.status.profile); }
        }
        if let Some(on)=enabled {
            let label=format!("{} {name}",if on {"Выключить"} else {"Включить"});
            ui.add_enabled_ui(self.quick.radio.is_none(),|ui|{
                if row(ui,&label) {
                    self.quick.radio=Some((wifi,!on,status::set_radio(wifi,!on)));
                    self.quick.notice="Ожидание ответа Windows…".into();
                }
            });
        } else { ui.weak(format!("{name} недоступен")); }
        if wifi && row(ui,"Доступные сети") {
            self.quick.close();
            if !win::launch(Path::new("ms-availablenetworks:")) { win::shortcut(b'A'); }
        }
        if !wifi && row(ui,"Подключить устройство") {
            self.quick.close();
            let dir=std::env::var_os("SystemRoot").unwrap_or_else(||r"C:\Windows".into());
            if !win::launch(&PathBuf::from(dir).join("System32/DevicePairingWizard.exe")) { win::shortcut(b'A'); }
        }
        if row(ui,"Быстрые действия Windows") { self.quick.close(); win::shortcut(b'A'); }
    }

    fn quick_usage(&mut self,ui:&mut Ui,accent:Color32) {
        for (i,label) in [&self.status.cpu,&self.status.memory].into_iter().enumerate() {
            ui.horizontal(|ui|{
                ui.strong(label);
                if i==1 { ui.weak(&self.status.memory_gb); }
            });
            let (rect,_)=ui.allocate_exact_size(vec2(ui.available_width(),52.),Sense::hover());
            let p=ui.painter();
            p.rect_filled(rect,8.,Color32::from_black_alpha(32));
            let color=if i==0 {accent} else {Color32::from_rgb(78,183,172)};
            let step=(rect.width()-12.)/40.;
            for (index,sample) in self.quick.history.iter().rev().enumerate() {
                let x=rect.right()-8.-index as f32*step;
                let bottom=pos2(x,rect.bottom()-5.);
                let h=(sample[i].clamp(0.,100.)*0.42).max(2.);
                p.line_segment([bottom,bottom-vec2(0.,h)],Stroke::new(step*0.65,color));
            }
        }
        if row(ui,"Диспетчер задач") {
            self.quick.close();
            let _=std::process::Command::new("taskmgr.exe").spawn();
        }
    }

    fn quick_body(&mut self,ui:&mut Ui,icon:Icon,accent:Color32) {
        use Icon::*;
        match icon {
            Audio|Muted=>self.quick_audio(ui),
            Network|Bluetooth=>self.quick_radio(ui,icon==Network),
            Clock=>{
                calendar(ui,&mut self.quick.month,glass::accent(&self.cfg),glass::on_accent(&self.cfg));
                if ui.checkbox(&mut self.cfg.seconds,"Показывать секунды").changed() {
                    self.dirty=Some(Instant::now());
                }
                if row(ui,"Уведомления") { self.quick.close(); win::shortcut(b'N'); }
            }
            Cpu|Ram=>self.quick_usage(ui,accent),
            Power=>{
                ui.heading(&self.status.power);
                ui.label(&self.status.remaining);
                let mut on=self.quick.awake;
                if ui.checkbox(&mut on,"Не выключать экран до выхода").changed() {
                    if win::keep_awake(on) { self.quick.awake=on; }
                    else { self.quick.notice="Windows отклонила запрос".into(); }
                }
                ui.weak("При работе от батареи это увеличивает расход заряда.");
            }
            Language=>{
                for (id,label) in win::layouts() {
                    if row(ui,&label) {
                        if self.quick.target.is_some_and(|target|win::choose_layout(target,id)) { self.quick.close(); }
                        else { self.quick.notice="Выберите окно или нажмите Win + пробел".into(); }
                    }
                }
                if row(ui,"Следующая раскладка") { self.quick.close(); win::shortcut(0x20); }
            }
            _=>{
                let mut items=vec![Audio,Network,Bluetooth,Language,Clock,Cpu];
                if !self.status.power.is_empty() { items.push(Power); }
                for item in items {
                    if row(ui,heading(item)) { self.quick.toggle(item,self.quick.anchor); }
                }
                if row(ui,heading(Tray)) { self.quick.close(); self.toggle_tray(); }
            }
        }
    }

    pub fn quick_menu(&mut self,ctx:&Context) {
        use Icon::*;
        if let Some((wifi,on,rx))=&self.quick.radio {
            let result=match rx.try_recv() {
                Ok(ok)=>Some(ok),
                Err(std::sync::mpsc::TryRecvError::Disconnected)=>Some(false),
                Err(_)=>None
            };
            if let Some(ok)=result {
                if ok {
                    if *wifi { self.status.wifi=Some(*on); } else { self.status.bluetooth=Some(*on); }
                    self.quick.notice.clear();
                } else { self.quick.notice="Windows не разрешила переключение".into(); }
                self.quick.radio=None;
            }
        }
        let Some(item)=self.quick.menu else { return };
        if self.start.visible { self.quick.close(); return }
        let opening=std::mem::take(&mut self.quick.opening);
        let title=format!("{TITLE} · {}",item as u8);
        let scale=ctx.pixels_per_point();
        let work=win::work_area().map(|n|n as f32/scale);
        let x=self.quick.anchor-WIDTH/2.;
        let y=self.appbar.bottom() as f32/scale+7.;
        let height:f32=match item {
            Clock=>393.,Cpu|Ram=>263.,Audio=>195.,Network=>258.,Bluetooth=>219.,
            Power=>212.,Language=>256.,_=>if self.status.power.is_empty() {345.} else {384.}
        };
        let [left,top,right,bottom]=work;
        let padded=if right-left>=32. && bottom-top>=32. {[left+6.,top+6.,right-6.,bottom-6.]} else {work};
        let h=height.min((padded[3]-y).max(120.));
        let (size,pos)=popup_bounds(padded,vec2(WIDTH,h),pos2(x,y));
        let accent=glass::readable_accent(&self.cfg);
        ctx.show_viewport_immediate(ViewportId::from_hash_of(("quick",item as u8)),
            ViewportBuilder::default().with_title(&title).with_decorations(false)
                .with_resizable(false).with_always_on_top().with_taskbar(false).with_active(true).with_transparent(true)
                .with_inner_size(size).with_position(pos),|ctx,_|{
                if opening { ctx.send_viewport_cmd(ViewportCommand::Focus); }
                let focused=ctx.input(|i|i.focused);
                if ctx.input(|i|i.key_pressed(Key::Escape)||i.viewport().close_requested()) ||
                   (self.quick.focused && !focused && !self.appbar.focused() && self.quick.radio.is_none()) {
                    self.quick.close();
                    return
                }
                self.quick.focused|=focused;
                CentralPanel::default().frame(Frame::NONE.inner_margin(14)).show(ctx,|ui|{
                    glass::paint(ui.painter(),ui.max_rect().expand(14.),&self.cfg,14.,glass::Surface::Popup,false,self.reflection.as_ref());
                    glass::visuals(ui,&self.cfg);
                    ui.spacing_mut().item_spacing=vec2(7.,7.);
                    ui.horizontal(|ui|{
                        let (rect,_)=ui.allocate_exact_size(Vec2::splat(22.),Sense::hover());
                        glyph::draw(ui.painter(),rect.center(),item,accent);
                        ui.label(RichText::new(heading(item)).size(17.).strong());
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                            if ui.button(" × ").clicked() { self.quick.close(); }
                        });
                    });
                    ui.separator();
                    ScrollArea::vertical().show(ui,|ui|{
                        if !self.quick.notice.is_empty() { ui.colored_label(accent,&self.quick.notice); }
                        self.quick_body(ui,item,accent);
                    });
                });
            });
        if opening { win::focus_popup(&title,Some(14.)); }
    }
}

#[test]
fn calendar_steps_across_new_year_and_leap_day() {
    let date=|y,m,d|NaiveDate::from_ymd_opt(y,m,d).unwrap();
    assert_eq!(shift_month(date(2024,2,29),true),date(2024,3,1));
    assert_eq!(shift_month(date(2025,1,31),false),date(2024,12,1));
}
