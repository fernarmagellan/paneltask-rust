use super::*;

fn same_app(a:&Path,b:&Path)->bool {
    a==b || a.as_os_str().eq_ignore_ascii_case(b.as_os_str())
}

fn pin_index(pins:&[PathBuf],path:&Path)->Option<usize> {
    pins.iter().position(|p|same_app(p,path))
}

enum Action {
    Launch, TogglePin, ChooseIcon, Folder, Minimize, Activate,
    Close(win::Task), Separator,
}

impl Panel {
    pub fn toggle_tray(&mut self) {
        if !self.cfg.replace {
            win::shortcut(b'B');
            return
        }
        self.tray_until=if self.tray_until.is_some() { None }
            else { Some(Instant::now()+Duration::from_secs(25)) };
    }

    pub fn preferences(&mut self) {
        self.quick.close();
        self.start.visible=false;
        self.open=true;
        self.raise=true;
    }

    pub fn launch(&mut self,path:&Path) {
        if !win::launch(path) {
            self.message=format!("Не удалось открыть {}",path.display());
            self.preferences();
        }
    }

    fn pins_changed(&mut self) {
        self.dirty=Some(Instant::now());
        self.poll=Instant::now()-Duration::from_secs(1);
    }

    pub fn dock_menu(&mut self) {
        let items=["Пуск","Настройки PanelTask","Системный трей","",
            if self.cfg.bar {"Скрыть верхнюю панель"} else {"Показать верхнюю панель"},
            "Выйти из PanelTask"].map(String::from);
        match win::popup(self.hwnd,&items) {
            Some(0)=>self.start.toggle(),
            Some(1)=>self.preferences(),
            Some(2)=>self.toggle_tray(),
            Some(4)=>{ self.cfg.bar=!self.cfg.bar; self.pins_changed(); }
            Some(5)=>self.quit=true,
            _=>()
        }
    }

    pub fn app_menu(&mut self,path:&Path,task:Option<&win::Task>) {
        let pin=pin_index(&self.cfg.pins,path);
        let mut actions:Vec<(String,Action)>=vec![];
        if task.is_some() {
            actions.push(("Перейти к окну".into(),Action::Activate));
            actions.push(("Свернуть".into(),Action::Minimize));
        }
        actions.push(("Запустить".into(),Action::Launch));
        actions.push((String::new(),Action::Separator));
        actions.push(((if pin.is_some() {"Открепить от дока"} else {"Закрепить в доке"}).into(),Action::TogglePin));
        actions.push(("Заменить значок…".into(),Action::ChooseIcon));
        actions.push(("Открыть папку".into(),Action::Folder));
        let windows=if let Some(t)=task { vec![t.clone()] } else {
            win::tasks().into_iter().filter(|t|same_app(&t.path,path)).collect()
        };
        if !windows.is_empty() { actions.push((String::new(),Action::Separator)); }
        for window in windows {
            let title:String=window.title.chars().take(55).collect();
            actions.push((format!("Закрыть окно · {title}"),Action::Close(window)));
        }
        let labels:Vec<_>=actions.iter().map(|a|a.0.clone()).collect();
        let Some(index)=win::popup(self.hwnd,&labels) else { return };
        let Some((_,action))=actions.get(index) else { return };
        match action {
            Action::TogglePin=>{
                if let Some(i)=pin { self.cfg.pins.remove(i); }
                else { self.cfg.pins.push(path.to_owned()); }
                self.pins_changed();
            }
            Action::ChooseIcon=>{
                if let Some(file)=rfd::FileDialog::new().add_filter("Изображение",&["png","ico","jpg","jpeg"]).pick_file() {
                    if image::open(&file).is_ok() {
                        self.icons.remove(&file);
                        let key=pin.map(|i|self.cfg.pins[i].clone()).unwrap_or_else(||path.to_owned());
                        self.cfg.icons.insert(key,file);
                        self.pins_changed();
                    } else {
                        self.message="Не удалось прочитать значок".into();
                        self.preferences();
                    }
                }
            }
            Action::Launch=>self.launch(path),
            Action::Folder=>if let Some(dir)=path.parent() { self.launch(dir); },
            Action::Activate|Action::Minimize=>if let Some(t)=task {
                win::select(t,matches!(action,Action::Minimize));
            },
            Action::Close(t)=>{
                if !win::request_close(t) {
                    self.message="Окно уже закрыто или Windows отклонила запрос".into();
                    self.preferences();
                }
            }
            Action::Separator=>()
        }
    }

    pub fn dock_item(&mut self,ui:&mut Ui,path:&Path,task:Option<&win::Task>) {
        let title=path.file_stem().unwrap_or_default().to_string_lossy();
        let active=task.is_some_and(|t|t.id==self.active);
        let r=self.button(ui,Some(path),task.map_or(title.as_ref(),|t|t.title.as_str()),active);
        if r.secondary_clicked() || (r.clicked() && ui.input(|i|i.modifiers.ctrl))
            || (r.has_focus() && ui.input(|i|i.modifiers.shift && i.key_pressed(Key::F10))) {
            self.app_menu(path,task);
        } else if r.middle_clicked() {
            self.launch(path);
        } else if r.clicked() {
            if let Some(t)=task {
                let foreground=win::active();
                let minimize=foreground==t.id || (win::owned_by_us(foreground) && active);
                win::select(t,minimize);
                self.poll=Instant::now()-Duration::from_secs(1);
            } else { self.launch(path); }
        }
    }
}

#[test]
fn unpin_matches_the_executable_not_just_its_filename() {
    let pins=vec!["C:/Programs/App.exe".into()];
    assert_eq!(pin_index(&pins,Path::new("c:/programs/APP.exe")),Some(0));
    assert_eq!(pin_index(&pins,Path::new("D:/Programs/App.exe")),None);
}
