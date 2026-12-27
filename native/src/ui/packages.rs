use super::*;
use std::collections::VecDeque;
#[derive(Default)]
pub struct Packages {
    pub query: String,
    tab: usize,
    rows: Vec<Vec<String>>,
    output: String,
    log: String,
    pending: Option<(&'static str, String)>,
    running: Option<(&'static str, String)>,
    queue: VecDeque<(&'static str, String)>,
}
fn parse(text: &str) -> Vec<Vec<String>> {
    let mut lines = text.split(['\n', '\r']).filter(|l| !l.trim().is_empty());
    let Some(header) = lines.by_ref().find(|l| {
        l.split_whitespace()
            .any(|word| word.eq_ignore_ascii_case("id"))
            && (l.contains("Version") || l.contains("版本"))
    }) else {
        return vec![];
    };
    let mut starts = vec![];
    let mut last = true;
    for (n, c) in header.char_indices() {
        if last && !c.is_whitespace() {
            starts.push(width(&header[..n]))
        }
        last = c.is_whitespace()
    }
    if starts.len() < 3 {
        return vec![];
    }
    lines
        .skip_while(|s| s.trim_start().starts_with("---"))
        .filter_map(|line| {
            let mut fields = vec![String::new(); starts.len()];
            let mut column = 0;
            let mut x = 0;
            for c in line.chars() {
                if column + 1 < starts.len() && x >= starts[column + 1] {
                    column += 1
                }
                fields[column].push(c);
                x += if c.is_ascii() { 1 } else { 2 };
            }
            let row: Vec<_> = fields.into_iter().map(|s| s.trim().to_string()).collect();
            (!row[1].is_empty() && !row[2].is_empty()).then_some(row)
        })
        .collect()
}
fn width(v: &str) -> usize {
    v.chars().map(|c| if c.is_ascii() { 1 } else { 2 }).sum()
}
impl Packages {
    pub fn enqueue(&mut self, ctx: &Context, tx: &Sender<Event>, verb: &'static str, q: String) {
        if self.running.is_some() {
            self.queue.push_back((verb, q));
            return;
        }
        self.log.push_str(&format!(
            "\n{}   winget {verb} {q}\n",
            Local::now().format("%T")
        ));
        self.running = Some((verb, q.clone()));
        desktop::winget(ctx.clone(), tx.clone(), verb, q);
    }
    pub fn complete(&mut self, ctx: &Context, tx: &Sender<Event>, s: String) {
        self.log.push_str(&s);
        if let Some((verb, _)) = self.running.take() {
            if matches!(verb, "list" | "search" | "upgrade" | "show") {
                self.rows = parse(&s);
                self.output = s
            }
        }
        if let Some((verb, q)) = self.queue.pop_front() {
            self.enqueue(ctx, tx, verb, q)
        }
    }
    pub fn open(&mut self, ctx: &Context, tx: &Sender<Event>, updates: bool, q: String) {
        self.query = q;
        self.tab = if updates {
            1
        } else if self.query.is_empty() {
            0
        } else {
            2
        };
        self.refresh(ctx, tx)
    }
    fn refresh(&mut self, ctx: &Context, tx: &Sender<Event>) {
        if self.tab == 3 {
            return;
        }
        self.rows.clear();
        self.output.clear();
        let verb = ["list", "upgrade", "search"][self.tab];
        if self.tab == 2 && self.query.trim().is_empty() {
            return;
        }
        self.enqueue(
            ctx,
            tx,
            verb,
            if self.tab == 2 {
                self.query.trim().to_string()
            } else {
                String::new()
            },
        )
    }
    pub fn show(&mut self, ui: &mut Ui, tx: &Sender<Event>) {
        let ctx = ui.ctx().clone();
        let labels = ["已安装软件", "可用更新", "发现软件", "任务记录"];
        let r = ui.available_rect_before_wrap();
        let mut nav = ui.new_child(
            UiBuilder::new().max_rect(Rect::from_min_max(r.min, pos2(r.left() + 175., r.bottom()))),
        );
        card(&nav)
            .fill(ui.visuals().panel_fill.gamma_multiply(0.65))
            .show(&mut nav, |ui| {
                ui.set_min_size(ui.available_size());
                ui.heading("软件管理");
                ui.weak("POWERED BY WINGET");
                ui.add_space(15.);
                for (i, name) in labels.iter().enumerate() {
                    if i == 3 {
                        ui.separator();
                    }
                    if ui
                        .add_sized(
                            [ui.available_width(), 38.],
                            Button::new(*name).selected(self.tab == i),
                        )
                        .clicked()
                    {
                        self.tab = i;
                        self.query.clear();
                        self.refresh(&ctx, tx)
                    }
                }
                ui.add_space(28.);
                ui.small(format!("等待执行  {}  项", self.queue.len()));
                if let Some((verb, q)) = &self.running {
                    ui.spinner();
                    ui.label(format!("{verb} {q}"));
                }
                ui.weak("返回首页后任务继续执行");
            });
        let mut content = ui.new_child(
            UiBuilder::new().max_rect(Rect::from_min_max(r.min + vec2(190., 0.), r.max)),
        );
        let ui = &mut content;
        ui.horizontal(|ui| {
            ui.heading(labels[self.tab]);
            if self.tab != 3 && ui.button("刷新列表").clicked() {
                self.refresh(&ctx, tx)
            }
        });
        if self.tab == 3 {
            card(ui).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                ScrollArea::both().stick_to_bottom(true).show(ui, |ui| {
                    ui.monospace(&self.log);
                });
            });
            return;
        }
        ui.horizontal(|ui| {
            let edit = ui.add(
                TextEdit::singleline(&mut self.query)
                    .desired_width(ui.available_width() - 80.)
                    .hint_text("筛选软件名称或包 ID…"),
            );
            if ui.button("查询").clicked()
                || edit.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter))
            {
                self.refresh(&ctx, tx)
            }
        });
        if let Some((verb, q)) = self.pending.clone() {
            ui.horizontal_wrapped(|ui| {
                ui.label(format!("确认执行 winget {verb} --id {q} --exact？"));
                if ui.button("确认执行").clicked() {
                    self.pending = None;
                    self.enqueue(&ctx, tx, verb, q);
                    self.tab = 3;
                }
                if ui.button("取消").clicked() {
                    self.pending = None
                }
            });
        }
        let mut info = None;
        card(ui).show(ui, |ui| {
            ui.set_min_size(ui.available_size());
            ScrollArea::vertical().show(ui, |ui| {
                if self.rows.is_empty() {
                    if self.running.is_some() {
                        ui.spinner();
                    } else if self.output.is_empty() {
                        ui.weak("输入软件名称后查询");
                    } else {
                        ui.monospace(&self.output);
                    }
                }
                for row in &self.rows {
                    let q = self.query.trim().to_lowercase();
                    if self.tab != 2 && !row.join(" ").to_lowercase().contains(&q) {
                        continue;
                    }
                    let key = &row[1];
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.set_width((ui.available_width() - 185.).max(140.));
                            ui.label(RichText::new(&row[0]).strong());
                            ui.weak(format!("{}   ·   {}", key, row[2..].join("   ")));
                        });
                        if !key.starts_with('-')
                            && !key.contains('…')
                            && !key.chars().any(char::is_whitespace)
                        {
                            if ui.button("详情").clicked() {
                                info = Some(key.clone())
                            }
                            if key.to_lowercase().contains("dotnet") {
                                ui.small("请在系统设置管理 .NET");
                            } else if self.tab < 3
                                && ui.button(["卸载", "更新", "安装"][self.tab]).clicked()
                            {
                                self.pending = Some((
                                    ["uninstall", "upgrade", "install"][self.tab],
                                    key.clone(),
                                ))
                            }
                        }
                    });
                    ui.separator();
                }
            });
        });
        if let Some(key) = info {
            self.enqueue(&ctx, tx, "show", key);
            self.tab = 3
        }
    }
}
#[test]
fn parse_package() {
    let rows = parse("Name     Id       Version\n-------------------------\nTest     Acme.A   1.0");
    assert_eq!(rows[0][1], "Acme.A");
    let cn = parse("名称     ID       版本\r\n----------------------\r\n测试     Acme.B   1.1");
    assert_eq!(cn[0][1], "Acme.B");
}
