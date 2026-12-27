use super::*;
use ::windows::{
    core::{w, HSTRING, PCWSTR},
    Win32::Networking::WinHttp::*,
};
use std::ffi::c_void;

struct Handle(*mut c_void);
impl Drop for Handle {
    fn drop(&mut self) {
        unsafe {
            let _ = WinHttpCloseHandle(self.0);
        }
    }
}
fn fetch(path: &str) -> Result<Value, String> {
    let checked = |h: *mut c_void| {
        if h.is_null() {
            Err("无法建立翻译连接")
        } else {
            Ok(Handle(h))
        }
    };
    let err = |_| "连接 MyMemory 失败，请检查网络后重试";
    let path = HSTRING::from(path);
    let mut body = Vec::new();
    // All handles stay on the worker thread. Drop the request before its parent handles.
    unsafe {
        let session = checked(WinHttpOpen(
            w!("uToolsLite/1.0"),
            WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
            PCWSTR::null(),
            PCWSTR::null(),
            0,
        ))?;
        WinHttpSetTimeouts(session.0, 4000, 5000, 6000, 12000).map_err(err)?;
        let server = checked(WinHttpConnect(
            session.0,
            w!("api.mymemory.translated.net"),
            443,
            0,
        ))?;
        let req = checked(WinHttpOpenRequest(
            server.0,
            w!("GET"),
            &path,
            PCWSTR::null(),
            PCWSTR::null(),
            std::ptr::null(),
            WINHTTP_FLAG_SECURE,
        ))?;
        WinHttpSetOption(
            Some(req.0),
            WINHTTP_OPTION_DISABLE_FEATURE,
            Some(&WINHTTP_DISABLE_REDIRECTS.to_ne_bytes()),
        )
        .map_err(err)?;
        WinHttpSendRequest(req.0, None, None, 0, 0, 0).map_err(err)?;
        WinHttpReceiveResponse(req.0, std::ptr::null_mut()).map_err(err)?;
        loop {
            let mut buf = [0u8; 8192];
            let mut n = 0;
            WinHttpReadData(req.0, buf.as_mut_ptr().cast(), buf.len() as u32, &mut n)
                .map_err(err)?;
            if n == 0 {
                break;
            }
            if body.len() + n as usize > 2_000_000 {
                return Err("服务响应过大".into());
            }
            body.extend_from_slice(&buf[..n as usize]);
        }
    }
    serde_json::from_slice(&body).map_err(|_| "翻译服务未返回有效数据".into())
}
fn chinese(s: &str) -> bool {
    s.chars()
        .any(|c| matches!(c,'㐀'..='䶿'|'一'..='鿿'|'𠀀'..='𯨟'))
}
fn encode(s: &str) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            out.push(b as char)
        } else {
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}
fn parts(mut s: &str) -> Vec<&str> {
    let mut result = vec![];
    while s.len() > 480 {
        let mut end = 480;
        while !s.is_char_boundary(end) {
            end -= 1;
        }
        if let Some((i, c)) = s[..end]
            .char_indices()
            .rev()
            .find(|(i, c)| *i > 180 && ("。！？.!?".contains(*c) || c.is_whitespace()))
        {
            end = i + c.len_utf8();
        }
        result.push(&s[..end]);
        s = &s[end..];
    }
    if !s.is_empty() {
        result.push(s)
    }
    result
}
fn translate(s: &str, zh: bool) -> Result<String, String> {
    let pair = if zh { "zh-CN%7Cen" } else { "en%7Czh-CN" };
    let mut out = String::new();
    let mut requests = 0;
    for (i, line) in s.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        for (j, part) in parts(line).iter().enumerate() {
            if j > 0 && zh {
                out.push(' ');
            }
            requests += 1;
            if requests > 24 {
                return Err("段落过多，请分批翻译".into());
            }
            let v = fetch(&format!("/get?langpair={pair}&q={}", encode(part.trim())))?;
            if v["quotaFinished"] == true || v["responseStatus"] == 429 {
                return Err("今日免费额度已用完，请稍后再试".into());
            }
            if v["responseStatus"] != 200 && v["responseStatus"] != "200" {
                return Err("翻译服务暂不可用，请稍后再试".into());
            }
            let t = v["responseData"]["translatedText"]
                .as_str()
                .filter(|s| !s.is_empty())
                .ok_or("未取得译文")?;
            out.push_str(t);
        }
    }
    Ok(out)
}
#[derive(Default)]
pub(super) struct Translator {
    source: String,
    output: String,
    mode: usize,
    pending: Option<Receiver<Result<String, String>>>,
    msg: String,
    focus: bool,
}
impl Translator {
    pub(super) fn set(&mut self, s: String) {
        *self = Self {
            source: s,
            focus: true,
            ..Default::default()
        };
    }
    fn zh(&self) -> bool {
        self.mode == 1 || (self.mode == 0 && chinese(&self.source))
    }
    fn start(&mut self, ctx: &Context) {
        let text = self.source.trim().to_owned();
        if text.is_empty() {
            self.msg = "请输入文字或复制文本后重试".into();
            return;
        }
        if text.len() > 4800 || text.lines().map(|l| parts(l.trim()).len()).sum::<usize>() > 24 {
            self.msg = "内容过长，请分批翻译（最多 4800 字节、24 个分段）".into();
            return;
        }
        let zh = self.zh();
        self.output.clear();
        self.msg.clear();
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let ctx = ctx.clone();
        let viewport = ctx.viewport_id();
        thread::spawn(move || {
            let _ = tx.send(translate(&text, zh));
            ctx.request_repaint_of(viewport);
        });
    }
    pub(super) fn show(&mut self, ui: &mut Ui, accent: Color32, focus: bool) {
        self.focus |= focus;
        if let Some(rx) = &self.pending {
            let result = match rx.try_recv() {
                Ok(r) => Some(r),
                Err(mpsc::TryRecvError::Disconnected) => Some(Err("翻译中断，请重试".into())),
                _ => None,
            };
            if let Some(r) = result {
                self.pending = None;
                match r {
                    Ok(s) => self.output = s,
                    Err(e) => self.msg = e,
                }
            }
        }
        let busy = self.pending.is_some();
        let mut submit = !busy && ui.input_mut(|i| i.consume_key(Modifiers::CTRL, Key::Enter));
        let before = self.mode;
        if ui.available_width() < 760. {
            ui.spacing_mut().button_padding.x = 6.;
            ui.spacing_mut().item_spacing.x = 5.;
        }
        let bg = ui.visuals().panel_fill;
        let primary = |label: &str| {
            Button::new(RichText::new(label.to_owned()).color(bg))
                .fill(accent)
                .stroke(Stroke::NONE)
                .min_size(vec2(84., 34.))
        };
        ui.horizontal(|ui| {
            ui.add_enabled_ui(!busy, |ui| {
                for (i, name) in ["自动识别", "中文 → 英文", "英文 → 中文"]
                    .iter()
                    .enumerate()
                {
                    ui.selectable_value(&mut self.mode, i, *name);
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                submit |= ui
                    .add_enabled(!busy, primary(if busy { "翻译中…" } else { "翻译" }))
                    .clicked();
                if ui.add_enabled(!busy, Button::new("粘贴并翻译")).clicked() {
                    #[cfg(feature = "ui-smoke")]
                    let s = std::env::var("UTOOLS_TRANSLATE_FIXTURE").unwrap_or_default();
                    #[cfg(not(feature = "ui-smoke"))]
                    let s = paste();
                    if s.trim().is_empty() {
                        self.msg = "剪贴板中没有文字".into()
                    } else {
                        self.source = s;
                        self.output.clear();
                        submit = true;
                    }
                }
            });
        });
        if before != self.mode {
            self.output.clear();
            self.msg.clear();
        }
        ui.label(
            RichText::new("在线翻译  ·  提交时将原文发送至 MyMemory，请勿输入敏感内容")
                .size(12.)
                .color(muted(ui)),
        );
        ui.add_space(3.);
        ui.columns(2, |cols| {
            card(&cols[0]).show(&mut cols[0], |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal(|ui| {
                    ui.heading(if self.source.is_empty() && self.mode == 0 {
                        "原文"
                    } else if self.zh() {
                        "中文"
                    } else {
                        "英文"
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui.add_enabled(!busy, Button::new("清空")).clicked() {
                            self.source.clear();
                            self.msg.clear();
                            self.output.clear();
                            self.focus = true;
                        }
                        ui.small(format!("{} 字", self.source.chars().count()));
                    });
                });
                ui.separator();
                ScrollArea::vertical().id_salt("original").show(ui, |ui| {
                    let field = ui.add_sized(
                        ui.available_size(),
                        TextEdit::multiline(&mut self.source)
                            .interactive(!busy)
                            .font(FontId::proportional(16.))
                            .frame(false)
                            .hint_text("输入或粘贴中文、英文…"),
                    );
                    if self.focus && !busy {
                        field.request_focus();
                        self.focus = false;
                    }
                    if field.changed() {
                        self.msg.clear();
                        self.output.clear();
                    }
                });
            });
            card(&cols[1]).show(&mut cols[1], |ui| {
                ui.set_min_size(ui.available_size());
                ui.horizontal(|ui| {
                    ui.heading(if self.source.is_empty() && self.mode == 0 {
                        "译文"
                    } else if self.zh() {
                        "英文"
                    } else {
                        "简体中文"
                    });
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if ui
                            .add_enabled(!self.output.is_empty(), Button::new("复制译文"))
                            .clicked()
                        {
                            ui.ctx().copy_text(self.output.clone());
                            self.msg = "已复制译文".into();
                        }
                        if ui
                            .add_enabled(!self.output.is_empty(), Button::new("反向翻译"))
                            .on_hover_text("以译文为原文重新翻译")
                            .clicked()
                        {
                            let zh = self.zh();
                            self.source = std::mem::take(&mut self.output);
                            self.mode = if zh { 2 } else { 1 };
                            submit = true;
                            self.msg.clear();
                            self.focus = true;
                        }
                    });
                });
                ui.separator();
                if busy {
                    ui.centered_and_justified(|ui| {
                        ui.spinner();
                    });
                } else if self.output.is_empty() {
                    ui.label(
                        RichText::new(if self.msg.is_empty() {
                            "译文将显示在这里"
                        } else {
                            &self.msg
                        })
                        .color(muted(ui))
                        .size(15.),
                    );
                } else {
                    ScrollArea::vertical().id_salt("translated").show(ui, |ui| {
                        ui.add(
                            Label::new(RichText::new(&self.output).size(16.))
                                .wrap()
                                .selectable(true),
                        );
                    });
                }
            });
        });
        if submit {
            self.start(ui.ctx());
        }
    }
    pub(super) fn status(&self) -> &str {
        if self.msg.is_empty() {
            "Ctrl + Enter  翻译     ·     Esc  返回首页"
        } else {
            &self.msg
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn direction() {
        assert!(chinese("测试 Rust"));
        assert!(!chinese("hello world"));
    }
    #[test]
    fn segmentation() {
        let s = "你好，世界。".repeat(125);
        let p = parts(&s);
        assert_eq!(p.concat(), s);
        assert!(p.iter().all(|x| x.len() <= 480));
        assert_eq!(encode("a+b &"), "a%2Bb%20%26");
    }
    #[test]
    #[ignore]
    fn live() {
        for (s, zh) in [
            ("The meeting will start at nine tomorrow morning.", false),
            ("请把这份文件发给我。", true),
        ] {
            let t = translate(s, zh).unwrap();
            println!("{t}");
            assert_ne!(chinese(&t), zh);
        }
    }
}
