use super::*;
use eframe::egui;
pub struct Tasks {
    items: Vec<Value>,
    undo: Option<Vec<Value>>,
    mode: usize,
    date: String,
    pub editing: bool,
    index: Option<usize>,
    pub title: String,
    focus_editor: bool,
    quick: String,
    notes: String,
    plan: String,
}
impl Tasks {
    pub fn reset_home(&mut self) {
        self.editing = false;
        if self.mode > 4 {
            self.mode = 0
        }
    }
    pub fn load(db: &Db) -> Result<Self, String> {
        let mut doc = db.state("todo", "items")?;
        let items = if doc.is_null() {
            vec![]
        } else {
            std::mem::take(doc["items"].as_array_mut().ok_or("待办数据异常")?)
        };
        Ok(Self {
            items,
            undo: None,
            mode: 0,
            date: today(),
            editing: false,
            index: None,
            title: String::new(),
            focus_editor: false,
            quick: String::new(),
            notes: String::new(),
            plan: today(),
        })
    }
    fn commit(&mut self, db: &Db, items: Vec<Value>) -> Result<(), String> {
        db.put("todo", "items", &json!({"version":1,"items":items}))?;
        self.undo = Some(std::mem::replace(&mut self.items, items));
        Ok(())
    }
    pub fn add(&mut self, title: String) {
        self.editing = true;
        self.focus_editor = true;
        self.title = title;
        self.index = None;
        self.notes.clear();
        self.plan = if self.mode == 6 {
            String::new()
        } else if self.mode == 3 || self.mode == 5 {
            today()
        } else {
            self.date.clone()
        };
    }
    pub fn save(&mut self, db: &Db) -> Result<(), String> {
        let mut rows = self.items.clone();
        let date = if self.plan.is_empty() {
            Value::Null
        } else {
            json!(NaiveDate::parse_from_str(&self.plan, "%Y-%m-%d")
                .map_err(|_| "无效日期")?
                .to_string())
        };
        let lines: Vec<_> = self
            .title
            .lines()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if lines.is_empty()
            || lines.len() > 100
            || lines.iter().any(|s| s.chars().count() > 300)
            || self.notes.chars().count() > 10000
        {
            return Err("请输入 1–100 条待办，每条最多 300 字，备注最多 10000 字".into());
        }
        if let Some(i) = self.index {
            if lines.len() != 1 && !self.items[i]["title"].as_str().unwrap_or("").contains('\n') {
                return Err("编辑已有待办时只能输入一行标题".into());
            }
            let row = &mut rows[i];
            row["title"] = json!(self.title.trim());
            row["notes"] = json!(self.notes);
            row["plannedDate"] = date;
            row["updatedAt"] = json!(now());
        } else {
            for title in lines {
                rows.push(json!({"id":id(),"title":title,"notes":self.notes,"plannedDate":date,"createdAt":now(),"updatedAt":now(),"deletedAt":null,"completedAt":null}))
            }
        }
        self.commit(db, rows)?;
        self.editing = false;
        Ok(())
    }
    fn edit(&mut self, i: usize) {
        let row = &self.items[i];
        self.editing = true;
        self.focus_editor = true;
        self.index = Some(i);
        self.title = row["title"].as_str().unwrap_or("").into();
        self.notes = row["notes"].as_str().unwrap_or("").into();
        self.plan = row["plannedDate"].as_str().unwrap_or("").into();
    }
    pub fn show(
        &mut self,
        ui: &mut Ui,
        db: &Db,
        home: bool,
        accent: Color32,
    ) -> Result<bool, String> {
        let today = today();
        let mut more = false;
        if !home && self.mode == 4 && self.date.is_empty() {
            self.date = today.clone()
        }
        if self.mode <= 2 {
            self.date =
                (Local::now().date_naive() + chrono::Days::new(self.mode as u64)).to_string()
        }
        let visible: Vec<_> = self
            .items
            .iter()
            .enumerate()
            .filter(|(_, r)| {
                if !r["deletedAt"].is_null() {
                    return false;
                }
                let done = !r["completedAt"].is_null();
                if self.mode == 5 {
                    return done;
                }
                if done {
                    return false;
                }
                let plan = r["plannedDate"].as_str();
                match self.mode {
                    0 => plan.is_some_and(|p| p <= today.as_str()),
                    3 => true,
                    6 => plan.is_none(),
                    _ => plan == Some(&self.date),
                }
            })
            .map(|(i, _)| i)
            .collect();
        let mut change = None;
        let mut undo = false;
        if home {
            let bounds = ui.available_rect_before_wrap();
            let base = ui.visuals().panel_fill;
            let weak = muted(ui);
            let line = ui.visuals().widgets.noninteractive.bg_stroke;
            ui.painter()
                .rect_filled(bounds, 15, base.gamma_multiply(0.85));
            ui.painter()
                .rect_stroke(bounds, 15, line, StrokeKind::Inside);
            let mut inner = ui.new_child(UiBuilder::new().max_rect(bounds.shrink2(vec2(16., 10.))));
            let ui = &mut inner;
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new("待办事项")
                        .color(heading_ink(ui))
                        .font(FontId::new(16., FontFamily::Name("yahei".into())))
                        .extra_letter_spacing(0.9),
                );
                ui.label(
                    RichText::new(format!("{} 项未完成", visible.len()))
                        .size(12.)
                        .color(weak),
                );
                if self.undo.is_some() {
                    undo = ui.link("撤销").clicked();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            Button::new(RichText::new("＋ 添加").color(base))
                                .fill(accent)
                                .corner_radius(8),
                        )
                        .clicked()
                    {
                        self.add(String::new());
                    }
                    more |= ui
                        .add(
                            Button::new(RichText::new("查看全部  →").size(12.).color(accent))
                                .frame(false),
                        )
                        .clicked();
                });
            });
            if self.editing {
                return Ok(true);
            }
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 16.;
                for (i, name) in ["今天", "明天", "后天", "全部未完成", "指定日期"]
                    .iter()
                    .enumerate()
                {
                    let active = self.mode == i;
                    let res = ui
                        .add(
                            Label::new(
                                RichText::new(*name)
                                    .extra_letter_spacing(0.65)
                                    .font(FontId::new(13., FontFamily::Name("yahei".into())))
                                    .color(if active { accent } else { weak }),
                            )
                            .sense(Sense::click()),
                        )
                        .on_hover_cursor(CursorIcon::PointingHand);
                    if active {
                        let y = res.rect.center().y + 14.;
                        ui.painter()
                            .hline(res.rect.x_range(), y, Stroke::new(2., accent));
                    }
                    if res.clicked() {
                        self.mode = i;
                    }
                }
                if self.mode == 4 {
                    ui.add(TextEdit::singleline(&mut self.date).desired_width(94.));
                } else if self.mode == 0 {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        ui.label(
                            RichText::new(Local::now().format("%-m月%-d日").to_string())
                                .size(12.)
                                .color(weak),
                        );
                    });
                }
            });
            let y = ui.cursor().top() - ui.spacing().item_spacing.y + 1.;
            ui.painter().hline(ui.max_rect().x_range(), y, line);
            let quick = Rect::from_min_size(
                pos2(ui.max_rect().left(), ui.max_rect().bottom() - 30.),
                vec2(ui.available_width(), 30.),
            );
            let height = (quick.top() - ui.cursor().top() - 6.).max(32.);
            let mut list = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_size(
                ui.cursor().min,
                vec2(ui.available_width(), height),
            )));
            let ui = &mut list;
            ui.set_clip_rect(ui.clip_rect().intersect(ui.max_rect()));
            if visible.is_empty() {
                let c = ui.available_rect_before_wrap().center();
                let p = ui.painter();
                let a = c - vec2(0., 12.);
                p.circle_filled(a, 13., base.lerp_to_gamma(accent, 0.09));
                let pen = Stroke::new(1.8, accent);
                p.line_segment([a + vec2(-5., 0.), a + vec2(-1., 4.)], pen);
                p.line_segment([a + vec2(-1., 4.), a + vec2(6., -4.)], pen);
                p.text(
                    c + vec2(0., 14.),
                    Align2::CENTER_CENTER,
                    if self.mode == 0 {
                        "今天的待办都处理好了"
                    } else {
                        "暂无待办事项"
                    },
                    FontId::proportional(13.),
                    weak,
                );
            } else {
                ScrollArea::vertical()
                    .id_salt(("home-tasks", self.mode))
                    .max_height(height)
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.;
                        for (n, &i) in visible.iter().enumerate() {
                            let row = &self.items[i];
                            let title = row["title"].as_str().unwrap_or("");
                            let mut job = egui::text::LayoutJob::default();
                            job.wrap.max_width = (ui.available_width() - 174.).max(80.);
                            job.append(
                                title,
                                0.,
                                egui::TextFormat {
                                    font_id: FontId::proportional(14.),
                                    line_height: Some(22.),
                                    color: ui.visuals().text_color(),
                                    ..Default::default()
                                },
                            );
                            let galley = ui.painter().layout_job(job);
                            let (r, _) = ui.allocate_exact_size(
                                vec2(ui.available_width(), galley.size().y + 18.),
                                Sense::hover(),
                            );
                            if !ui.is_rect_visible(r) {
                                continue;
                            }
                            let check = ui
                                .interact(
                                    Rect::from_min_size(r.min, vec2(29., 38.)),
                                    ui.id().with(("check", i)),
                                    Sense::click(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand)
                                .on_hover_text("标为完成");
                            let edit = ui
                                .interact(
                                    Rect::from_min_max(r.min + vec2(30., 0.), r.max),
                                    ui.id().with(("edit", i)),
                                    Sense::click(),
                                )
                                .on_hover_cursor(CursorIcon::PointingHand);
                            let p = ui.painter();
                            if n > 0 {
                                p.hline(r.x_range(), r.top(), line);
                            }
                            if edit.hovered() || check.hovered() {
                                p.rect_filled(r.shrink(1.), 8, base.lerp_to_gamma(accent, 0.045));
                            }
                            let c = r.min + vec2(12., 20.);
                            p.circle_stroke(
                                c,
                                8.,
                                Stroke::new(
                                    1.5,
                                    if check.hovered() {
                                        accent
                                    } else {
                                        base.lerp_to_gamma(weak, 0.6)
                                    },
                                ),
                            );
                            p.galley(r.min + vec2(33., 9.), galley, ui.visuals().text_color());
                            let date = row["plannedDate"].as_str().unwrap_or("未安排");
                            let late = date < today.as_str();
                            let color = if late {
                                if ui.visuals().dark_mode {
                                    Color32::from_rgb(255, 171, 138)
                                } else {
                                    Color32::from_rgb(175, 73, 40)
                                }
                            } else {
                                weak
                            };
                            let label = if late {
                                format!(
                                    "已逾期 · {}",
                                    date.strip_prefix(&today[..5]).unwrap_or(date)
                                )
                            } else if date == today {
                                "今天".into()
                            } else {
                                date.to_string()
                            };
                            p.text(
                                pos2(r.right() - 4., c.y),
                                Align2::RIGHT_CENTER,
                                label,
                                FontId::proportional(12.),
                                color,
                            );
                            if check.clicked() {
                                change = Some((i, "completedAt", json!(now())));
                            }
                            if edit.clicked() {
                                self.edit(i);
                                more = true;
                            }
                        }
                    });
            }
            let ui = &mut inner;
            ui.painter()
                .rect_filled(quick, 8, base.lerp_to_gamma(accent, 0.055));
            ui.painter().text(
                quick.left_center() + vec2(14., 0.),
                Align2::CENTER_CENTER,
                "＋",
                FontId::proportional(16.),
                accent,
            );
            let field = Rect::from_min_max(quick.min + vec2(29., 0.), quick.max - vec2(76., 0.));
            let input = ui.put(
                field,
                TextEdit::singleline(&mut self.quick)
                    .id_salt("quick-task")
                    .frame(false)
                    .vertical_align(Align::Center)
                    .hint_text(RichText::new("快速添加待办…").color(weak))
                    .desired_width(field.width()),
            );
            let submit = ui
                .put(
                    Rect::from_min_max(pos2(field.right(), quick.top()), quick.max),
                    Button::new(
                        RichText::new("回车添加")
                            .color(if self.quick.trim().is_empty() {
                                weak
                            } else {
                                accent
                            })
                            .size(12.),
                    )
                    .frame(false),
                )
                .clicked();
            if (submit || (input.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))))
                && !self.quick.trim().is_empty()
            {
                self.add(self.quick.clone());
                if let Err(e) = self.save(db) {
                    self.editing = false;
                    return Err(e);
                }
                self.quick.clear();
                input.request_focus();
            }
        } else {
            let bounds = ui.max_rect();
            let base = ui.visuals().panel_fill;
            let ink = ui.visuals().text_color();
            let muted = base.lerp_to_gamma(ink, 0.72);
            let side = (bounds.width() * 0.225).clamp(154., 236.);
            let nav = Rect::from_min_size(bounds.min, vec2(side, bounds.height()));
            let main = Rect::from_min_max(pos2(nav.right() + 16., bounds.top()), bounds.max);
            for (r, alpha) in [(nav, 0.57), (main, 0.84)] {
                ui.painter().add(
                    epaint::Shadow {
                        offset: [0, 5],
                        blur: 18,
                        spread: 0,
                        color: Color32::from_black_alpha(14),
                    }
                    .as_shape(r, 16),
                );
                ui.painter().rect_filled(r, 16, base.gamma_multiply(alpha));
                ui.painter().rect_stroke(
                    r,
                    16,
                    Stroke::new(
                        1.,
                        Color32::from_white_alpha(if ui.visuals().dark_mode { 28 } else { 170 }),
                    ),
                    StrokeKind::Inside,
                );
            }
            let labels = [
                "今天",
                "明天",
                "后天",
                "全部未完成",
                "指定日期",
                "已完成",
                "未安排",
            ];
            let mut menu = ui.new_child(UiBuilder::new().max_rect(nav.shrink2(vec2(12., 18.))));
            menu.set_clip_rect(nav);
            ScrollArea::vertical()
                .id_salt("task-menu")
                .show(&mut menu, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.;
                    for i in [0, 1, 2, 4, 3, 6, 5] {
                        if i == 0 || i == 3 {
                            if i == 3 {
                                ui.add_space(12.);
                                ui.separator();
                                ui.add_space(8.);
                            }
                            ui.label(
                                RichText::new(if i == 0 {
                                    "   日程"
                                } else {
                                    "   我的清单"
                                })
                                .size(12.)
                                .color(muted),
                            );
                            ui.add_space(5.);
                        }
                        let (r, res) =
                            ui.allocate_exact_size(vec2(ui.available_width(), 38.), Sense::click());
                        let active = self.mode == i;
                        if active || res.hovered() {
                            ui.painter().rect_filled(
                                r,
                                9,
                                base.lerp_to_gamma(accent, if active { 0.14 } else { 0.06 }),
                            );
                        }
                        if active {
                            ui.painter().rect_filled(
                                Rect::from_center_size(
                                    r.left_center() + vec2(2., 0.),
                                    vec2(3., 18.),
                                ),
                                2,
                                accent,
                            );
                        }
                        let color = if active { accent } else { ink };
                        let c = r.left_center() + vec2(19., 0.);
                        let pen = Stroke::new(1.4, color);
                        if i == 5 || i == 3 || i == 6 {
                            ui.painter().circle_stroke(c, 7., pen);
                            if i == 5 {
                                ui.painter()
                                    .line_segment([c - vec2(4., 0.), c + vec2(-1., 3.)], pen);
                                ui.painter()
                                    .line_segment([c + vec2(-1., 3.), c + vec2(4., -3.)], pen);
                            }
                            if i == 6 {
                                ui.painter().hline(c.x - 3. ..=c.x + 3., c.y, pen);
                            }
                        } else {
                            ui.painter().rect_stroke(
                                Rect::from_center_size(c, vec2(15., 14.)),
                                3,
                                pen,
                                StrokeKind::Inside,
                            );
                            ui.painter().hline(c.x - 7. ..=c.x + 7., c.y - 3., pen);
                            for dx in [-4., 4.] {
                                ui.painter().vline(c.x + dx, c.y - 9. ..=c.y - 6., pen);
                            }
                            if i < 3 {
                                ui.painter().circle_filled(
                                    c + vec2((i as f32 - 1.) * 3., 2.),
                                    1.6,
                                    color,
                                );
                            }
                        }
                        ui.painter().text(
                            c + vec2(18., 0.),
                            Align2::LEFT_CENTER,
                            labels[i],
                            FontId::proportional(14.),
                            color,
                        );
                        if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                            self.mode = i;
                            if self.editing && self.index.is_none() {
                                self.plan = match i {
                                    0..=2 => (Local::now().date_naive()
                                        + chrono::Days::new(i as u64))
                                    .to_string(),
                                    6 => String::new(),
                                    4 => self.date.clone(),
                                    _ => today.clone(),
                                };
                            }
                        }
                    }
                });
            let pad = if main.width() < 520. { 18. } else { 30. };
            let mut content = ui.new_child(UiBuilder::new().max_rect(main.shrink2(vec2(pad, 22.))));
            let ui = &mut content;
            ui.set_clip_rect(main.shrink(8.));
            ui.spacing_mut().item_spacing = vec2(10., 10.);
            ui.spacing_mut().interact_size.y = 34.;
            ui.visuals_mut().extreme_bg_color = base;
            let primary = |label: &str| {
                Button::new(RichText::new(label.to_owned()).size(14.).color(base))
                    .fill(accent)
                    .stroke(Stroke::NONE)
                    .corner_radius(9)
                    .min_size(vec2(100., 38.))
            };
            if self.editing {
                let new = self.index.is_none();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(if new { "新建待办" } else { "编辑待办" })
                            .font(FontId::new(22., FontFamily::Name("yahei".into())))
                            .extra_letter_spacing(0.9),
                    );
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add(Button::new("返回清单").frame(false)).clicked() {
                            self.editing = false;
                        }
                    });
                });
                ui.add_space(3.);
                ui.separator();
                let bottom = ui.max_rect().bottom() - 44.;

                ScrollArea::vertical()
                    .id_salt(("task-editor", self.index))
                    .max_height((bottom - ui.cursor().top() - 12.).max(90.))
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        ui.add_space(5.);
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("任务内容").size(14.).strong());
                            if new {
                                ui.label(
                                    RichText::new("每行一条，可批量添加").size(12.).color(muted),
                                );
                            }
                        });
                        let title = ui.add(
                            TextEdit::multiline(&mut self.title)
                                .id_salt("task-title")
                                .font(FontId::proportional(16.))
                                .margin(Margin::symmetric(13, 12))
                                .hint_text("接下来要做什么？")
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                        if self.focus_editor {
                            title.request_focus();
                            self.focus_editor = false;
                        }
                        ui.add_space(6.);
                        ui.label(RichText::new("备注").size(14.).strong());
                        ui.add(
                            TextEdit::multiline(&mut self.notes)
                                .margin(Margin::symmetric(13, 12))
                                .font(FontId::proportional(14.))
                                .hint_text("补充说明、链接或其他细节")
                                .desired_rows(4)
                                .desired_width(f32::INFINITY),
                        );
                        ui.add_space(6.);
                        ui.label(RichText::new("计划日期").size(14.).strong());
                        ui.horizontal_wrapped(|ui| {
                            ui.add(
                                TextEdit::singleline(&mut self.plan)
                                    .hint_text("YYYY-MM-DD")
                                    .desired_width(110.)
                                    .margin(Margin::symmetric(10, 9)),
                            );
                            for (name, date) in [
                                ("今天", today.clone()),
                                (
                                    "明天",
                                    (Local::now().date_naive() + chrono::Days::new(1)).to_string(),
                                ),
                                ("未安排", String::new()),
                            ] {
                                if ui.selectable_label(self.plan == date, name).clicked() {
                                    self.plan = date;
                                }
                            }
                        });
                    });
                let mut footer = ui.new_child(
                    UiBuilder::new()
                        .max_rect(Rect::from_min_max(
                            pos2(ui.max_rect().left(), bottom),
                            ui.max_rect().max,
                        ))
                        .layout(Layout::right_to_left(Align::Center)),
                );
                let save = footer.add(primary("保存待办")).clicked();
                if footer
                    .add(Button::new("取消").min_size(vec2(74., 38.)))
                    .clicked()
                {
                    self.editing = false;
                }
                if save {
                    self.save(db)?;
                    if new || self.mode != 5 {
                        if self.plan.is_empty() {
                            self.mode = 6;
                        } else if self.mode >= 5
                            || (self.mode != 3
                                && !(self.mode == 0 && self.plan <= today)
                                && self.date != self.plan)
                        {
                            self.date = self.plan.clone();
                            self.mode = if self.plan == today {
                                0
                            } else if self.plan
                                == (Local::now().date_naive() + chrono::Days::new(1)).to_string()
                            {
                                1
                            } else {
                                4
                            };
                        }
                    }
                }
                return Ok(false);
            }
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(labels[self.mode])
                        .font(FontId::new(21., FontFamily::Name("yahei".into())))
                        .extra_letter_spacing(0.9),
                );
                ui.label(RichText::new(format!("{} 项", visible.len())).color(muted));
                if self.undo.is_some() {
                    undo = ui.link("撤销").clicked();
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui.add(primary("＋ 新建待办")).clicked() {
                        self.add(String::new());
                    }
                });
            });
            if self.mode == 4 {
                ui.add(
                    TextEdit::singleline(&mut self.date)
                        .desired_width(120.)
                        .margin(Margin::same(8)),
                );
            } else if self.mode == 0 {
                ui.label(
                    RichText::new(
                        Local::now()
                            .format("%Y 年 %-m 月 %-d 日    ·    含逾期事项")
                            .to_string(),
                    )
                    .color(muted),
                );
            }
            ui.separator();
            let height = ui.available_height().max(60.);
            ScrollArea::vertical()
                .id_salt(("full-list", self.mode))
                .max_height(height)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if visible.is_empty() {
                        let c = ui.available_rect_before_wrap().center();
                        let p = ui.painter();
                        p.circle_filled(c - vec2(0., 32.), 30., base.lerp_to_gamma(accent, 0.09));
                        super::home::draw_tool(
                            p,
                            Rect::from_center_size(c - vec2(0., 32.), vec2(44., 44.)),
                            7,
                            accent,
                        );
                        p.text(
                            c + vec2(0., 21.),
                            Align2::CENTER_CENTER,
                            if self.mode == 5 {
                                "还没有已完成的待办"
                            } else {
                                "当前清单暂无待办"
                            },
                            FontId::proportional(16.),
                            muted,
                        );
                    }
                    for i in visible {
                        let row = &self.items[i];
                        let mut open = false;
                        Frame::new()
                            .fill(base.gamma_multiply(0.86))
                            .inner_margin(Margin::symmetric(14, 12))
                            .corner_radius(11)
                            .show(ui, |ui| {
                                ui.set_min_width(ui.available_width());
                                ui.horizontal_top(|ui| {
                                    let mut done = !row["completedAt"].is_null();
                                    ui.spacing_mut().icon_width = 19.;
                                    if ui.checkbox(&mut done, "").changed() {
                                        change = Some((
                                            i,
                                            "completedAt",
                                            if done { json!(now()) } else { Value::Null },
                                        ));
                                    }
                                    ui.allocate_ui_with_layout(
                                        vec2(ui.available_width() - 68., 32.),
                                        Layout::top_down(Align::Min),
                                        |ui| {
                                            ui.set_min_width(ui.available_width());
                                            ui.spacing_mut().item_spacing.y = 7.;
                                            let mut job = egui::text::LayoutJob::default();
                                            job.append(
                                                row["title"].as_str().unwrap_or(""),
                                                0.,
                                                egui::TextFormat {
                                                    font_id: FontId::proportional(16.),
                                                    line_height: Some(24.),
                                                    color: if done { muted } else { ink },
                                                    ..Default::default()
                                                },
                                            );
                                            open = ui
                                                .add(Label::new(job).wrap().sense(Sense::click()))
                                                .on_hover_cursor(CursorIcon::PointingHand)
                                                .clicked();
                                            if let Some(note) =
                                                row["notes"].as_str().filter(|n| !n.is_empty())
                                            {
                                                ui.label(RichText::new(note).color(muted));
                                            }
                                            let d = row["plannedDate"].as_str().unwrap_or("未安排");
                                            let late = !done && d < today.as_str();
                                            ui.label(
                                                RichText::new(if late {
                                                    format!("已逾期 · {d}")
                                                } else {
                                                    d.to_owned()
                                                })
                                                .size(12.)
                                                .color(if late {
                                                    if ui.visuals().dark_mode {
                                                        Color32::LIGHT_RED
                                                    } else {
                                                        Color32::from_rgb(175, 73, 40)
                                                    }
                                                } else {
                                                    muted
                                                }),
                                            );
                                        },
                                    );
                                    if ui
                                        .add(
                                            Button::new(RichText::new("删除").color(muted))
                                                .frame(false),
                                        )
                                        .clicked()
                                    {
                                        change = Some((i, "deletedAt", json!(now())));
                                    }
                                });
                            });
                        if open {
                            self.edit(i);
                        }
                    }
                });
        }
        if let Some((i, k, v)) = change {
            let mut items = self.items.clone();
            items[i][k] = v;
            items[i]["updatedAt"] = json!(now());
            self.commit(db, items)?
        }
        if undo {
            if let Some(old) = self.undo.clone() {
                self.commit(db, old)?;
                self.undo = None;
            }
        }
        Ok(more)
    }
}
