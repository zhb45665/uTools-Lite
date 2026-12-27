use super::*;
pub(super) fn icon(i: usize) -> RichText {
    let symbol = symbol(i);
    RichText::new(symbol).font(FontId::new(16., FontFamily::Name("icons".into())))
}
fn symbol(i: usize) -> &'static str {
    [
        "￥", "\u{e8ef}", "{ }", "\u{e70b}", "\u{e8b9}", "\u{e72e}", "\u{e823}", "\u{e73a}",
        "\u{e7b8}", "译", "\u{e713}",
    ][i]
}
fn tool_tint(i: usize, dark: bool) -> Color32 {
    let [r, g, b] = [
        [100, 80, 139],
        [62, 91, 133],
        [47, 92, 164],
        [134, 89, 52],
        [34, 112, 116],
        [141, 67, 90],
        [68, 87, 128],
        [62, 106, 73],
        [88, 82, 147],
        [21, 102, 139],
        [75, 93, 120],
    ][i];
    let ink = Color32::from_rgb(r, g, b);
    if dark {
        ink.lerp_to_gamma(Color32::WHITE, 0.55)
    } else {
        ink
    }
}
pub(super) fn draw_tool(p: &Painter, r: Rect, i: usize, color: Color32) {
    let c = r.center();
    let pen = Stroke::new(1.45, color);
    if i == 4 {
        for x in [-1., 1.] {
            for y in [-1., 1.] {
                let corner = c + vec2(x * 7., y * 7.);
                p.line_segment([corner, corner - vec2(4. * x, 0.)], pen);
                p.line_segment([corner, corner - vec2(0., 4. * y)], pen);
            }
        }
        p.text(
            c,
            Align2::CENTER_CENTER,
            "T",
            FontId::new(12., FontFamily::Name("bold".into())),
            color,
        );
    } else if i == 3 {
        p.rect_stroke(
            Rect::from_center_size(c, vec2(13., 16.)),
            1,
            pen,
            StrokeKind::Inside,
        );
        for (y, w) in [(-4., 7.), (0., 7.), (4., 4.)] {
            let a = c + vec2(-3.5, y);
            p.line_segment([a, a + vec2(w, 0.)], pen);
        }
    } else {
        let family = if matches!(i, 0 | 2 | 9) {
            FontFamily::Proportional
        } else {
            FontFamily::Name("icons".into())
        };
        p.text(
            c,
            Align2::CENTER_CENTER,
            symbol(i),
            FontId::new(16., family),
            color,
        );
    }
}
impl App {
    fn execute(&mut self, ctx: &Context, a: Action) {
        let param = self
            .query
            .trim()
            .split_once(char::is_whitespace)
            .map_or("", |(_, s)| s.trim())
            .to_owned();
        match a {
            Action::Tool(i) => {
                match i {
                    0 if !param.is_empty() => self.amount = param,
                    2 if !param.is_empty() => self.json.replace(param),
                    6 if !param.is_empty() => self.time = param,
                    7 if !param.is_empty() => {
                        self.tasks.add(param);
                        if let Err(e) = self.tasks.save(&self.db) {
                            self.status = e;
                            return;
                        }
                        self.query.clear();
                        self.focus = true;
                        return;
                    }
                    9 if !param.is_empty() => self.translator.set(param),
                    8 => {
                        self.packages
                            .open(ctx, &self.tx, self.query.starts_with("软件更新"), param)
                    }
                    _ => {}
                }
                self.go(ctx, i)
            }
            Action::Copy(s) => {
                ctx.copy_text(s);
                self.status = "已复制计算结果".into()
            }
            Action::Open(p) => {
                if desktop::launch(p.as_os_str()) {
                    let record = self.use_history.entry(p.clone()).or_default();
                    record.0 = record.0.saturating_add(1);
                    record.1 = Local::now().timestamp();
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true))
                } else {
                    self.status = "打开失败".into()
                }
            }
            Action::Clip => self.scan(ctx, Job::Read(None)),
            Action::Capture => self.scan(ctx, Job::Capture),
        }
    }
    pub(super) fn home(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let rect = ui.max_rect();
        let secondary = muted(ui);
        let dark = ui.visuals().dark_mode;
        backdrop(ui);
        let mut action = None;
        let header = rect.shrink2(vec2(16., 12.));
        let header = Rect::from_min_size(header.min, vec2(header.width(), 52.));
        ui.painter().add(
            epaint::Shadow {
                offset: [0, 4],
                blur: 16,
                spread: 0,
                color: Color32::from_black_alpha(if dark { 36 } else { 18 }),
            }
            .as_shape(header, 17),
        );
        ui.painter()
            .rect_filled(header, 17, ui.visuals().panel_fill.gamma_multiply(0.8));
        ui.painter().rect_stroke(
            header,
            17,
            Stroke::new(1., self.accent.gamma_multiply(0.24)),
            StrokeKind::Inside,
        );
        let x = header.left() + 21.;
        let y = header.center().y;
        let stroke = Stroke::new(1.5, ui.visuals().text_color().gamma_multiply(0.7));
        ui.painter().circle_stroke(pos2(x, y - 2.), 6., stroke);
        ui.painter()
            .line_segment([pos2(x + 4., y + 2.), pos2(x + 10., y + 8.)], stroke);
        let drag = ui.interact(
            Rect::from_min_size(header.min, vec2(42., 52.)),
            Id::new("drag"),
            Sense::drag(),
        );
        if drag.drag_started() {
            ctx.send_viewport_cmd(ViewportCommand::StartDrag)
        }
        let field = Rect::from_min_max(
            header.min + vec2(44., 10.),
            header.max - vec2(if self.query.is_empty() { 58. } else { 94. }, 10.),
        );
        if !self.query.is_empty()
            && ui
                .put(
                    Rect::from_center_size(header.right_center() - vec2(65., 0.), vec2(26., 26.)),
                    Button::new("×").frame(false),
                )
                .on_hover_text("清空搜索  Esc")
                .clicked()
        {
            self.query.clear();
            self.focus = true;
            self.status.clear();
        }
        let input = ui.put(
            field,
            TextEdit::singleline(&mut self.query)
                .id(Id::new("launcher-query"))
                .font(FontId::proportional(16.))
                .frame(false)
                .hint_text(
                    RichText::new("搜索应用、文件或工具…")
                        .color(secondary)
                        .size(15.),
                )
                .vertical_align(Align::Center)
                .desired_width(field.width()),
        );
        if self.focus
            || ctx.input(|i| {
                i.events
                    .iter()
                    .any(|event| matches!(event, eframe::egui::Event::WindowFocused(true)))
            })
        {
            input.request_focus();
            self.focus = false
        }
        if input.changed() {
            self.page_limit = 20;
            self.excerpts.clear();
            let _ = self
                .text_index
                .send(crate::fulltext::Request::Find(self.query.clone()));
            self.local.clear();
            self.external.clear();
            let _ = self.files.send(self.query.clone());

            self.selected = 0;
            self.hits = search::find(&self.items, &self.query);
            self.status.clear()
        }
        if ui
            .put(
                Rect::from_center_size(header.right_center() - vec2(30., 0.), vec2(30., 30.)),
                Button::new(icon(SETTINGS)),
            )
            .on_hover_text("系统设置")
            .clicked()
        {
            action = Some(Action::Tool(SETTINGS))
        }
        let area = Rect::from_min_max(rect.min + vec2(27., 85.), rect.max - vec2(27., 48.));
        let mut body = ui.new_child(UiBuilder::new().max_rect(area));
        if self.query.trim().is_empty() {
            let split = area.bottom() - 188.;
            let mut tasks = body.new_child(
                UiBuilder::new()
                    .max_rect(Rect::from_min_max(area.min, pos2(area.right(), split - 8.))),
            );
            match self.tasks.show(&mut tasks, &self.db, true, self.accent) {
                Ok(true) => action = Some(Action::Tool(7)),
                Err(e) => self.status = e,
                _ => {}
            }
            let mut section = body.new_child(
                UiBuilder::new().max_rect(Rect::from_min_max(pos2(area.left(), split), area.max)),
            );

            let visible: Vec<_> = (0..SETTINGS)
                .filter(|i| {
                    self.settings["hidden"]
                        .as_array()
                        .is_none_or(|a| !a.contains(&json!(i)))
                })
                .collect();
            section.horizontal(|ui| {
                ui.label(
                    RichText::new("常用工具")
                        .color(heading_ink(ui))
                        .font(FontId::new(16., FontFamily::Name("yahei".into())))
                        .extra_letter_spacing(0.9),
                );
                ui.label(
                    RichText::new(format!("{} 项", visible.len()))
                        .size(12.)
                        .color(heading_ink(ui)),
                );
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if ui
                        .add(
                            Button::new(RichText::new("管理").size(12.).color(heading_ink(ui)))
                                .fill(ui.visuals().panel_fill.gamma_multiply(0.65))
                                .stroke(Stroke::NONE),
                        )
                        .clicked()
                    {
                        action = Some(Action::Tool(SETTINGS))
                    }
                });
            });
            ScrollArea::vertical()
                .id_salt("tools")
                .max_height(149.)
                .show(&mut section, |ui| {
                    let mut remaining = visible.as_slice();
                    while !remaining.is_empty() {
                        let n = if remaining.len() == 4 {
                            4
                        } else {
                            3.min(remaining.len())
                        };
                        let (row, tail) = remaining.split_at(n);
                        remaining = tail;
                        ui.horizontal(|ui| {
                            let columns = n.max(3) as f32;
                            let width = (ui.available_width() - (columns - 1.) * 8.) / columns;
                            for &i in row {
                                let (r, res) =
                                    ui.allocate_exact_size(vec2(width, 43.), Sense::click());
                                let base = ui.visuals().panel_fill;
                                let color = base.lerp_to_gamma(
                                    self.accent,
                                    if res.is_pointer_button_down_on() {
                                        0.16
                                    } else if res.hovered() {
                                        0.10
                                    } else {
                                        0.014
                                    },
                                );
                                ui.painter().add(
                                    epaint::Shadow {
                                        offset: [0, 2],
                                        blur: 6,
                                        spread: 0,
                                        color: Color32::from_black_alpha(if dark {
                                            30
                                        } else {
                                            14
                                        }),
                                    }
                                    .as_shape(r, 12),
                                );
                                ui.painter().rect_filled(r, 12, color);
                                ui.painter().rect_stroke(
                                    r,
                                    12,
                                    Stroke::new(
                                        1.,
                                        if res.hovered() {
                                            base.lerp_to_gamma(self.accent, 0.45)
                                        } else {
                                            ui.visuals().widgets.noninteractive.bg_stroke.color
                                        },
                                    ),
                                    StrokeKind::Inside,
                                );
                                let badge =
                                    Rect::from_min_size(r.min + vec2(10., 6.), vec2(31., 31.));
                                let ink = tool_tint(i, dark);
                                ui.painter().rect_filled(
                                    badge,
                                    8,
                                    base.lerp_to_gamma(ink, if dark { 0.16 } else { 0.1 }),
                                );
                                draw_tool(ui.painter(), badge, i, ink);
                                let color = if res.hovered() {
                                    self.accent
                                } else {
                                    ui.visuals().text_color()
                                };
                                let mut job = eframe::egui::text::LayoutJob::default();
                                job.append(
                                    TOOLS[i].0,
                                    0.,
                                    eframe::egui::TextFormat {
                                        font_id: FontId::new(14., FontFamily::Name("yahei".into())),
                                        extra_letter_spacing: 0.75,
                                        color,
                                        ..Default::default()
                                    },
                                );
                                let label = ui.painter().layout_job(job);
                                ui.painter().galley(
                                    r.left_center() + vec2(51., -label.size().y / 2.),
                                    label,
                                    color,
                                );
                                if res
                                    .on_hover_cursor(CursorIcon::PointingHand)
                                    .on_hover_text(TOOLS[i].2)
                                    .clicked()
                                {
                                    action = Some(Action::Tool(i))
                                }
                            }
                        });
                    }
                });
        } else {
            let down = ctx.input(|i| i.key_pressed(Key::ArrowDown));
            let up = ctx.input(|i| i.key_pressed(Key::ArrowUp));
            if down {
                self.selected = (self.selected + 1).min(self.hits.len().saturating_sub(1))
            }
            if up {
                self.selected = self.selected.saturating_sub(1)
            }
            if ctx.input(|i| i.key_pressed(Key::Enter)) {
                action = self.hits.get(self.selected).map(|v| v.1.clone())
            }
            let query = crate::query::Query::parse(&self.query);
            self.page_limit = self.page_limit.max(self.selected + 1);
            if self.hits.is_empty() {
                if query.body && self.scopes.is_empty() {
                    body.label("全文检索尚未选择目录");
                    if body.button("前往设置").clicked() {
                        action = Some(Action::Tool(SETTINGS));
                    }
                } else if query.images && !self.index_images {
                    body.label("请在设置中启用图片文字识别");
                } else if query.body {
                    body.label(format!("暂无匹配正文  ·  {}", self.index_state));
                } else {
                    body.label("没有找到结果");
                }
            }
            ScrollArea::vertical().show(&mut body, |ui| {
                for (i, Item(name, a)) in self.hits.iter().take(self.page_limit).enumerate() {
                    let snippet = if let Action::Open(path) = a {
                        self.excerpts.get(path).filter(|s| !s.is_empty())
                    } else {
                        None
                    };
                    let info = match a {
                        Action::Open(p) => format!(
                            "{}  ·  {}",
                            if snippet.is_some() {
                                "正文"
                            } else if self.excerpts.contains_key(p) {
                                "拼音"
                            } else if self.items.iter().any(|it| it.1 == *a) {
                                "应用"
                            } else {
                                "文件"
                            },
                            p.display()
                        ),
                        Action::Tool(n) => TOOLS[*n].2.into(),
                        Action::Capture => "框选屏幕区域并识别".into(),
                        Action::Clip => "识别已复制的图片".into(),
                        Action::Copy(_) => "计算器".into(),
                    };
                    let (row, r) = ui.allocate_exact_size(
                        vec2(
                            ui.available_width() - 5.,
                            if snippet.is_some() { 72. } else { 52. },
                        ),
                        Sense::click(),
                    );
                    let r = r.on_hover_cursor(CursorIcon::PointingHand);
                    let active = i == self.selected;
                    let base = ui.visuals().panel_fill;
                    let color = if active {
                        base.lerp_to_gamma(self.accent, 0.12)
                    } else if r.hovered() {
                        base.lerp_to_gamma(self.accent, 0.05)
                    } else {
                        base.gamma_multiply(0.75)
                    };
                    let p = ui.painter();
                    p.rect_filled(row, 10, color);
                    if active {
                        p.rect_stroke(
                            row,
                            10,
                            Stroke::new(1., base.lerp_to_gamma(self.accent, 0.46)),
                            StrokeKind::Inside,
                        );
                    }
                    let badge =
                        Rect::from_center_size(row.left_center() + vec2(26., 0.), vec2(32., 32.));
                    let tool = match a {
                        Action::Tool(n) => Some(*n),
                        Action::Capture | Action::Clip => Some(4),
                        Action::Copy(_) => Some(1),
                        _ => None,
                    };
                    let ink = tool.map_or(self.accent, |n| tool_tint(n, dark));
                    p.rect_filled(badge, 8, base.lerp_to_gamma(ink, 0.1));
                    if let Some(n) = tool {
                        draw_tool(p, badge, n, ink)
                    } else {
                        p.text(
                            badge.center(),
                            Align2::CENTER_CENTER,
                            "\u{e8a5}",
                            FontId::new(16., FontFamily::Name("icons".into())),
                            ink,
                        );
                    }
                    let mut t = ui.new_child(UiBuilder::new().max_rect(Rect::from_min_max(
                        row.min + vec2(53., 6.),
                        row.max - vec2(18., 4.),
                    )));
                    t.spacing_mut().item_spacing.y = if snippet.is_some() { 4. } else { 2. };
                    t.add(
                        Label::new(super::search_view::highlight(
                            name,
                            &query.terms,
                            heading_ink(ui),
                            self.accent,
                            14.,
                        ))
                        .truncate()
                        .sense(Sense::hover()),
                    );
                    t.add(
                        Label::new(RichText::new(&info).small().color(muted(ui)))
                            .truncate()
                            .sense(Sense::hover()),
                    );
                    if let Some(text) = snippet {
                        t.add(
                            Label::new(super::search_view::highlight(
                                text,
                                &query.terms,
                                ui.visuals().text_color(),
                                self.accent,
                                13.,
                            ))
                            .truncate()
                            .sense(Sense::hover()),
                        );
                    }
                    if i == self.selected && (down || up) {
                        r.scroll_to_me(None)
                    }
                    if r.clicked() {
                        action = Some(a.clone())
                    }
                    if let Action::Open(path) = a {
                        r.clone().on_hover_ui(|ui| {
                            ui.label(path.display().to_string());
                            if let Some(s) = snippet {
                                ui.separator();
                                ui.label(s);
                            }
                        });
                        r.context_menu(|ui| {
                            if ui.button("定位文件").clicked() {
                                desktop::locate(path);
                                ui.close_menu()
                            }
                        });
                    }
                }
                if self.page_limit < self.hits.len()
                    && ui
                        .button(format!(
                            "加载更多  ·  已显示 {} / {}",
                            self.page_limit,
                            self.hits.len()
                        ))
                        .clicked()
                {
                    self.page_limit += 20;
                }
            });
        }
        let footer = Rect::from_min_max(rect.left_bottom() - vec2(0., 39.), rect.max);
        ui.painter()
            .rect_filled(footer, 0, ui.visuals().panel_fill.gamma_multiply(0.64));
        let mut bar = ui.new_child(
            UiBuilder::new()
                .max_rect(footer.shrink2(vec2(16., 4.)))
                .layout(Layout::left_to_right(Align::Center)),
        );
        bar.visuals_mut().override_text_color = Some(secondary);
        bar.spacing_mut().interact_size.y = 18.;
        bar.spacing_mut().item_spacing.x = 5.;
        for (key, label) in [
            ("↑ ↓", "选择"),
            ("Enter", "打开"),
            (
                "Esc",
                if self.query.is_empty() {
                    "隐藏"
                } else {
                    "清空"
                },
            ),
        ] {
            Frame::new()
                .inner_margin(Margin::symmetric(5, 2))
                .corner_radius(4)
                .stroke(bar.visuals().widgets.noninteractive.bg_stroke)
                .fill(bar.visuals().panel_fill)
                .show(&mut bar, |ui| {
                    ui.small(key);
                });
            bar.small(label);
            bar.add_space(4.);
        }
        bar.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if !self.query.is_empty() && crate::query::Query::parse(&self.query).body {
                ui.small(&self.index_state);
            } else if !self.hot_message.is_empty() && self.status.is_empty() {
                ui.small(&self.hot_message);
            } else if self.status.is_empty() {
                let online = self.es;
                ui.small(if online {
                    if self.query.is_empty() {
                        format!("Everything SDK · {}", self.index_state)
                    } else {
                        format!("Everything SDK · {} ms", self.elapsed)
                    }
                } else {
                    format!("本地索引  {} 项", self.items.len() + self.file_count)
                });
                let (dot, _) = ui.allocate_exact_size(vec2(8., 8.), Sense::hover());
                ui.painter().circle_filled(
                    dot.center(),
                    3.,
                    if online {
                        if dark {
                            Color32::from_rgb(100, 218, 187)
                        } else {
                            Color32::from_rgb(16, 131, 108)
                        }
                    } else {
                        self.accent
                    },
                );
            } else {
                ui.label(RichText::new(&self.status).small());
            }
        });
        if let Some(a) = action {
            self.execute(&ctx, a)
        }
    }
}
pub(super) fn backdrop(ui: &Ui) {
    let rect = ui.max_rect();
    let mut mesh = Mesh::default();
    let dark = ui.visuals().dark_mode;
    let colors = if dark {
        [[31, 38, 55], [33, 78, 105], [65, 49, 100]]
    } else {
        [[225, 235, 249], [164, 219, 255], [201, 186, 250]]
    };
    let [base, blue, violet] = colors.map(|[r, g, b]| Color32::from_rgb(r, g, b));
    for y in 0..=16u32 {
        for x in 0..=24u32 {
            let uv = vec2(x as f32 / 24., y as f32 / 16.);
            let glow = |a, b| (-5.0 * (uv - vec2(a, b)).length_sq()).exp();
            let color = base
                .lerp_to_gamma(blue, glow(0.82, 0.06))
                .lerp_to_gamma(violet, glow(0.04, 0.93));
            mesh.colored_vertex(rect.min + uv * rect.size(), color);
            let i = y * 25 + x;
            if x > 0 && y > 0 {
                mesh.add_triangle(i - 26, i - 25, i);
                mesh.add_triangle(i - 26, i, i - 1);
            }
        }
    }
    ui.painter().add(mesh);
}
