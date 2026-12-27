use super::*;

impl Panel {
    pub fn settings(&mut self,ctx:&Context) {
        ctx.set_visuals(Visuals::dark());
        CentralPanel::default().show(ctx,|ui|{
            ui.spacing_mut().item_spacing=vec2(9.,10.);
            ui.horizontal(|ui|{
                ui.heading(RichText::new("PanelTask").size(26.).color(Color32::from_rgb(120,223,222)));
                ui.weak("  /  0.1");
            });
            ui.horizontal_wrapped(|ui|{
                for (i,name) in ["Стекло","Размеры","Значки","Система"].iter().enumerate() {
                    ui.selectable_value(&mut self.page,i,*name);
                }
            });
            ui.separator();
            let c=&mut self.cfg;
            ScrollArea::vertical().max_height((ui.available_height()-90.).max(100.)).show(ui,|ui|{
                match self.page {
                    0=>{
                        ui.label("Готовые стили");
                        ui.horizontal(|ui|{
                            for (i,name) in ["Океан","Иней","Графит"].iter().enumerate() {
                                if ui.button(*name).clicked() { c.preset(i); }
                            }
                        });
                        ui.checkbox(&mut c.glass,"Liquid Glass · блик за курсором и световой контур");
                        ui.checkbox(&mut c.blur,"Размытие фона Windows");
                        ui.add(Slider::new(&mut c.opacity,20..=255).text("Плотность цвета"));
                        ui.add(Slider::new(&mut c.shine,0..=255).text("Яркость блика"));
                        ui.horizontal(|ui|{
                            ui.color_edit_button_srgb(&mut c.tint); ui.label("Стекло");
                            ui.color_edit_button_srgb(&mut c.accent); ui.label("Активное окно");
                        });
                        ui.separator();
                        ui.checkbox(&mut c.motion,"Анимации при наведении");
                        ui.add(Slider::new(&mut c.zoom,1.0..=1.45).text("Увеличение"));
                        ui.add(Slider::new(&mut c.speed,0.05..=0.5).text("Длительность, с"));
                    }
                    1=>{
                        ui.horizontal(|ui|{
                            for (i,name) in ["Слева","По центру","Справа"].iter().enumerate() {
                                ui.selectable_value(&mut c.align,i,*name);
                            }
                        });
                        ui.checkbox(&mut c.top,"У верхнего края");
                        ui.add(Slider::new(&mut c.radius,0.0..=64.).text("Скругление"));
                        ui.add(Slider::new(&mut c.size,18.0..=64.).text("Размер значков"));
                        ui.add(Slider::new(&mut c.gap,0.0..=24.).text("Интервал"));
                        ui.add(Slider::new(&mut c.padding,4.0..=28.).text("Поля"));
                        ui.add(Slider::new(&mut c.offset,0.0..=120.).text("Отступ от края"));
                    }
                    2=>{
                        if ui.button("+  Закрепить приложение").clicked() {
                            if let Some(path)=rfd::FileDialog::new().add_filter("Программа",&["exe"]).pick_file() {
                                if !c.pins.contains(&path) { c.pins.push(path); }
                            }
                        }
                        ui.weak("Выберите PNG, ICO или JPEG. Изображение остаётся на диске.");
                        for (i,path) in c.pins.clone().into_iter().enumerate() {
                            let mut removed=false;
                            ui.push_id(i,|ui|{
                                ui.horizontal_wrapped(|ui|{
                                    ui.label(path.file_name().unwrap_or_default().to_string_lossy()).on_hover_text(path.display().to_string());
                                    if ui.button("Значок").clicked() {
                                        if let Some(file)=rfd::FileDialog::new().add_filter("Изображение",&["png","ico","jpg","jpeg"]).pick_file() {
                                            if image::open(&file).is_ok() {
                                                self.icons.remove(&file);
                                                c.icons.insert(path.clone(),file);
                                            } else { self.message="Файл не читается".into(); }
                                        }
                                    }
                                    if ui.button("Сброс").clicked() { c.icons.remove(&path); }
                                    if i>0 && ui.button("Выше").clicked() { c.pins.swap(i-1,i); }
                                    if ui.button("Убрать").clicked() {
                                        c.pins.remove(i); c.icons.remove(&path); removed=true;
                                    }
                                });
                            });
                            if removed { break }
                        }
                    }
                    _=>{
                        ui.checkbox(&mut c.clock,"Часы");
                        ui.checkbox(&mut c.running,"Открытые окна");
                        ui.separator();
                        ui.heading("Штатная панель Windows 11");
                        ui.label("Экспериментально. Меняет область окна Explorer на основном мониторе. Ноль снимает скругление.");
                        ui.add(Slider::new(&mut c.shell_radius,0.0..=24.).text("Радиус"));
                        if ui.button("Вернуть прямые углы").clicked() {
                            c.shell_radius=0.;
                            win::round(win::shell(),0.);
                        }
                    }
                }
            });
            ui.separator();
            ui.horizontal(|ui|{
                if ui.button("Сохранить").clicked() {
                    self.message=match c.save() {
                        Ok(())=>"Настройки сохранены".into(),
                        Err(e)=>format!("Ошибка: {e}")
                    };
                }
                if ui.button("Скрыть настройки").clicked() { self.open=false; }
                if ui.button("Выйти").clicked() { self.quit=true; }
            });
            ui.label(&self.message);
        });
    }
}
