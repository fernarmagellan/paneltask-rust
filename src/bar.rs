use super::*;
use chrono::Local;
use glyph::Icon;

#[derive(Clone,Copy)]
struct Geometry {
    margin:i32, top:i32, width:i32, height:i32
}
fn geometry(screen:i32,scale:f32,c:&Config)->Geometry {
    let px=|v:f32|(v*scale).round() as i32;
    let margin=px(c.bar_inset.clamp(0.,72.)).min(screen/6);
    Geometry{margin,top:px(c.bar_top.clamp(0.,40.)),width:screen-2*margin,
        height:px(c.bar_height.clamp(32.,54.))}
}

struct Chip {
    icon:Icon, label:String, hint:String, menu:Icon, active:bool,
}
impl Chip {
    fn new(icon:Icon,label:&str,hint:&str)->Self {
        Self { icon,label:label.into(),hint:hint.into(),menu:icon,active:false }
    }
    fn width(&self,ui:&Ui)->f32 {
        if self.label.is_empty() {32.} else {
            40.+ui.painter().layout_no_wrap(self.label.clone(),FontId::proportional(13.),Color32::WHITE).size().x.ceil()
        }
    }
    fn paint(&self,ui:&mut Ui,rect:Rect,c:&Config,selected:Option<Icon>)->bool {
        let id=ui.id().with(("chip",self.menu as u8));
        let r=ui.interact(rect,id,Sense::click());
        r.widget_info(||WidgetInfo::labeled(WidgetType::Button,true,&self.hint));
        let anim=if c.motion { ui.ctx().animate_bool_with_time(id,r.hovered(),0.12) }
            else if r.hovered() {1.} else {0.};
        let open=selected==Some(self.menu);
        let on=self.active || open;
        let [ar,ag,ab]=c.accent;
        let accent=Color32::from_rgb(ar,ag,ab);
        let fg=ink(c);
        let alpha=|col:Color32,a:u8|Color32::from_rgba_unmultiplied(col.r(),col.g(),col.b(),a);
        let fill=if open {alpha(accent,66)} else if on {alpha(accent,27)} else {alpha(fg,(14.+anim*23.) as u8)};
        let p=ui.painter();
        let rect=rect.shrink(if r.is_pointer_button_down_on(){1.}else{0.});
        let radius=(rect.height()/2.).min(9.);
        p.rect_filled(rect,radius,fill);
        if on || anim>0. {
            p.rect_stroke(rect,radius,Stroke::new(1_f32,alpha(accent,if on {140} else {(anim*65.) as u8})),StrokeKind::Inside);
        }
        if r.has_focus() {
            p.rect_stroke(rect,radius,Stroke::new(1.4_f32,glass::readable_accent(c)),StrokeKind::Inside);
        }
        let point=if self.label.is_empty(){rect.center()} else {rect.left_center()+vec2(17.,0.)};
        let color=if on || matches!(self.icon,Icon::Settings|Icon::Start|Icon::Clock) {glass::readable_accent(c)}
            else if matches!(self.icon,Icon::Muted) {alpha(fg,128)} else {alpha(fg,215)};
        glyph::draw(p,point,self.icon,color);
        if !self.label.is_empty() {
            p.text(rect.left_center()+vec2(31.,0.),Align2::LEFT_CENTER,&self.label,FontId::proportional(13.),fg);
        }
        r.on_hover_text(&self.hint).clicked()
    }
}

impl Panel {
    fn chips(&self,ui:&Ui)->(Vec<Chip>,Option<Chip>,Vec<Chip>) {
        use Icon::*;
        let c=&self.cfg;
        let s=&self.status;
        let mut left=vec![Chip::new(Start,"","Пуск"),Chip::new(Search,"Поиск","Найти приложение")];
        left[0].active=self.start.visible;
        if c.resources {
            left.push(Chip::new(Cpu,&s.cpu,"Нагрузка на процессор"));
            left.push(Chip::new(Ram,&s.memory,"Оперативная память"));
        }
        let now=Local::now();
        let mut text=vec![];
        if c.date { text.push(now.format("%d.%m.%Y").to_string()); }
        if c.clock { text.push(now.format(if c.seconds {"%H:%M:%S"} else {"%H:%M"}).to_string()); }
        let mut middle=(!text.is_empty()).then(||Chip::new(Clock,&text.join("    "),"Календарь"));
        let mut right=vec![Chip::new(Settings,"","Настройки PanelTask"),Chip::new(Quick,"","Быстрые действия"),
            Chip::new(Tray,"","Системный трей")];
        right[0].active=self.open;
        right[2].active=self.tray_until.is_some();
        if c.battery && !s.power.is_empty() { right.push(Chip::new(Power,&s.power,"Питание")); }
        if c.audio {
            let (value,mute)=s.volume.unwrap_or_default();
            let label=if mute { "Выкл".into() } else if s.volume.is_some() {format!("{value:.0}%")} else {"—".into()};
            let mut audio=Chip::new(if mute {Muted} else {Audio},&label,"Громкость");
            audio.menu=Audio;
            right.push(audio);
        }
        if c.bluetooth {
            right.push(Chip::new(Bluetooth,"",match s.bluetooth {
                Some(true)=>"Bluetooth включён",Some(false)=>"Bluetooth выключен",None=>"Bluetooth недоступен"
            }));
            right.last_mut().unwrap().active=s.bluetooth==Some(true);
        }
        if c.network { right.push(Chip::new(Network,&s.network,"Сеть и Wi-Fi")); }
        if c.language { right.push(Chip::new(Language,&self.language,"Раскладка")); }
        let limit=ui.max_rect().width()/2.-10.;
        let fits=|side:&[Chip],mid:&Option<Chip>| {
            side.iter().map(|v|v.width(ui)+5.).sum::<f32>()+
                mid.as_ref().map_or(0.,|v|v.width(ui)/2.)<=limit
        };
        for item in [Network,Language,Power,Audio,Search,Ram,Cpu] {
            let side=if matches!(item,Search|Ram|Cpu) {&mut left} else {&mut right};
            if !fits(side,&middle) {
                if let Some(v)=side.iter_mut().find(|v|v.menu==item) {
                    if !v.label.is_empty() { v.hint.push_str(&format!(" · {}",v.label)); }
                    v.label.clear();
                }
            }
        }
        if !fits(&right,&middle) || !fits(&left,&middle) {
            if let Some(m)=&mut middle {
                m.label=now.format(if c.clock {"%H:%M"} else {"%d.%m"}).to_string();
            }
        }
        // The quick menu also contains the controls omitted on small screens.
        for side in [&mut left,&mut right] {
            while side.len()>2 && !fits(side,&middle) { side.pop(); }
        }
        if !fits(&right,&middle) { middle=None; }
        (left,middle,right)
    }

    fn positions(&self,ui:&Ui)->Vec<(Chip,Rect)> {
        let area=ui.max_rect();
        let (left,middle,right)=self.chips(ui);
        let h=(area.height()-10.).clamp(22.,34.);
        let mut positions=vec![];
        for (side,dir,mut x) in [(left,1.,area.left()+7.),(right,-1.,area.right()-7.)] {
            for chip in side {
                let width=chip.width(ui);
                positions.push((chip,x+dir*width/2.,width));
                x+=dir*(width+5.);
            }
        }
        if let Some(chip)=middle {
            let width=chip.width(ui);
            positions.push((chip,area.center().x,width));
        }
        positions.into_iter().map(|(chip,x,width)|
            (chip,Rect::from_center_size(pos2(x,area.center().y),vec2(width,h)))).collect()
    }

    fn paint_bar(&self,ui:&mut Ui)->Option<(Icon,f32)> {
        let mut chosen=None;
        for (chip,rect) in self.positions(ui) {
            if chip.paint(ui,rect,&self.cfg,self.quick.menu) { chosen=Some((chip.menu,rect.center().x)); }
        }
        chosen
    }

    pub fn bar(&mut self,ctx:&Context) {
        if !self.cfg.bar {
            self.appbar.remove();
            self.bar_blur.sync(0,false);
            self.quick.close();
            return
        }
        let screen=win::screen()[0];
        let scale=ctx.pixels_per_point();
        let g=geometry(screen,scale,&self.cfg);
        let blurred=self.bar_blur.available();
        let mut pressed=None;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("system-bar"),ViewportBuilder::default()
            .with_title(win::BAR_TITLE).with_decorations(false).with_transparent(true)
            .with_always_on_top().with_taskbar(false).with_resizable(false)
            .with_active(false).with_position([g.margin as f32/scale,g.top as f32/scale])
            .with_inner_size([g.width as f32/scale,g.height as f32/scale]),|ctx,_|{
                CentralPanel::default().frame(Frame::NONE).show(ctx,|ui|{
                    glass::paint(ui.painter(),ui.max_rect(),&self.cfg,self.cfg.bar_radius,glass::Surface::Bar,blurred,self.reflection.as_ref());
                    pressed=self.paint_bar(ui);
                });
            });
        self.appbar.sync(screen,g.height,g.margin,g.top,self.cfg.bar_radius,scale);
        self.bar_blur.sync(self.appbar.handle(),self.cfg.blur);
        if let Some((item,x))=pressed { self.press_chip(item,x+g.margin as f32/scale); }
    }

    fn press_chip(&mut self,item:Icon,x:f32) {
            if !matches!(item,Icon::Start|Icon::Search) { self.start.visible=false; }
            match item {
                Icon::Start|Icon::Search=>{ self.quick.close(); self.start.toggle(); }
                Icon::Settings=>self.preferences(),
                Icon::Tray=>{ self.quick.close(); self.toggle_tray(); }
                _=>self.quick.toggle(item,x),
            }
    }
}

#[test]
fn floating_bounds_scale_with_dpi() {
    let c=Config::default();
    for scale in [1.,1.25,1.5,2.] {
        let g=geometry(1920,scale,&c);
        assert_eq!(g.width+2*g.margin,1920);
        assert_eq!(g.top,(9.*scale).round() as i32);
        assert_eq!(g.height,(40.*scale).round() as i32);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_panel()->Panel {
        let mut panel=Panel::new();
        panel.cfg=Config::default();
        panel.open=false;
        panel.status.network="Без интернета".into();
        panel.status.volume=Some((100.,false));
        panel.status.memory="RAM 100%".into();
        panel.status.cpu="CPU 100%".into();
        panel.language="RU".into();
        panel.status.power="АКБ 100%".into();
        panel.cfg.seconds=true;
        panel
    }

    #[test]
    fn narrow_bars_keep_controls_separate() {
        let panel=sample_panel();
        let ctx=Context::default();
        for w in [320.,480.,640.,800.,1024.,1366.,1920.] {
            let screen=Rect::from_min_size(Pos2::ZERO,vec2(w,34.));
            let _=ctx.run(RawInput{screen_rect:Some(screen),..Default::default()},|ctx|{
                CentralPanel::default().frame(Frame::NONE).show(ctx,|ui|{
                    let chips=panel.positions(ui);
                    for item in [Icon::Settings,Icon::Quick,Icon::Start,Icon::Clock] {
                        assert!(chips.iter().any(|(c,_)|c.menu==item));
                    }
                    for (i,(_,a)) in chips.iter().enumerate() {
                        assert!(screen.contains_rect(*a));
                        assert!(chips[..i].iter().all(|(_,b)|!a.intersects(*b)));
                    }
                });
            });
        }
    }

    #[test]
    fn widgets_open_popovers_and_only_gear_opens_settings() {
        let mut p=sample_panel();
        for icon in [Icon::Audio,Icon::Network,Icon::Bluetooth,Icon::Language,
            Icon::Power,Icon::Cpu,Icon::Ram,Icon::Clock,Icon::Quick] {
            p.press_chip(icon,275.);
            assert_eq!(p.quick.menu,Some(icon));
            assert!(!p.open);
            p.press_chip(icon,275.);
            assert_eq!(p.quick.menu,None);
        }
        p.press_chip(Icon::Audio,250.);
        p.press_chip(Icon::Settings,300.);
        assert!(p.open && p.raise && p.quick.menu.is_none());
    }
}
