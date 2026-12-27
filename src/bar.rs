use super::*;
use chrono::Local;

fn chip(ui:&mut Ui,text:&str,hint:&str,color:Color32)->bool {
    ui.add(Button::new(RichText::new(text).size(13.).color(color))
        .frame(false).min_size(vec2(22.,24.))).on_hover_text(hint).clicked()
}

impl Panel {
    pub fn bar(&mut self,ctx:&Context) {
        if !self.cfg.bar {
            self.appbar.remove();
            return
        }
        let width=win::screen()[0];
        let scale=ctx.pixels_per_point();
        let height=self.cfg.bar_height;
        let (mut start_clicked,mut settings_clicked,mut tray_clicked)=(false,false,false);
        let id=ViewportId::from_hash_of("system-bar");
        ctx.show_viewport_immediate(id,ViewportBuilder::default()
            .with_title(win::BAR_TITLE).with_decorations(false)
            .with_always_on_top().with_taskbar(false).with_resizable(false)
            .with_active(false).with_position([0.,0.]).with_inner_size([width as f32/scale,height]),
            |ctx,_|{
                let c=&self.cfg;
                let [r,g,b]=c.tint;
                let [ar,ag,ab]=c.accent;
                let accent=Color32::from_rgb(ar,ag,ab);
                let fg=ink(c);
                let s=&self.status;
                CentralPanel::default().frame(Frame::NONE.fill(Color32::from_rgb(r,g,b))).show(ctx,|ui|{
                    let area=ui.max_rect().shrink2(vec2(8.,0.));
                    let w=area.width();
                    let compact=w<1050.;
                    let now=Local::now();
                    let mut center=String::new();
                    if c.date {
                        center.push_str(&now.format(if compact {"%d.%m"} else {"%d.%m.%Y"}).to_string());
                    }
                    if c.clock {
                        if c.date { center.push_str("    "); }
                        center.push_str(&now.format(if c.seconds {"%H:%M:%S"} else {"%H:%M"}).to_string());
                    }
                    let span=if center.is_empty() {0.} else {center.chars().count() as f32*7.8+18.};
                    let mid=if w<800. {area.left()+110.+span/2.} else {area.center().x};
                    let mut left=area;
                    left.max.x=mid-span/2.;
                    let mut right=area;
                    right.min.x=mid+span/2.;
                    ui.spacing_mut().item_spacing.x=if compact {2.} else {7.};
                    ui.scope_builder(UiBuilder::new().max_rect(left).layout(Layout::left_to_right(Align::Center)),|ui|{
                        let (rect,start)=ui.allocate_exact_size(vec2(27.,24.),Sense::click());
                        for x in [-1.,1.] {
                            for y in [-1.,1.] {
                                ui.painter().rect_filled(Rect::from_center_size(rect.center()+vec2(x*4.,y*4.),Vec2::splat(6.5)),1.,accent);
                            }
                        }
                        start_clicked=start.on_hover_text("Пуск PanelTask").clicked();
                        if chip(ui,"Поиск","Поиск приложений",fg) { start_clicked=true; }
                        if w>=800. && c.resources {
                            for label in [&s.cpu,&s.memory] {
                                if !label.is_empty() && chip(ui,label,"Диспетчер задач",fg) {
                                    let _=std::process::Command::new("taskmgr.exe").spawn();
                                }
                            }
                        }
                    });
                    if !center.is_empty() {
                        let rect=Rect::from_center_size(pos2(mid,area.center().y),vec2(span,24.));
                        if ui.put(rect,Button::new(RichText::new(center).size(14.).color(fg).strong()).frame(false))
                            .on_hover_text("Календарь и уведомления").clicked() { win::shortcut(b'N'); }
                    }
                    ui.scope_builder(UiBuilder::new().max_rect(right).layout(Layout::right_to_left(Align::Center)),|ui|{
                        settings_clicked=chip(ui,"•••","Настройки PanelTask",accent);
                        let preview=self.tray_until.is_some();
                        tray_clicked=chip(ui,if preview {"Скрыть"} else {"Трей"},
                            "Область уведомлений Windows",if preview {accent} else {fg});
                        if chip(ui,"+","Быстрые параметры",fg) { win::shortcut(b'A'); }
                        if c.battery && !s.power.is_empty() && chip(ui,&s.power,"Питание",fg) {
                            win::settings("ms-settings:powersleep");
                        }
                        if c.audio && chip(ui,if compact {"Звук"} else {&s.audio},&s.audio,fg) {
                            win::settings("ms-settings:sound");
                        }
                        if c.bluetooth && chip(ui,&s.bluetooth,"Bluetooth и устройства",fg) {
                            win::settings("ms-settings:bluetooth");
                        }
                        if c.network && chip(ui,&s.network,"Сеть и Интернет",fg) {
                            win::settings("ms-settings:network-status");
                        }
                        if c.language && ui.available_width()>36. && chip(ui,&self.language,"Переключить раскладку",fg) {
                            win::shortcut(0x20);
                        }
                    });
                });
                if ctx.input(|i|i.viewport().close_requested()) { settings_clicked=true; }
            });
        if start_clicked { self.start.toggle(); }
        if settings_clicked { self.preferences(); }
        if tray_clicked { self.toggle_tray(); }
        self.appbar.sync(width,(height*scale).round() as i32);
    }
}
