use super::*;
use std::time::Instant;
struct Done {
    generation: u64,
    result: Result<String, String>,
    validate: bool,
    repeated: usize,
}
pub struct Work {
    pub input: String,
    output: String,
    undo: Option<String>,
    generation: u64,
    tx: Sender<Done>,
    rx: Receiver<Done>,
    indent: usize,
    size: f32,
    wrap: bool,
    deadline: Option<Instant>,
    busy: bool,
    status: String,
}
impl Default for Work {
    fn default() -> Self {
        let (tx, rx) = mpsc::channel();
        Self {
            input: String::new(),
            output: String::new(),
            undo: None,
            generation: 0,
            tx,
            rx,
            indent: 2,
            size: 14.,
            wrap: false,
            deadline: None,
            busy: false,
            status: "输入文本后自动校验".into(),
        }
    }
}
impl Work {
    pub fn replace(&mut self, value: String) {
        self.undo = Some(std::mem::replace(&mut self.input, value));
        self.changed();
    }
    fn changed(&mut self) {
        self.generation += 1;
        self.output.clear();
        self.deadline = None;
        if self.input.is_empty() {
            self.status = "输入文本后自动校验".into()
        } else if self.input.chars().count() <= 100000 {
            self.deadline = Some(Instant::now() + Duration::from_millis(250));
            self.status = "等待校验".into()
        } else {
            self.status = "大文本请点击校验".into()
        }
    }
    fn run(&mut self, ctx: Context, mode: &'static str) {
        if self.busy {
            return;
        }
        self.deadline = None;
        self.busy = true;
        self.status = "正在处理…".into();
        let generation = self.generation;
        let data = self.input.clone();
        let tx = self.tx.clone();
        thread::spawn(move || {
            let result = convert::json(&data, mode);
            let repeated = if result.is_ok() && !matches!(mode, "转义" | "反转义") {
                convert::duplicates(&data)
            } else {
                0
            };
            let _ = tx.send(Done {
                generation,
                result,
                validate: mode == "校验",
                repeated,
            });
            ctx.request_repaint()
        });
    }
    pub fn show(&mut self, ui: &mut Ui) {
        if let Ok(done) = self.rx.try_recv() {
            self.busy = false;
            if self.generation == done.generation {
                match done.result {
                    Ok(v) => {
                        if !done.validate {
                            self.output = v
                        }
                        self.status = if done.repeated > 0 {
                            format!("发现 {} 个重复键，已保留", done.repeated)
                        } else {
                            "处理成功".into()
                        }
                    }
                    Err(e) => {
                        self.output.clear();
                        self.status = e
                    }
                }
            }
        }
        let ctx = ui.ctx().clone();
        let mut action = None;
        ui.horizontal_wrapped(|ui| {
            for (name, mode) in [
                (
                    "格式化",
                    if self.indent == 2 {
                        "2 空格"
                    } else {
                        "4 空格"
                    },
                ),
                ("压缩", "压缩"),
                ("校验", "校验"),
                ("字符串转义", "转义"),
                ("反转义一层", "反转义"),
            ] {
                if ui.add_enabled(!self.busy, Button::new(name)).clicked() {
                    action = Some(mode)
                }
            }
            ui.separator();
            ui.label("缩进");
            ui.selectable_value(&mut self.indent, 2, "2 空格");
            ui.selectable_value(&mut self.indent, 4, "4 空格");
            ui.label("字号");
            ui.add(DragValue::new(&mut self.size).range(12.0..=22.0));
            ui.checkbox(&mut self.wrap, "自动换行");
        });
        if ctx.input(|i| i.modifiers.ctrl && i.key_pressed(Key::Enter)) {
            action = Some(if self.indent == 2 {
                "2 空格"
            } else {
                "4 空格"
            })
        }
        if self.deadline.is_some_and(|t| Instant::now() >= t) && action.is_none() {
            action = Some("校验")
        }
        if self.deadline.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100))
        }
        if let Some(mode) = action {
            self.run(ctx.clone(), mode)
        }
        ui.columns(2, |cols| {
            for (i, ui) in cols.iter_mut().enumerate() {
                card(ui).show(ui, |ui| {
                    ui.set_min_size(ui.available_size());
                    ui.horizontal_wrapped(|ui| {
                        if i == 0 {
                            ui.heading("输入");
                            if ui.button("读剪贴板").clicked() {
                                self.replace(paste())
                            }
                            if ui.button("示例").clicked() {
                                self.replace(
                                    r#"{"name":"张三","id":9007199254740993,"enabled":true}"#
                                        .into(),
                                )
                            }
                            if ui.button("清空").clicked() {
                                self.replace(String::new())
                            }
                            if ui
                                .add_enabled(self.undo.is_some(), Button::new("撤销替换"))
                                .clicked()
                            {
                                self.input = self.undo.take().unwrap_or_default();
                                self.changed()
                            }
                        } else {
                            ui.heading("结果");
                            if ui.button("复制结果").clicked() {
                                ctx.copy_text(self.output.clone())
                            }
                            if ui.button("替换输入").clicked() && !self.output.is_empty() {
                                self.replace(self.output.clone())
                            }
                        }
                    });
                    ui.separator();
                    let h = ui.available_height() - 30.;
                    let area = if self.wrap {
                        ScrollArea::vertical()
                    } else {
                        ScrollArea::both()
                    };
                    let changed = area
                        .id_salt(("json", i))
                        .max_height(h)
                        .auto_shrink([false, false])
                        .show(ui, |ui| {
                            let width = ui.available_width();
                            let mut result = self.output.as_str();
                            let text: &mut dyn TextBuffer =
                                if i == 0 { &mut self.input } else { &mut result };
                            let edit = TextEdit::multiline(text)
                                .font(FontId::monospace(self.size))
                                .frame(false)
                                .desired_rows(28)
                                .desired_width(if self.wrap { width } else { f32::INFINITY });
                            ui.add(edit).changed()
                        })
                        .inner;
                    if changed && i == 0 {
                        self.changed()
                    }
                    ui.small(if i == 0 {
                        format!("{} 字符", self.input.chars().count())
                    } else {
                        "保留数字精度、键顺序与重复键".into()
                    });
                });
            }
        });
    }
    pub fn message(&self) -> &str {
        &self.status
    }
}
