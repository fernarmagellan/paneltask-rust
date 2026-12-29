use super::*;

const TITLE:&str="PanelTask · Пуск";

#[derive(Default)]
pub struct Start {
    pub visible:bool, focus:bool, had_focus:bool,
    query:String, apps:Vec<PathBuf>, results:Option<std::sync::mpsc::Receiver<Vec<PathBuf>>>,
}

fn title(p:&Path)->String {
    p.file_stem().unwrap_or_default().to_string_lossy().into_owned()
}

fn scan(dir:&Path,depth:usize,out:&mut Vec<PathBuf>) {
    if depth==0 { return }
    let Ok(entries)=std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let Ok(kind)=entry.file_type() else { continue };
        let path=entry.path();
        if kind.is_dir() { scan(&path,depth-1,out); }
        else if kind.is_file() && path.extension().is_some_and(|ext|ext.eq_ignore_ascii_case("lnk")) {
            out.push(path);
        }
    }
}

impl Start {
    pub fn toggle(&mut self) {
        self.visible=!self.visible;
        if !self.visible { return }
        self.focus=true;
        self.had_focus=false;
        self.query.clear();
        if self.results.is_some() { return }
        let (tx,rx)=std::sync::mpsc::channel();
        self.results=Some(rx);
        std::thread::spawn(move ||{
            let mut apps=vec![];
            for folder in ["APPDATA","ProgramData"] {
                if let Some(base)=std::env::var_os(folder) {
                    scan(&PathBuf::from(base).join("Microsoft/Windows/Start Menu/Programs"),8,&mut apps);
                }
            }
            apps.sort_by_cached_key(|p|title(p).to_lowercase());
            apps.dedup();
            let _=tx.send(apps);
        });
    }
}

fn matches_query(path:&Path,q:&str)->bool {
    title(path).to_lowercase().contains(&q.trim().to_lowercase())
}

impl Panel {
    pub fn show_start(&mut self,ctx:&Context) {
        if !self.start.visible { return }
        if let Some(rx)=&self.start.results {
            match rx.try_recv() {
                Ok(apps)=>{ self.start.apps=apps; self.start.results=None; }
                Err(std::sync::mpsc::TryRecvError::Disconnected)=>self.start.results=None,
                Err(_)=>()
            }
        }
        let [l,t,r,b]=win::work_area().map(|n|n as f32/ctx.pixels_per_point());
        let top=t.max(if self.cfg.bar { self.cfg.bar_height+self.cfg.bar_top } else {0.})+8.;
        let (size,pos)=popup_bounds([l,t,r,b],
            vec2((r-l-24.).clamp(180.,480.),(b-top-20.).clamp(180.,540.)),pos2(l+12.,top));
        let opening=self.start.focus;
        let mut selected=None;
        let mut context_path=None;
        let mut prefs=false;
        let mut tray=false;
        let mut system=false;
        ctx.show_viewport_immediate(ViewportId::from_hash_of("launcher"),
            ViewportBuilder::default().with_title(TITLE).with_position(pos)
                .with_inner_size(size).with_active(true).with_taskbar(false).with_transparent(true)
                .with_always_on_top().with_resizable(false).with_decorations(false),
            |ctx,_|{
                if opening { ctx.send_viewport_cmd(ViewportCommand::Focus); }
                let focused=ctx.input(|i|i.focused);
                if ctx.input(|i|i.viewport().close_requested() || i.key_pressed(Key::Escape)) ||
                    (self.start.had_focus && !focused && !self.appbar.focused()) { self.start.visible=false; return }
                self.start.had_focus|=focused;
                let panel=Frame::NONE.inner_margin(16);
                CentralPanel::default().frame(panel).show(ctx,|ui|{
                    glass::paint(ui.painter(),ui.max_rect().expand(16.),&self.cfg,14.,glass::Surface::Popup,false,self.reflection.as_ref());
                    let accent=glass::readable_accent(&self.cfg);
                    let fg=ink(&self.cfg);
                    glass::visuals(ui,&self.cfg);
                    ui.spacing_mut().item_spacing=vec2(8.,8.);
                    ui.horizontal(|ui|{
                        ui.heading(RichText::new("Пуск").size(23.).color(accent));
                        ui.weak("  /  PanelTask");
                        ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                            if ui.button("Закрыть").clicked() { self.start.visible=false; }
                        });
                    });
                    let field=ui.add_sized([ui.available_width(),32.],
                        TextEdit::singleline(&mut self.start.query).hint_text("Найти приложение…"));
                    if opening { field.request_focus(); }
                    ui.horizontal_wrapped(|ui|{
                        prefs=ui.button("PanelTask").clicked();
                        system=ui.button("Параметры Windows").clicked();
                        tray=ui.button("Трей").clicked();
                    });
                    let q=&self.start.query;
                    let pinned:Vec<_>=self.cfg.pins.iter().filter(|p|matches_query(p,q)).cloned().collect();
                    let apps:Vec<_>=self.start.apps.iter().filter(|p|matches_query(p,q)).cloned().collect();
                    if !q.trim().is_empty() && ui.input(|i|i.key_pressed(Key::Enter))
                            && (field.has_focus()||field.lost_focus()) {
                        selected=pinned.first().or_else(||apps.first()).cloned();
                    }
                    let mut scroll=ScrollArea::vertical().auto_shrink([false,false]);
                    if field.changed() || opening { scroll=scroll.vertical_scroll_offset(0.); }
                    scroll.show(ui,|ui|{
                        if !pinned.is_empty() {
                            ui.label(RichText::new("Закреплено").strong().color(accent));
                            ui.horizontal_wrapped(|ui|{
                                for path in &pinned {
                                    let name=title(path);
                                    let (rect,resp)=ui.allocate_exact_size(vec2(78.,64.),Sense::click());
                                    resp.widget_info(||WidgetInfo::labeled(WidgetType::Button,true,&name));
                                    let fill=if resp.is_pointer_button_down_on() {56} else if resp.hovered() {35} else {19};
                                    ui.painter().rect_filled(rect,9.,Color32::from_rgba_unmultiplied(fg.r(),fg.g(),fg.b(),fill));
                                    if resp.has_focus() {
                                        ui.painter().rect_stroke(rect.shrink(1.),9.,Stroke::new(1_f32,accent),StrokeKind::Inside);
                                    }
                                    let center=rect.center()-vec2(0.,9.);
                                    if let Some((tex,source_size))=self.texture(ctx,path) {
                                        ui.painter().image(tex,fit_icon(center,28.,source_size),
                                            Rect::from_min_max(Pos2::ZERO,pos2(1.,1.)),Color32::WHITE);
                                    } else {
                                        ui.painter().text(center,Align2::CENTER_CENTER,name.chars().next().unwrap_or('?'),
                                            FontId::proportional(22.),accent);
                                    }
                                    let label=Label::new(RichText::new(&name).size(12.)).truncate();
                                    let text_rect=Rect::from_center_size(rect.center()+vec2(0.,18.),vec2(rect.width()-12.,18.));
                                    ui.scope_builder(UiBuilder::new().max_rect(text_rect).layout(Layout::top_down(Align::Center)),|ui|{
                                        ui.add(label);
                                    });
                                    let resp=resp.on_hover_text(name);
                                    if resp.secondary_clicked() || (resp.clicked() && ui.input(|i|i.modifiers.ctrl)) {
                                        context_path=Some(path.clone());
                                    } else if resp.clicked() { selected=Some(path.clone()); }
                                }
                            });
                        }
                        ui.separator();
                        ui.label(RichText::new("Приложения").strong().color(accent));
                        if apps.is_empty() {
                            ui.weak(if self.start.results.is_some() {"Загрузка ярлыков…"} else {"Нет совпадений"});
                        }
                        for app in apps {
                            let line=Button::new(title(&app)).frame(false);
                            if ui.add_sized([ui.available_width(),24.],line).on_hover_text(app.display().to_string()).clicked() {
                                selected=Some(app);
                            }
                        }
                    });
                });
            });
        if opening { win::focus_popup(TITLE,Some(14.)); self.start.focus=false; }
        if let Some(path)=context_path {
            self.start.visible=false;
            self.app_menu(&path,None);
        }
        if selected.is_some() || prefs || system || tray { self.start.visible=false; }
        if let Some(path)=selected { self.launch(&path); }
        if prefs { self.preferences(); }
        if system { win::settings("ms-settings:"); }
        if tray { self.toggle_tray(); }
    }
}

#[test]
fn search_is_case_insensitive_for_russian_names() {
    let link=Path::new("C:/Programs/Блокнот.lnk");
    assert!(matches_query(link,"  БЛОК "));
    assert!(!matches_query(link,"lnk"));
}
