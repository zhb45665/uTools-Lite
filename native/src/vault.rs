use crate::store::{id, now, Db};
use aes_gcm::{aead::Aead, Aes256Gcm, KeyInit, Nonce};
use base64::{engine::general_purpose::STANDARD as B64, Engine};
use eframe::egui::*;
use serde_json::{json, Value};
use std::time::Instant;
use zeroize::{Zeroize, Zeroizing};
fn cipher(master: &str, salt: &[u8]) -> Result<Aes256Gcm, String> {
    let mut key = Zeroizing::new([0u8; 32]);
    let params = scrypt::Params::new(14, 8, 1, 32).map_err(|e| e.to_string())?;
    scrypt::scrypt(master.as_bytes(), salt, &params, &mut *key).map_err(|e| e.to_string())?;
    Ok(Aes256Gcm::new((&*key).into()))
}
fn seal(master: &str, entries: &[Value]) -> Result<String, String> {
    let salt = rand::random::<[u8; 16]>();
    let iv = rand::random::<[u8; 12]>();
    let plain = Zeroizing::new(
        serde_json::to_vec(&json!({"version":2,"entries":entries})).map_err(|e| e.to_string())?,
    );
    let mut data = cipher(master, &salt)?
        .encrypt(Nonce::from_slice(&iv), plain.as_slice())
        .map_err(|_| "加密失败")?;
    let tag = data.split_off(data.len() - 16);
    Ok(json!({"version":1,"kdf":{"N":16384,"r":8,"p":1,"keylen":32,"salt":B64.encode(salt)},"iv":B64.encode(iv),"data":B64.encode(data),"tag":B64.encode(tag)}).to_string())
}
fn open(master: &str, blob: &str) -> Result<Vec<Value>, String> {
    let v: Value = serde_json::from_str(blob).map_err(|_| "备份格式无效")?;
    let k = &v["kdf"];
    if v["version"] != 1 || k["N"] != 16384 || k["r"] != 8 || k["p"] != 1 || k["keylen"] != 32 {
        return Err("不支持的密码库版本".into());
    }
    let bytes = |s: &Value| B64.decode(s.as_str().unwrap_or("")).map_err(|_| "编码无效");
    let (salt, iv, tag, mut data) = (
        bytes(&k["salt"])?,
        bytes(&v["iv"])?,
        bytes(&v["tag"])?,
        bytes(&v["data"])?,
    );
    if salt.len() != 16 || iv.len() != 12 || tag.len() != 16 {
        return Err("密码库格式错误".into());
    }
    data.extend(tag);
    let plain = Zeroizing::new(
        cipher(master, &salt)?
            .decrypt(Nonce::from_slice(&iv), data.as_slice())
            .map_err(|_| "主密码错误或数据已损坏")?,
    );
    let mut doc: Value = serde_json::from_slice(&plain).map_err(|_| "密码库数据错误")?;
    if !matches!(doc["version"].as_u64(), Some(1 | 2)) {
        return Err("未知记录版本".into());
    }
    let rows = doc["entries"].as_array_mut().ok_or("缺少记录")?;
    if rows.iter().any(|r| !r.is_object()) {
        return Err("记录格式错误".into());
    }
    Ok(std::mem::take(rows))
}
#[derive(Default)]
pub struct Vault {
    master: String,
    confirm: String,
    restore: Option<String>,
    restore_key: String,
    backup_status: String,
    entries: Vec<Value>,
    snapshot: Option<String>,
    active: Option<Instant>,
    selected: Option<usize>,
    draft: Value,
    search: String,
    delete: bool,
}
impl Vault {
    pub fn lock(&mut self) {
        self.master.zeroize();
        self.confirm.zeroize();
        self.restore_key.zeroize();
        for r in self
            .entries
            .iter_mut()
            .chain(std::iter::once(&mut self.draft))
        {
            if let Some(obj) = r.as_object_mut() {
                for v in obj.values_mut() {
                    if let Value::String(s) = v {
                        s.zeroize()
                    }
                }
            }
        }
        *self = Self::default();
    }
    pub fn tick(&mut self, ctx: &Context) {
        if let Some(t) = self.active {
            if t.elapsed().as_secs() >= 300 {
                self.lock()
            } else if ctx.input(|i| !i.events.is_empty()) {
                self.active = Some(Instant::now())
            }
        }
    }
    fn save(&mut self, db: &Db, next: Vec<Value>) -> Result<(), String> {
        let blob = seal(&self.master, &next)?;
        db.transaction(|| {
            let current = db.read("password", "vault.json")?;
            if current != self.snapshot {
                return Err("密码库已在其他窗口修改，请重新解锁".into());
            }
            if let Some(s) = current {
                db.write("password", "vault.previous.json", &s)?;
            }
            db.write("password", "vault.json", &blob)
        })?;
        self.snapshot = Some(blob);
        self.entries = next;
        Ok(())
    }
    fn backup(&self, db: &Db) -> Result<(), String> {
        use std::io::Write;
        let encrypted = self.snapshot.as_ref().ok_or("未解锁")?;
        let path = db.folder.join(format!("vault-{}.json", now()));
        let mut file = std::fs::OpenOptions::new()
            .create_new(true)
            .write(true)
            .open(path)
            .map_err(|e| e.to_string())?;
        file.write_all(encrypted.as_bytes())
            .and_then(|_| file.sync_all())
            .map_err(|e| e.to_string())
    }
    pub fn ui(&mut self, ui: &mut Ui, db: &Db, accent: Color32) -> Result<(), String> {
        let base = ui.visuals().panel_fill;
        let ink = ui.visuals().text_color();
        let muted = base.lerp_to_gamma(ink, 0.7);
        let primary = |text: &str| {
            Button::new(RichText::new(text.to_owned()).color(base).size(14.))
                .corner_radius(9)
                .fill(accent)
                .stroke(Stroke::NONE)
                .min_size(vec2(78., 34.))
        };
        let panel = |parent: &mut Ui, r: Rect, margin: f32, alpha: f32| {
            parent.painter().add(
                epaint::Shadow {
                    offset: [0, 4],
                    blur: 16,
                    spread: 0,
                    color: Color32::from_black_alpha(14),
                }
                .as_shape(r, 16),
            );
            parent
                .painter()
                .rect_filled(r, 16, base.gamma_multiply(alpha));
            parent.painter().rect_stroke(
                r,
                16,
                Stroke::new(
                    1.,
                    Color32::from_white_alpha(if parent.visuals().dark_mode { 26 } else { 165 }),
                ),
                StrokeKind::Inside,
            );
            let mut child = parent.new_child(UiBuilder::new().max_rect(r.shrink(margin)));
            child.set_clip_rect(r.shrink(5.));
            child.spacing_mut().item_spacing = vec2(8., 10.);
            child.spacing_mut().interact_size.y = 32.;
            child.visuals_mut().extreme_bg_color = base;
            child
        };
        let bounds = ui.max_rect();
        if self.active.is_none() {
            let old = db.read("password", "vault.json")?;
            let create = old.is_none();
            let h = if create { 310. } else { 258. };
            let mut gate = panel(
                ui,
                Rect::from_center_size(bounds.center(), vec2(400., h)),
                26.,
                0.87,
            );
            let ui = &mut gate;
            let clicked = ui
                .vertical_centered(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(48., 48.), Sense::hover());
                    ui.painter().rect_filled(r, 14, accent);
                    let c = r.center();
                    ui.painter().rect_stroke(
                        Rect::from_center_size(c - vec2(0., 5.), vec2(14., 16.)),
                        7,
                        Stroke::new(2., base),
                        StrokeKind::Inside,
                    );
                    ui.painter().rect_filled(
                        Rect::from_center_size(c + vec2(0., 5.), vec2(23., 16.)),
                        4,
                        base,
                    );
                    ui.painter().circle_filled(c + vec2(0., 5.), 2., accent);
                    ui.heading(if create {
                        "创建本地密码库"
                    } else {
                        "解锁密码本"
                    });
                    ui.label(
                        RichText::new(if create {
                            "主密码至少 8 位，请妥善保管"
                        } else {
                            "输入主密码，查看本机保存的凭据"
                        })
                        .color(muted),
                    );
                    ui.add_space(3.);
                    ui.add(
                        TextEdit::singleline(&mut self.master)
                            .password(true)
                            .hint_text("主密码")
                            .margin(Margin::symmetric(12, 10))
                            .desired_width(f32::INFINITY),
                    );
                    if create {
                        ui.add(
                            TextEdit::singleline(&mut self.confirm)
                                .password(true)
                                .hint_text("再次输入主密码")
                                .margin(Margin::symmetric(12, 10))
                                .desired_width(f32::INFINITY),
                        );
                    }
                    ui.add_space(4.);
                    ui.add_sized(
                        [ui.available_width(), 39.],
                        primary(if create { "创建密码库" } else { "解锁" }),
                    )
                    .clicked()
                        || ui.input(|i| i.key_pressed(Key::Enter))
                })
                .inner;
            if clicked {
                if let Some(blob) = old {
                    self.entries = open(&self.master, &blob)?;
                    self.snapshot = Some(blob)
                } else {
                    if self.master.chars().count() < 8 || self.confirm != self.master {
                        return Err("请两次输入相同的主密码，至少 8 位".into());
                    }
                    self.save(db, vec![])?;
                    self.confirm.zeroize();
                }
                self.active = Some(Instant::now());
            }
            return Ok(());
        }
        let width = (bounds.width() * 0.315).clamp(208., 340.);
        let nav = Rect::from_min_size(bounds.min, vec2(width, bounds.height()));
        let main = Rect::from_min_max(pos2(nav.right() + 16., bounds.top()), bounds.max);
        let mut left = panel(ui, nav, 14., 0.64);
        let mut right = panel(ui, main, if main.width() < 510. { 16. } else { 24. }, 0.86);
        let mut lock = false;
        left.horizontal(|ui|{
            ui.heading("密码库");
            ui.with_layout(Layout::right_to_left(Align::Center),|ui|{
                if ui.add(primary("＋ 新建")).clicked(){
                    self.selected=None;
                    self.draft=json!({"id":id(),"type":"account","protocol":"ssh","auth":"password","port":"22","createdAt":now()});
                    self.delete=false;
                }
            });
        });
        left.add(
            TextEdit::singleline(&mut self.search)
                .margin(Margin::symmetric(10, 9))
                .desired_width(f32::INFINITY)
                .hint_text("搜索名称、主机或账号"),
        );
        let query = self.search.to_lowercase();
        let list_h = (left.available_height() - 83.).max(65.);
        ScrollArea::vertical()
            .id_salt("accounts")
            .max_height(list_h)
            .auto_shrink([false, false])
            .show(&mut left, |ui| {
                ui.spacing_mut().item_spacing.y = 5.;
                let mut count = 0;
                for (i, r) in self.entries.iter().enumerate() {
                    let title = r["title"].as_str().unwrap_or("");
                    let account = r["username"].as_str().unwrap_or("");
                    let host = r["host"].as_str().unwrap_or("");
                    if !format!("{title} {account} {host}")
                        .to_lowercase()
                        .contains(&query)
                    {
                        continue;
                    }
                    count += 1;
                    let (rect, res) =
                        ui.allocate_exact_size(vec2(ui.available_width(), 58.), Sense::click());
                    let selected = self.selected == Some(i);
                    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                    if selected || res.hovered() {
                        p.rect_filled(
                            rect,
                            10,
                            base.lerp_to_gamma(accent, if selected { 0.15 } else { 0.06 }),
                        );
                    }
                    let center = rect.left_center() + vec2(26., 0.);
                    let tint = if selected {
                        accent
                    } else {
                        base.lerp_to_gamma(accent, 0.09)
                    };
                    p.rect_filled(Rect::from_center_size(center, vec2(34., 34.)), 10, tint);
                    p.text(
                        center,
                        Align2::CENTER_CENTER,
                        title
                            .chars()
                            .next()
                            .unwrap_or('?')
                            .to_uppercase()
                            .to_string(),
                        FontId::proportional(17.),
                        if selected { base } else { accent },
                    );
                    let text = p.with_clip_rect(
                        Rect::from_min_max(rect.min + vec2(49., 0.), rect.max - vec2(5., 0.))
                            .intersect(p.clip_rect()),
                    );
                    text.text(
                        center + vec2(26., -10.),
                        Align2::LEFT_CENTER,
                        title,
                        FontId::proportional(15.),
                        if selected { accent } else { ink },
                    );
                    text.text(
                        center + vec2(26., 11.),
                        Align2::LEFT_CENTER,
                        if host.is_empty() { account } else { host },
                        FontId::proportional(12.),
                        muted,
                    );
                    if res.on_hover_cursor(CursorIcon::PointingHand).clicked() {
                        self.selected = Some(i);
                        self.draft = r.clone();
                        self.delete = false;
                    }
                }
                if count == 0 {
                    ui.add_space(14.);
                    ui.vertical_centered(|ui| {
                        ui.weak(if query.is_empty() {
                            "还没有记录"
                        } else {
                            "没有匹配的记录"
                        });
                    });
                }
            });
        left.separator();
        left.horizontal(|ui| {
            ui.menu_button("数据管理", |ui| {
                if ui.button("导出加密备份").clicked() {
                    ui.close_menu();
                    self.backup_status = match self.backup(db) {
                        Ok(()) => "加密备份已保存到数据目录".into(),
                        Err(e) => e,
                    };
                }
                if ui.button("恢复加密备份").clicked() {
                    ui.close_menu();
                    if let Some(path) = crate::desktop::choose(true) {
                        self.restore_key.zeroize();
                        self.restore = None;
                        self.backup_status = match std::fs::metadata(&path) {
                            Ok(meta) if meta.len() <= 16 * 1024 * 1024 => {
                                match std::fs::read_to_string(path) {
                                    Ok(blob) => {
                                        self.restore = Some(blob);
                                        "输入备份的主密码".into()
                                    }
                                    Err(e) => e.to_string(),
                                }
                            }
                            _ => "无法读取文件或备份超过 16 MiB".into(),
                        };
                    }
                }
                if ui.button("打开数据目录").clicked() {
                    ui.close_menu();
                    crate::desktop::launch(db.folder.as_os_str());
                }
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                lock = ui.button("锁定").clicked();
            });
        });
        left.label(
            RichText::new("闲置 5 分钟后自动锁定")
                .size(12.)
                .color(muted),
        );
        if lock {
            self.lock();
            return Ok(());
        }
        let ui = &mut right;
        if !self.backup_status.is_empty() {
            ui.label(&self.backup_status);
        }
        if self.restore.is_some() {
            let mut replace = false;
            ui.horizontal_wrapped(|ui| {
                ui.add(
                    TextEdit::singleline(&mut self.restore_key)
                        .password(true)
                        .hint_text("备份主密码"),
                );
                replace = ui.button("备份当前库并替换记录").clicked();
                if ui.button("取消").clicked() {
                    self.restore = None;
                    self.restore_key.zeroize();
                    self.backup_status.clear()
                }
            });
            if replace {
                let entries = open(
                    &self.restore_key,
                    self.restore.as_deref().ok_or("未选择文件")?,
                )?;
                self.backup(db)?;
                self.save(db, entries)?;
                self.selected = None;
                self.draft = Value::Null;
                self.restore = None;
                self.restore_key.zeroize();
                self.backup_status = "恢复完成，仍使用当前主密码".into();
            }
            return Ok(());
        }
        if self.draft.is_null() {
            let c = ui.max_rect().center();
            ui.painter()
                .circle_filled(c - vec2(0., 42.), 32., base.lerp_to_gamma(accent, 0.1));
            ui.painter().text(
                c - vec2(0., 42.),
                Align2::CENTER_CENTER,
                "＋",
                FontId::proportional(24.),
                accent,
            );
            ui.painter().text(
                c + vec2(0., 16.),
                Align2::CENTER_CENTER,
                if self.entries.is_empty() {
                    "点击左侧「新建」添加第一条记录"
                } else {
                    "选择左侧记录查看详情"
                },
                FontId::proportional(18.),
                ink,
            );
            ui.painter().text(
                c + vec2(0., 48.),
                Align2::CENTER_CENTER,
                format!("本地密码库   ·   {} 条记录", self.entries.len()),
                FontId::proportional(13.),
                muted,
            );
            return Ok(());
        }
        let mut remove = false;
        ui.horizontal(|ui| {
            ui.heading(if self.selected.is_some() {
                "记录详情"
            } else {
                "新建记录"
            });
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                for (key, name) in [("server", "服务器"), ("account", "网站账号")] {
                    if ui
                        .selectable_label(self.draft["type"] == key, name)
                        .clicked()
                    {
                        self.draft["type"] = json!(key);
                    }
                }
            });
        });
        ui.separator();
        let bottom = ui.max_rect().bottom() - 40.;
        let height = (bottom - ui.cursor().top() - 12.).max(70.);
        ScrollArea::vertical()
            .id_salt(("account", self.selected))
            .max_height(height)
            .auto_shrink([false, false])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 13.;
                let server = self.draft["type"] == "server";
                for (key, title) in [
                    ("title", "名称"),
                    ("username", "账号"),
                    ("password", "密码"),
                    ("host", "主机"),
                    ("port", "端口"),
                    ("protocol", "协议"),
                    ("environment", "环境"),
                    ("auth", "认证方式"),
                    ("keyPath", "SSH 密钥路径"),
                    ("url", "网址"),
                    ("group", "分组"),
                    ("note", "备注"),
                ] {
                    if !server
                        && matches!(
                            key,
                            "host" | "port" | "protocol" | "environment" | "auth" | "keyPath"
                        )
                    {
                        continue;
                    }
                    if !self.draft[key].is_string() {
                        self.draft[key] = json!("")
                    }
                    if let Value::String(s) = &mut self.draft[key] {
                        ui.horizontal(|ui| {
                            let narrow = ui.max_rect().width() < 480.;
                            ui.spacing_mut().button_padding.x = if narrow { 6. } else { 10. };
                            ui.add_sized(
                                [if narrow { 78. } else { 96. }, 32.],
                                Label::new(RichText::new(title).color(muted)).halign(Align::Min),
                            );
                            let space = match key {
                                "password" => {
                                    if narrow {
                                        100.
                                    } else {
                                        118.
                                    }
                                }
                                "username" => 59.,
                                _ => 0.,
                            };
                            let width = (ui.available_width() - space - 6.).max(80.);
                            let field = if key == "note" {
                                TextEdit::multiline(s).desired_rows(3)
                            } else {
                                TextEdit::singleline(s).password(key == "password")
                            };
                            ui.add(
                                field
                                    .id_salt(("vault-field", key))
                                    .margin(Margin::symmetric(10, 10))
                                    .desired_width(width - 20.),
                            );
                            if key == "password" && ui.button("生成").clicked() {
                                *s = B64.encode(rand::random::<[u8; 18]>())
                            }
                            if matches!(key, "password" | "username") && ui.button("复制").clicked()
                            {
                                if let Ok(mut cb) = arboard::Clipboard::new() {
                                    if cb.set_text(s.clone()).is_ok() {
                                        let secret = Zeroizing::new(s.clone());
                                        std::thread::spawn(move || {
                                            std::thread::sleep(std::time::Duration::from_secs(30));
                                            if let Ok(mut c) = arboard::Clipboard::new() {
                                                if c.get_text().ok().as_ref() == Some(&*secret) {
                                                    let _ = c.clear();
                                                }
                                            }
                                        });
                                    }
                                }
                            }
                        });
                    }
                }
            });
        let mut footer = ui.new_child(
            UiBuilder::new()
                .max_rect(Rect::from_min_max(
                    pos2(ui.max_rect().left(), bottom),
                    ui.max_rect().max,
                ))
                .layout(Layout::right_to_left(Align::Center)),
        );
        let save = footer.add(primary("保存记录")).clicked();
        if self.selected.is_some() {
            footer.with_layout(Layout::left_to_right(Align::Center), |ui| {
                if ui
                    .add(
                        Button::new(
                            RichText::new(if self.delete {
                                "确认删除"
                            } else {
                                "删除记录"
                            })
                            .color(if ui.visuals().dark_mode {
                                Color32::LIGHT_RED
                            } else {
                                Color32::from_rgb(172, 58, 57)
                            }),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    remove = self.delete;
                    self.delete = true;
                }
                if self.delete && ui.button("取消").clicked() {
                    self.delete = false;
                }
            });
        }
        if save || remove {
            let mut next = self.entries.clone();
            if remove {
                if let Some(i) = self.selected {
                    next.remove(i);
                }
            } else {
                if self.draft["title"].as_str().unwrap_or("").trim().is_empty() {
                    return Err("请输入名称".into());
                }
                if self.draft["type"] == "server"
                    && (self.draft["host"].as_str().unwrap_or("").trim().is_empty()
                        || self.draft["port"]
                            .as_str()
                            .and_then(|p| p.parse::<u16>().ok())
                            .unwrap_or(0)
                            == 0)
                {
                    return Err("请输入主机和有效端口".into());
                }
                self.draft["updatedAt"] = json!(now());
                if let Some(i) = self.selected {
                    next[i] = self.draft.clone()
                } else {
                    next.push(self.draft.clone())
                }
            }
            self.save(db, next)?;
            self.selected = None;
            self.draft = Value::Null;
            self.delete = false;
        }
        Ok(())
    }
}
#[test]
fn compatibility() {
    let records = vec![json!({"id":"demo","title":"测试","password":"demo-only"})];
    let encrypted = seal("test-only", &records).unwrap();
    assert!(!encrypted.contains("demo-only"));
    assert_eq!(open("test-only", &encrypted).unwrap(), records);
    assert!(open("wrong", &encrypted).is_err());
    if let Ok(path) = std::env::var("UTOOLS_VAULT_FIXTURE") {
        let fixture = std::fs::read_to_string(&path).unwrap();
        assert_eq!(open("test-only", &fixture).unwrap(), records);
        std::fs::write(format!("{path}.rust"), encrypted).unwrap();
    }
}
