use super::home::{draw_tool, icon};
use super::*;
impl App {
    pub(super) fn tools(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let page = self.page;
        let (name, _, subtitle) = TOOLS[page];
        let bg = ui.visuals().panel_fill;
        super::home::backdrop(ui);
        let header = Frame::new()
            .fill(bg.gamma_multiply(0.71))
            .inner_margin(Margin::symmetric(16, 10))
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    let (badge, _) = ui.allocate_exact_size(vec2(38., 38.), Sense::hover());
                    ui.painter().rect_filled(badge, 10, self.accent);
                    draw_tool(ui.painter(), badge, page, bg);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 1.;
                        ui.heading(name);
                        if ctx.screen_rect().width() > 780. || page != 4 {
                            ui.label(RichText::new(subtitle).small().color(muted(ui)));
                        }
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ctx.screen_rect().width() <= 780. {
                            ui.spacing_mut().item_spacing.x = 4.;
                            ui.spacing_mut().button_padding.x = 6.;
                        }
                        if ui
                            .add(
                                Button::new(RichText::new("×").size(18.))
                                    .frame(false)
                                    .min_size(vec2(28., 28.)),
                            )
                            .on_hover_text(if ctx.viewport_id() == ViewportId::ROOT {
                                "返回首页"
                            } else {
                                "关闭窗口"
                            })
                            .clicked()
                        {
                            self.go(&ctx, HOME)
                        }
                        if ui
                            .add(Button::new("□").frame(false).min_size(vec2(28., 28.)))
                            .on_hover_text("最大化 / 还原")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::Maximized(
                                !ctx.input(|i| i.viewport().maximized.unwrap_or(false)),
                            ))
                        }
                        if ui
                            .add(Button::new("−").frame(false).min_size(vec2(28., 28.)))
                            .on_hover_text("最小化")
                            .clicked()
                        {
                            ctx.send_viewport_cmd(ViewportCommand::Minimized(true))
                        }
                        ui.separator();
                        if page < SETTINGS
                            && ctx.viewport_id() == ViewportId::ROOT
                            && ui.button("独立窗口").clicked()
                        {
                            self.detach(&ctx, page);
                            return;
                        }
                        match page {
                            4 => {
                                ui.add_enabled_ui(!self.busy, |ui| {
                                    if ui
                                        .add_enabled(
                                            self.image.is_some() || self.last_file.is_some(),
                                            Button::new(RichText::new("开始识别").color(bg))
                                                .fill(self.accent)
                                                .stroke(Stroke::NONE),
                                        )
                                        .clicked()
                                    {
                                        self.scan(&ctx, Job::Read(self.last_file.clone()))
                                    }
                                    if ui.button("选择图片").clicked() {
                                        if let Some(f) = desktop::pick() {
                                            self.scan(&ctx, Job::Read(Some(f)))
                                        }
                                    }
                                    if ui.button("粘贴截图").clicked() {
                                        self.scan(&ctx, Job::Read(None))
                                    }
                                    if ui.button("选择截图").clicked() {
                                        self.scan(&ctx, Job::Capture)
                                    }
                                });
                            }
                            0 => {
                                if ui.button("清空").clicked() {
                                    self.amount.clear()
                                }
                                if ui.button("读剪贴板").clicked() {
                                    self.amount = paste()
                                }
                            }
                            3 => {
                                if ui.button("保存").clicked() {
                                    self.status =
                                        self.save_note().err().unwrap_or_else(|| "已保存".into())
                                }
                                if ui.button("＋ 新建笔记").clicked() {
                                    if let Err(e) = self.save_note() {
                                        self.status = e
                                    } else {
                                        self.note_id = id();
                                        self.title.clear();
                                        self.body.clear();
                                        self.markdown.reset();
                                    }
                                }
                            }
                            6 => {
                                if ui.button("当前时间").clicked() {
                                    self.time = Local::now().timestamp_millis().to_string()
                                }
                            }
                            1 => {
                                let undo = self.paper.is_empty() && self.cleared_paper.is_some();
                                let label = if undo { "撤销清空" } else { "清空" };
                                if ui
                                    .add_enabled(undo || !self.paper.is_empty(), Button::new(label))
                                    .clicked()
                                {
                                    let next = if undo {
                                        self.cleared_paper.as_deref().unwrap_or_default()
                                    } else {
                                        ""
                                    };
                                    match self.db.write("calc-paper", "paper.txt", next) {
                                        Ok(()) => {
                                            if undo {
                                                self.paper =
                                                    self.cleared_paper.take().unwrap_or_default();
                                                self.status = "已恢复稿纸".into();
                                            } else {
                                                self.cleared_paper =
                                                    Some(std::mem::take(&mut self.paper));
                                                self.status = "已清空稿纸和计算结果".into();
                                            }
                                        }
                                        Err(e) => self.status = e,
                                    }
                                }
                                if ui.button("复制全部").clicked() {
                                    ctx.copy_text(self.paper.clone())
                                }
                            }
                            _ => {}
                        }
                    });
                });
            });
        if ui
            .interact(
                Rect::from_min_size(
                    header.response.rect.min,
                    vec2(210., header.response.rect.height()),
                ),
                Id::new("title-drag"),
                Sense::drag(),
            )
            .drag_started()
        {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag)
        }
        if self.page == HOME {
            return;
        }
        let bottom = ui.max_rect().bottom() - 32.;
        let mut inner = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
            pos2(15., header.response.rect.bottom() + 15.),
            pos2(ui.max_rect().right() - 15., bottom - 8.),
        )));
        if !matches!(page, 5 | 7) {
            inner.spacing_mut().item_spacing = vec2(9., 10.);
            inner.visuals_mut().extreme_bg_color = bg;
        }
        let result = match page {
            4 => {
                self.ocr_view(&mut inner);
                Ok(())
            }
            0 | 6 => {
                self.convert_view(&mut inner, page);
                Ok(())
            }
            2 => {
                self.json.show(&mut inner);
                self.status = self.json.message().to_owned();
                Ok(())
            }
            7 => self
                .tasks
                .show(&mut inner, &self.db, false, self.accent)
                .map(|_| ()),
            5 => self.vault.ui(&mut inner, &self.db, self.accent),
            3 => self.notes_view(&mut inner),
            1 => self.paper_view(&mut inner),
            8 => {
                self.packages.show(&mut inner, &self.tx);
                Ok(())
            }
            9 => {
                self.translator.show(&mut inner, self.accent, self.focus);
                self.focus = false;
                self.status = self.translator.status().to_owned();
                Ok(())
            }
            SETTINGS => {
                card(&inner)
                    .show(&mut inner, |ui| {
                        ui.set_min_size(ui.available_size());
                        ScrollArea::vertical()
                            .id_salt("settings-scroll")
                            .show(ui, |ui| self.settings_view(ui))
                            .inner
                    })
                    .inner
            }
            _ => Ok(()),
        };
        if let Err(e) = result {
            self.status = e
        }
        let msg = if !self.status.is_empty() {
            self.status.as_str()
        } else {
            match page {
                0 => "双击结果复制 · 支持千分位、全角、负数和货币符号",
                4 => "图片仅在本机处理，不会上传",
                3 if self.dirty => "有未保存的修改，切换笔记或返回时自动保存",
                _ => "Esc  返回首页",
            }
        };
        ui.painter().text(
            pos2(17., bottom + 12.),
            Align2::LEFT_CENTER,
            msg,
            FontId::proportional(12.),
            ui.visuals().text_color(),
        );
    }
    fn convert_view(&mut self, ui: &mut Ui, page: usize) {
        let amount = page == 0;
        let text = if amount {
            &mut self.amount
        } else {
            &mut self.time
        };
        let hint = if amount {
            "￥  粘贴或输入金额，例如 1234.56"
        } else {
            "输入秒、毫秒时间戳或日期时间"
        };
        let field = card(ui)
            .stroke(Stroke::new(1., self.accent))
            .show(ui, |ui| {
                ui.add_sized(
                    [ui.available_width(), 38.],
                    TextEdit::singleline(text)
                        .frame(false)
                        .font(FontId::proportional(19.))
                        .hint_text(hint),
                )
            })
            .inner;
        if self.focus {
            field.request_focus();
            self.focus = false
        }
        let rows = if amount {
            convert::amount(text).map(|(s, plain)| {
                vec![
                    ("人民币大写", s.clone()),
                    ("带人民币前缀（票据写法）", format!("人民币{s}")),
                    (
                        "规范数字",
                        if let Some(abs) = plain.strip_prefix('-') {
                            format!("-¥{abs}")
                        } else {
                            format!("¥{plain}")
                        },
                    ),
                ]
            })
        } else {
            convert::time(text).map(|s| {
                s.lines()
                    .filter_map(|line| {
                        line.split_once("    ").map(|(k, v)| {
                            (
                                match k {
                                    "本地时间" => "本地时间",
                                    "UTC 时间" => "UTC 时间",
                                    "秒时间戳" => "秒时间戳",
                                    _ => "毫秒时间戳",
                                },
                                v.to_owned(),
                            )
                        })
                    })
                    .collect()
            })
        };
        card(ui).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            if let Some(rows) = rows {
                for (key, value) in rows {
                    ui.weak(key);
                    ui.horizontal(|ui| {
                        if ui
                            .add(Label::new(RichText::new(&value).size(19.)).sense(Sense::click()))
                            .double_clicked()
                            || ui.button("复制").clicked()
                        {
                            ui.ctx().copy_text(value);
                            self.status = "已复制".into()
                        }
                    });
                    ui.separator();
                }
            } else {
                ui.vertical_centered(|ui| {
                    ui.add_space(95.);
                    ui.label(icon(page).size(26.).color(self.accent));
                    ui.weak(if text.is_empty() {
                        "输入金额，即时生成票据大写"
                    } else {
                        "请检查输入格式"
                    });
                });
            }
        });
    }
    fn ocr_view(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        if !self.busy
            && ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::V))
            && !ctx.wants_keyboard_input()
        {
            self.scan(&ctx, Job::Read(None))
        }
        ui.columns(2, |c| {
            card(&c[0]).show(&mut c[0], |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal(|ui| {
                    ui.set_min_height(28.);
                    ui.heading("图片预览");
                });
                ui.separator();
                let rect = ui.available_rect_before_wrap();
                if self.image.is_some() && !ui.visuals().dark_mode {
                    for x in 0..(rect.width() / 10.) as i32 {
                        for y in 0..(rect.height() / 10.) as i32 {
                            if (x + y) % 2 == 0 {
                                ui.painter().rect_filled(
                                    Rect::from_min_size(
                                        rect.min + vec2((x * 10) as f32, (y * 10) as f32),
                                        vec2(10., 10.),
                                    ),
                                    0,
                                    Color32::from_rgb(245, 248, 252),
                                );
                            }
                        }
                    }
                }
                if let Some(img) = &self.image {
                    let size = img.size_vec2();
                    let ratio = (rect.width() / size.x).min(rect.height() / size.y).min(1.);
                    ui.put(
                        Rect::from_center_size(rect.center(), size * ratio),
                        Image::new(img).fit_to_exact_size(size * ratio),
                    );
                } else {
                    let center = rect.center();
                    if self.busy {
                        ui.put(
                            Rect::from_center_size(center, vec2(32., 32.)),
                            Spinner::new(),
                        );
                    } else {
                        ui.painter().circle_filled(
                            center - vec2(0., 48.),
                            30.,
                            ui.visuals().panel_fill.lerp_to_gamma(self.accent, 0.1),
                        );
                        draw_tool(
                            ui.painter(),
                            Rect::from_center_size(center - vec2(0., 48.), vec2(44., 44.)),
                            4,
                            self.accent,
                        );
                        if ui
                            .put(
                                Rect::from_center_size(center + vec2(0., 14.), vec2(130., 36.)),
                                Button::new(
                                    RichText::new("选择本地图片").color(ui.visuals().panel_fill),
                                )
                                .fill(self.accent)
                                .stroke(Stroke::NONE),
                            )
                            .clicked()
                        {
                            if let Some(p) = desktop::pick() {
                                self.scan(&ctx, Job::Read(Some(p)))
                            }
                        }
                        ui.painter().text(
                            center + vec2(0., 56.),
                            Align2::CENTER_CENTER,
                            "或按 Ctrl + V 粘贴截图",
                            FontId::proportional(13.),
                            muted(ui),
                        );
                    }
                }
            });
            card(&c[1]).show(&mut c[1], |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal(|ui| {
                    if ui.available_width() < 340. {
                        ui.spacing_mut().button_padding.x = 5.;
                        ui.spacing_mut().item_spacing.x = 5.;
                    }
                    ui.heading("识别结果");
                    ui.weak(format!("{} 字", self.recognized.chars().count()));
                    if ui
                        .add_enabled(!self.recognized.is_empty(), Button::new("复制文字"))
                        .clicked()
                    {
                        ctx.copy_text(self.recognized.clone())
                    }
                    if ui.button("清空").clicked() {
                        self.image = None;
                        self.recognized.clear();
                        self.last_file = None;
                        self.status.clear()
                    }
                });
                ui.separator();
                ScrollArea::vertical().show(ui, |ui| {
                    ui.add_sized(
                        ui.available_size(),
                        TextEdit::multiline(&mut self.recognized)
                            .frame(false)
                            .hint_text("识别出的文字会显示在这里，并且可以继续编辑"),
                    );
                });
            });
        });
    }
    fn editor(ui: &mut Ui, title: &str, text: &mut String) -> bool {
        card(ui)
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ui.heading(title);
                ui.separator();
                ScrollArea::both()
                    .id_salt(title)
                    .show(ui, |ui| {
                        ui.add(
                            TextEdit::multiline(text)
                                .frame(false)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .desired_rows(32),
                        )
                        .changed()
                    })
                    .inner
            })
            .inner
    }
    fn paper_view(&mut self, ui: &mut Ui) -> Result<(), String> {
        let mut changed = false;
        ui.columns(2, |c| {
            changed = Self::editor(&mut c[0], "计算稿纸", &mut self.paper);
            let mut result = self
                .paper
                .lines()
                .map(|line| convert::calc(line).unwrap_or_default())
                .collect::<Vec<_>>()
                .join("\n");
            Self::editor(&mut c[1], "计算结果", &mut result);
        });
        if changed {
            self.cleared_paper = None;
            self.db.write("calc-paper", "paper.txt", &self.paper)?;
            self.status = "已保存到本地".into()
        }
        Ok(())
    }
    fn notes_view(&mut self, ui: &mut Ui) -> Result<(), String> {
        let mut pick = None;
        let mut restore = false;
        let mut delete = false;
        {
            let rect = ui.max_rect();
            let x = rect.left() + (rect.width() * 0.31).clamp(208., 345.);
            let mut c = [
                ui.new_child(
                    UiBuilder::new().max_rect(Rect::from_min_max(rect.min, pos2(x, rect.bottom()))),
                ),
                ui.new_child(
                    UiBuilder::new()
                        .max_rect(Rect::from_min_max(pos2(x + 16., rect.top()), rect.max)),
                ),
            ];
            card(&c[0])
                .fill(ui.visuals().panel_fill.gamma_multiply(0.65))
                .show(&mut c[0], |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.heading("我的笔记");
                    ui.add(
                        TextEdit::singleline(&mut self.filter)
                            .margin(Margin::symmetric(10, 9))
                            .hint_text("搜索笔记")
                            .desired_width(f32::INFINITY),
                    );
                    ScrollArea::vertical().show(ui, |ui| {
                        for note in &self.notes {
                            let key = note["id"].as_str().unwrap_or("");
                            let title = note["title"].as_str().unwrap_or("");
                            let preview = note["preview"].as_str().unwrap_or("");
                            if !format!("{title} {preview}")
                                .to_lowercase()
                                .contains(&self.filter.to_lowercase())
                                && !self
                                    .db
                                    .body(key)
                                    .unwrap_or_default()
                                    .to_lowercase()
                                    .contains(&self.filter.to_lowercase())
                            {
                                continue;
                            }
                            if ui
                                .add_sized(
                                    [ui.available_width(), 55.],
                                    Button::new(format!("{title}\n{preview}"))
                                        .truncate()
                                        .selected(key == self.note_id)
                                        .frame(key == self.note_id),
                                )
                                .clicked()
                            {
                                pick = Some((key.to_string(), title.to_string()))
                            }
                            ui.separator();
                        }
                    });
                });
            card(&c[1]).show(&mut c[1], |ui| {
                ui.set_min_size(ui.available_size());
                self.dirty |= ui
                    .add(
                        TextEdit::singleline(&mut self.title)
                            .font(TextStyle::Heading)
                            .margin(Margin::symmetric(10, 8))
                            .hint_text("笔记标题")
                            .desired_width(f32::INFINITY),
                    )
                    .changed();
                ui.horizontal(|ui| {
                    restore = ui.button("恢复上一版").clicked();
                    delete = ui
                        .button(if self.status == "再次点击确认删除笔记" {
                            "确认删除"
                        } else {
                            "删除笔记"
                        })
                        .clicked();
                });
                ui.separator();
                self.dirty |= self.markdown.show(ui, &mut self.body);
            });
        }
        if ui.input(|i| i.modifiers.ctrl && i.key_pressed(Key::S)) {
            self.save_note()?;
            self.status = "已保存".into()
        }
        if let Some((key, title)) = pick {
            self.save_note()?;
            self.body = self.db.body(&key)?;
            self.markdown.reset();
            self.note_id = key;
            self.title = title;
            self.status.clear()
        }
        if restore {
            let prev = self
                .db
                .read("notes", &format!("n-{}.prev.md", self.note_id))?
                .ok_or("没有上一版")?;
            self.body = prev;
            self.dirty = true;
            self.save_note()?;
        }
        if delete {
            if self.status != "再次点击确认删除笔记" {
                self.status = "再次点击确认删除笔记".into()
            } else {
                self.db.note(&self.note_id, "", None)?;
                self.note_id = id();
                self.title.clear();
                self.body.clear();
                self.dirty = false;
                self.notes = self.db.notes()?;
                self.status.clear()
            }
        }
        Ok(())
    }
    fn settings_view(&mut self, ui: &mut Ui) -> Result<(), String> {
        let before = self.settings.clone();
        ui.heading("系统外观");
        ui.horizontal(|ui| {
            for (key, name) in [("system", "跟随系统"), ("light", "浅色"), ("dark", "深色")]
            {
                ui.selectable_value(&mut self.settings["theme"], json!(key), name);
            }
        });
        ui.horizontal(|ui| {
            for (key, name) in [
                ("blue", "雾蓝"),
                ("teal", "青绿"),
                ("violet", "暮紫"),
                ("graphite", "石墨"),
            ] {
                ui.selectable_value(&mut self.settings["accent"], json!(key), name);
            }
        });
        ui.separator();
        ui.heading("全局快捷键");
        if !self.settings["hotkey"].is_string() {
            self.settings["hotkey"] = json!("Alt+Space")
        }
        if let Value::String(key) = &mut self.settings["hotkey"] {
            ui.horizontal(|ui| {
                ui.text_edit_singleline(key);
                if ui.button("应用快捷键").clicked() {
                    let _ = self.hotkeys.send(key.clone());
                    self.status = "已请求更新快捷键".into()
                }
                ui.small("例如 Ctrl+Shift+Space");
            });
        }
        let mut startup = self.settings["nativeLaunchAtLogin"]
            .as_bool()
            .unwrap_or(false);
        if ui
            .checkbox(&mut startup, "登录 Windows 时启动 Rust 版")
            .changed()
        {
            shell::startup(startup)?;
            self.settings["nativeLaunchAtLogin"] = json!(startup)
        }
        if !self.hot_message.is_empty() {
            ui.weak(&self.hot_message);
        }
        ui.weak(if self.tray.is_some() {
            "系统托盘已启用"
        } else {
            "系统托盘未启用"
        });
        ui.separator();
        ui.heading("常用工具");
        if !self.settings["hidden"].is_array() {
            self.settings["hidden"] = json!([])
        }
        let hidden = self.settings["hidden"].as_array_mut().unwrap();
        ui.horizontal_wrapped(|ui| {
            for (i, t) in TOOLS.iter().take(SETTINGS).enumerate() {
                let mut enabled = !hidden.contains(&json!(i));
                if ui.checkbox(&mut enabled, t.0).changed() {
                    if enabled {
                        hidden.retain(|x| x != i)
                    } else {
                        hidden.push(json!(i))
                    }
                }
            }
        });
        ui.separator();
        self.search_settings(ui);
        ui.separator();
        ui.heading("本地数据");
        ui.label(self.db.folder.display().to_string());
        ui.horizontal(|ui| {
            if ui.button("打开数据目录").clicked() {
                desktop::launch(self.db.folder.as_os_str());
            }
            if ui.button("退出启动器").clicked() {
                ui.ctx().send_viewport_cmd(ViewportCommand::Close)
            }
        });
        if self.settings != before {
            self.db.put("app", "settings", &self.settings)?
        }
        Ok(())
    }
}
