use super::*;
use crate::fulltext::{self, Request};

impl App {
    pub(super) fn search_settings(&mut self, ui: &mut Ui) {
        ui.heading("全文检索");
        ui.label(RichText::new(&self.index_state).color(self.accent));
        ui.label("在所选目录中搜索文本、PDF 文字层和 DOCX。只在本机建立内存索引，重启时重建。");
        ui.weak("内容:付款方式    ·    合同 pdf    ·    图片:发票    ·    本周修改");
        let mut changed = false;
        let mut remove = None;
        for (i, path) in self.scopes.iter().enumerate() {
            ui.horizontal_wrapped(|ui| {
                ui.label(path.to_string_lossy());
                if ui.button("移除").clicked() {
                    remove = Some(i);
                }
            });
        }
        if let Some(i) = remove {
            self.scopes.remove(i);
            changed = true;
        }
        ui.horizontal_wrapped(|ui| {
            ui.add(
                TextEdit::singleline(&mut self.folder_input)
                    .desired_width(300.)
                    .hint_text("粘贴要索引的本地文件夹路径"),
            );
            if ui.button("添加目录").clicked() {
                let p = PathBuf::from(self.folder_input.trim().trim_matches('"'));
                if !fulltext::folder(&p) {
                    self.status = "目录无效，或属于系统、隐藏和敏感目录".into();
                } else if self
                    .scopes
                    .iter()
                    .any(|d| p.starts_with(d) || d.starts_with(&p))
                {
                    self.status = "目录已包含在索引范围，或与已有目录重叠".into();
                } else {
                    self.scopes.push(p);
                    self.folder_input.clear();
                    changed = true;
                }
            }
            if ui
                .add_enabled(!self.scopes.is_empty(), Button::new("刷新索引"))
                .clicked()
            {
                changed = true
            }
        });
        changed |= ui
            .checkbox(
                &mut self.index_images,
                "同时识别目录内图片中的文字（本机 OCR，耗时较长）",
            )
            .changed();
        if changed {
            self.settings["fulltextFolders"] = json!(self.scopes);
            self.settings["fulltextImages"] = json!(self.index_images);
            self.index_state = "正在更新全文索引…".into();
            self.status.clear();
            self.excerpts.clear();
            let _ = self
                .text_index
                .send(Request::Build(self.scopes.clone(), self.index_images));
        }
    }
}
pub(super) fn highlight(
    text: &str,
    terms: &[String],
    base: Color32,
    accent: Color32,
    size: f32,
) -> eframe::egui::text::LayoutJob {
    let mut job = eframe::egui::text::LayoutJob::default();
    let lower = text.to_lowercase();
    let mut pos = 0;
    let mut append = |s: &str, matched: bool| {
        job.append(
            s,
            0.,
            eframe::egui::TextFormat {
                font_id: FontId::proportional(size),
                color: if matched { accent } else { base },
                background: if matched {
                    accent.gamma_multiply(0.11)
                } else {
                    Color32::TRANSPARENT
                },
                ..Default::default()
            },
        )
    };
    if text.len() == lower.len() {
        while let Some((start, n)) = terms
            .iter()
            .filter(|t| !t.is_empty())
            .filter_map(|t| lower[pos..].find(t).map(|i| (pos + i, t.len())))
            .min()
        {
            if !text.is_char_boundary(start) || !text.is_char_boundary(start + n) {
                break;
            }
            append(&text[pos..start], false);
            append(&text[start..start + n], true);
            pos = start + n;
        }
    }
    append(&text[pos..], false);
    job
}
