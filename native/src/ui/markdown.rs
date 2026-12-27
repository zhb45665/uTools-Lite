use super::*;
use eframe::egui::text::{CCursor, CCursorRange};
use egui_commonmark::{CommonMarkCache, CommonMarkViewer};
#[derive(Default)]
pub struct Editor {
    preview: bool,
    toc: bool,
    cache: CommonMarkCache,
    range: Option<std::ops::Range<usize>>,
    jump: Option<usize>,
    revision: u64,
}
fn insert(
    body: &mut String,
    selection: Option<std::ops::Range<usize>>,
    pre: &str,
    post: &str,
) -> std::ops::Range<usize> {
    let n = body.chars().count();
    let r = selection.unwrap_or(n..n);
    let start = r.start.min(n);
    let byte = |idx| body.char_indices().nth(idx).map_or(body.len(), |(i, _)| i);
    let (lo, hi) = (byte(start), byte(r.end.min(n)));
    let selected = if lo == hi { "文字" } else { &body[lo..hi] };
    let replacement = format!("{pre}{selected}{post}");
    let a = start + pre.chars().count();
    let b = a + selected.chars().count();
    body.replace_range(lo..hi, &replacement);
    a..b
}
impl Editor {
    pub fn reset(&mut self) {
        self.revision += 1;
        self.preview = false;
        self.range = None;
        self.jump = None;
        self.cache = CommonMarkCache::default()
    }
    pub fn show(&mut self, ui: &mut Ui, body: &mut String) -> bool {
        let mut changed = false;
        let mut locate = false;
        let text_id = Id::new(("md-editor", self.revision));
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 5.;
            ui.spacing_mut().button_padding.x = 7.;
            if ui
                .button(if self.preview { "编辑" } else { "预览" })
                .clicked()
            {
                self.preview = !self.preview
            }
            ui.toggle_value(&mut self.toc, "目录");
            if !self.preview {
                for (label, prefix, suffix) in [
                    ("# 标题", "# ", ""),
                    ("##", "## ", ""),
                    ("B", "**", "**"),
                    ("I", "*", "*"),
                    ("U", "<u>", "</u>"),
                    ("删除线", "~~", "~~"),
                    ("• 列表", "- ", ""),
                    ("1. 列表", "1. ", ""),
                    ("引用", "> ", ""),
                    ("代码", "`", "`"),
                ] {
                    let shortcut = match label {
                        "B" => ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::B)),
                        "I" => ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::I)),
                        _ => false,
                    };
                    if ui.button(label).clicked() || shortcut {
                        self.range = Some(insert(body, self.range.clone(), prefix, suffix));
                        locate = true;
                        changed = true
                    }
                }
            }
        });
        if self.toc {
            ui.horizontal_wrapped(|ui| {
                let mut offset = 0;
                for line in body.split_inclusive('\n') {
                    let text = line.trim_start_matches('#');
                    if text.len() < line.len()
                        && text.starts_with(' ')
                        && ui.link(text.trim()).clicked()
                    {
                        self.jump = Some(offset);
                        self.preview = false;
                    }
                    offset += line.chars().count()
                }
            });
        }
        ScrollArea::vertical()
            .id_salt((self.revision, self.preview))
            .show(ui, |ui| {
                if self.preview {
                    CommonMarkViewer::new().show(ui, &mut self.cache, body);
                } else {
                    let mut editor = TextEdit::multiline(body)
                        .id(text_id)
                        .desired_width(f32::INFINITY)
                        .desired_rows(30)
                        .hint_text("写下 Markdown 笔记…")
                        .frame(false)
                        .show(ui);
                    changed |= editor.response.changed();
                    if let Some(index) = self.jump.take() {
                        self.range = Some(index..index);
                        locate = true
                    }
                    if locate {
                        if let Some(r) = &self.range {
                            let cursor = CCursor::new(r.start);
                            editor.state.cursor.set_char_range(Some(CCursorRange::two(
                                cursor,
                                CCursor::new(r.end),
                            )));
                            editor.state.store(ui.ctx(), text_id);
                            editor.response.request_focus();
                            let pos = editor
                                .galley
                                .pos_from_cursor(&editor.galley.from_ccursor(cursor));
                            ui.scroll_to_rect(
                                pos.translate(editor.galley_pos.to_vec2()),
                                Some(Align::Center),
                            );
                        }
                    } else if let Some(r) = editor.cursor_range {
                        self.range = Some(r.as_sorted_char_range())
                    }
                }
            });
        changed
    }
}
#[test]
fn chinese_selection() {
    let mut t = "这是笔记".to_owned();
    assert_eq!(insert(&mut t, Some(2..4), "**", "**"), 4..6);
    assert_eq!(t, "这是**笔记**")
}
