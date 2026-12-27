mod home;
mod json_work;
mod markdown;
mod packages;
#[cfg(feature = "ui-smoke")]
mod probe;
mod search_view;
mod shell;
mod tasks;
mod tools;
mod translate;
mod windows;
use crate::{
    convert,
    desktop::{self, Event, Job},
    search::{self, Action, Item, TOOLS},
    store::{id, now, Db},
    vault::Vault,
};
use chrono::{Local, NaiveDate};
use eframe::egui::*;
use serde_json::{json, Value};
use std::{
    path::PathBuf,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::Duration,
};
const SETTINGS: usize = 10;
const HOME: usize = TOOLS.len();
fn today() -> String {
    Local::now().date_naive().to_string()
}
fn paste() -> String {
    arboard::Clipboard::new()
        .and_then(|mut cb| cb.get_text())
        .unwrap_or_default()
}
fn muted(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(184, 194, 210)
    } else {
        Color32::from_rgb(83, 98, 118)
    }
}
fn heading_ink(ui: &Ui) -> Color32 {
    if ui.visuals().dark_mode {
        Color32::from_rgb(241, 246, 255)
    } else {
        Color32::from_rgb(24, 44, 77)
    }
}
fn card(ui: &Ui) -> Frame {
    Frame::new()
        .fill(ui.visuals().panel_fill.gamma_multiply(0.86))
        .stroke(Stroke::new(
            1.,
            Color32::from_white_alpha(if ui.visuals().dark_mode { 26 } else { 165 }),
        ))
        .corner_radius(16)
        .shadow(epaint::Shadow {
            offset: [0, 4],
            blur: 16,
            spread: 0,
            color: Color32::from_black_alpha(14),
        })
        .inner_margin(15)
}
pub fn run(file: Option<PathBuf>) -> Result<(), String> {
    let db = Db::open()?;
    let mut viewport = ViewportBuilder::default().with_active(true);
    if let Ok(icon) = eframe::icon_data::from_png_bytes(include_bytes!("../../build/icon.png")) {
        viewport = viewport.with_icon(icon)
    }
    let options = eframe::NativeOptions {
        viewport: viewport
            .with_title("uTools Lite · Rust")
            .with_inner_size([760., 540.])
            .with_min_inner_size([680., 500.])
            .with_decorations(false)
            .with_transparent(true)
            .with_resizable(true)
            .with_drag_and_drop(true),
        centered: true,
        ..Default::default()
    };
    eframe::run_native(
        "uTools Lite · Rust",
        options,
        Box::new(move |cc| Ok(Box::new(App::new(cc, db, file)?))),
    )
    .map_err(|e| e.to_string())
}
struct App {
    floating: [bool; SETTINGS],
    messages: [String; SETTINGS],
    markdown: markdown::Editor,
    #[cfg(feature = "ui-smoke")]
    probe: probe::Probe,
    db: Db,
    tx: Sender<Event>,
    rx: Receiver<Event>,
    worker: Sender<Job>,
    hotkeys: Sender<String>,
    files: Sender<String>,
    file_count: usize,
    text_index: Sender<crate::fulltext::Request>,
    excerpts: std::collections::HashMap<PathBuf, String>,
    scopes: Vec<PathBuf>,
    folder_input: String,
    index_state: String,
    index_images: bool,
    page_limit: usize,
    use_history: std::collections::HashMap<PathBuf, (u32, i64)>,
    local: Vec<Item>,
    external: Vec<Item>,
    page: usize,
    query: String,
    focus: bool,
    items: Vec<Item>,
    hits: Vec<Item>,
    selected: usize,
    settings: Value,
    status: String,
    accent: Color32,
    es: bool,
    elapsed: u128,
    tray: Option<shell::Tray>,
    hot_message: String,
    tasks: tasks::Tasks,
    notes: Vec<Value>,
    note_id: String,
    title: String,
    body: String,
    dirty: bool,
    filter: String,
    vault: Vault,
    translator: translate::Translator,
    paper: String,
    cleared_paper: Option<String>,
    amount: String,
    time: String,
    json: json_work::Work,
    busy: bool,
    image: Option<TextureHandle>,
    recognized: String,
    last_file: Option<PathBuf>,
    packages: packages::Packages,
}
impl App {
    fn new(
        cc: &eframe::CreationContext<'_>,
        db: Db,
        file: Option<PathBuf>,
    ) -> Result<Self, String> {
        let ctx = &cc.egui_ctx;
        use raw_window_handle::{HasWindowHandle, RawWindowHandle};
        if let Ok(h) = cc.window_handle() {
            if let RawWindowHandle::Win32(w) = h.as_raw() {
                desktop::MAIN_WINDOW.store(w.hwnd.get(), std::sync::atomic::Ordering::Relaxed)
            }
        }
        let mut fonts = FontDefinitions::default();
        let root =
            PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into()))
                .join("Fonts");
        for (name, file) in [
            ("yahei", "msyh.ttc"),
            ("bold", "msyhbd.ttc"),
            ("icons", "segmdl2.ttf"),
        ] {
            if let Ok(bytes) = std::fs::read(root.join(file)) {
                fonts
                    .font_data
                    .insert(name.into(), FontData::from_owned(bytes).into());
                let mut family = fonts.families[&FontFamily::Proportional].clone();
                family.insert(0, name.into());
                if name == "bold" {
                    family.push("yahei".into())
                }
                fonts.families.insert(FontFamily::Name(name.into()), family);
                if name == "yahei" {
                    for f in [FontFamily::Monospace, FontFamily::Proportional] {
                        fonts.families.get_mut(&f).unwrap().push(name.into());
                    }
                }
            }
        }
        for name in ["icons", "bold", "yahei"] {
            let fallback = fonts.families[&FontFamily::Proportional].clone();
            fonts
                .families
                .entry(FontFamily::Name(name.into()))
                .or_insert(fallback);
        }
        ctx.set_fonts(fonts);
        let (tx, rx) = mpsc::channel();
        let worker = desktop::worker(ctx.clone(), tx.clone());
        let hotkeys = desktop::hotkeys(ctx.clone(), tx.clone());
        let mut settings = db.state("app", "settings")?;
        if !settings.is_object() {
            settings = json!({})
        }
        if !settings["theme"].is_string() {
            settings["theme"] = json!("system")
        }
        if !settings["accent"].is_string() {
            settings["accent"] = json!("blue")
        }
        settings["nativeLaunchAtLogin"] = json!(shell::startup_enabled());
        let _ = hotkeys.send(settings["hotkey"].as_str().unwrap_or("Alt+Space").into());
        let (notify, repaint) = (tx.clone(), ctx.clone());
        thread::spawn(move || {
            desktop::send(&notify, &repaint, Event::Index(search::index()));
            if std::env::var_os("UTOOLS_NATIVE_TEST_DIR").is_none() {
                if let Ok(v) = shell::apps() {
                    desktop::send(&notify, &repaint, Event::Index(v));
                }
            }
        });
        let text_index = crate::fulltext::spawn(ctx.clone(), tx.clone());
        if settings["fulltextFolders"].is_null() {
            if let Some(dir) = std::env::var_os("UTOOLS_INITIAL_DOCUMENTS")
                .map(PathBuf::from)
                .filter(|p| crate::fulltext::folder(p))
            {
                settings["fulltextFolders"] = json!([dir]);
                db.put("app", "settings", &settings)?;
            }
        }
        let scopes: Vec<PathBuf> =
            serde_json::from_value(settings["fulltextFolders"].clone()).unwrap_or_default();
        let index_images = settings["fulltextImages"].as_bool().unwrap_or(false);
        let _ = text_index.send(crate::fulltext::Request::Build(
            scopes.clone(),
            index_images,
        ));
        let mut app = Self {
            text_index,
            scopes,
            index_images,
            index_state: "正在建立索引…".into(),
            folder_input: String::new(),
            excerpts: Default::default(),
            page_limit: 20,
            use_history: Default::default(),
            floating: [false; SETTINGS],
            messages: Default::default(),
            markdown: Default::default(),
            #[cfg(feature = "ui-smoke")]
            probe: Default::default(),
            files: crate::everything::spawn(ctx.clone(), tx.clone()),
            file_count: 0,
            local: vec![],
            external: vec![],
            tray: shell::tray(ctx.clone(), tx.clone()),
            es: false,
            elapsed: 0,
            hot_message: String::new(),
            page: HOME,
            query: String::new(),
            focus: true,
            items: vec![],
            hits: vec![],
            selected: 0,
            tasks: tasks::Tasks::load(&db)?,
            notes: db.notes()?,
            note_id: id(),
            title: String::new(),
            body: String::new(),
            dirty: false,
            filter: String::new(),
            cleared_paper: None,
            translator: Default::default(),
            paper: db.read("calc-paper", "paper.txt")?.unwrap_or_default(),
            vault: Vault::default(),
            amount: String::new(),
            time: String::new(),
            json: json_work::Work::default(),
            busy: false,
            image: None,
            recognized: String::new(),
            last_file: None,
            packages: packages::Packages::default(),
            db,
            tx,
            rx,
            worker,
            hotkeys,
            settings,
            status: String::new(),
            accent: Color32::BLUE,
        };
        if let Some(p) = file {
            app.scan(ctx, Job::Read(Some(p)))
        }
        Ok(app)
    }
    fn save_note(&mut self) -> Result<(), String> {
        if self.dirty {
            let title = if self.title.trim().is_empty() {
                self.body
                    .lines()
                    .next()
                    .unwrap_or("未命名笔记")
                    .chars()
                    .take(40)
                    .collect()
            } else {
                self.title.clone()
            };
            self.db.note(&self.note_id, &title, Some(&self.body))?;
            self.notes = self.db.notes()?;
            self.dirty = false;
        }
        Ok(())
    }
    fn go(&mut self, ctx: &Context, page: usize) {
        if self.page == page {
            return;
        }
        if page < SETTINGS && self.floating[page] {
            let id = Self::child_id(page);
            ctx.send_viewport_cmd_to(id, ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(id, ViewportCommand::Focus);
            return;
        }
        if let Err(e) = self.save_note() {
            self.status = e;
            return;
        }
        if ctx.viewport_id() != ViewportId::ROOT && page == HOME {
            self.floating[self.page] = false;
            self.close_tool();
            self.page = HOME;
            ctx.request_repaint_of(ViewportId::ROOT);
            return;
        }
        self.close_tool();
        self.switch_root(ctx, page);
    }
    fn close_tool(&mut self) {
        if self.page == 9 {
            self.translator = Default::default();
        }
        if self.page == 5 {
            self.vault.lock()
        }
        if self.page == 4 {
            self.image = None;
            self.recognized.clear();
            self.last_file = None;
        }
        if self.page == 7 {
            self.tasks.reset_home()
        }
        if self.page == 2 {
            self.json = json_work::Work::default()
        }
        self.status.clear();
    }
    fn switch_root(&mut self, ctx: &Context, page: usize) {
        self.page = page;
        self.focus = true;
        if page == HOME {
            self.excerpts.clear();
            self.query.clear();
            self.selected = 0;
        }
        if page == 6 && self.time.is_empty() {
            self.time = Local::now().timestamp().to_string()
        }
        let size = match page {
            HOME => [760., 540.],
            0 | 6 => [824., 560.],
            _ => [1000., 690.],
        };
        let available = ctx
            .input(|i| i.viewport().monitor_size)
            .unwrap_or(vec2(1920., 1080.));
        let size = vec2(size[0], size[1]).min(available - vec2(30., 75.));
        if let Some(r) = ctx.input(|i| i.viewport().outer_rect) {
            let pos = r.center() - size * 0.5;
            ctx.send_viewport_cmd(ViewportCommand::OuterPosition(pos2(
                pos.x,
                if r.min.y >= 0. { pos.y.max(0.) } else { pos.y },
            )));
        }
        ctx.send_viewport_cmd(ViewportCommand::InnerSize(size));
    }
    fn scan(&mut self, ctx: &Context, job: Job) {
        if self.busy {
            return;
        }
        self.go(ctx, 4);
        self.busy = true;
        self.last_file = match &job {
            Job::Read(file) => file.clone(),
            _ => None,
        };
        self.image = None;
        self.recognized.clear();
        self.status = "本机识别中…".into();
        if matches!(job, Job::Capture) {
            if self.floating[4] {
                ctx.send_viewport_cmd_to(Self::child_id(4), ViewportCommand::Minimized(true));
            }
            ctx.send_viewport_cmd(ViewportCommand::Minimized(true))
        }
        if self.worker.send(job).is_err() {
            self.status = "识别引擎已退出".into();
            self.busy = false
        }
    }
    fn refresh_hits(&mut self) {
        self.hits = search::find(&self.items, &self.query);
        let files = if !self.es {
            &self.local
        } else {
            &self.external
        };
        let mut rows = files.clone();
        let file_paths: std::collections::HashSet<_> = files
            .iter()
            .filter_map(|i| {
                if let Action::Open(p) = &i.1 {
                    Some(p)
                } else {
                    None
                }
            })
            .collect();
        for p in self.excerpts.keys() {
            if let Some(name) = p.file_name() {
                rows.push(Item(
                    name.to_string_lossy().into_owned(),
                    Action::Open(p.clone()),
                ))
            }
        }
        let parsed = crate::query::Query::parse(&self.query);
        let key = parsed.terms.join(" ");
        let now = Local::now().timestamp();
        rows.sort_by_cached_key(|Item(name, a)| {
            let Action::Open(p) = a else {
                return (0, String::new());
            };
            let lower = name.to_lowercase();
            let mut rank = if lower == key
                || p.file_stem()
                    .is_some_and(|s| s.to_string_lossy().to_lowercase() == key)
            {
                1000
            } else if lower.starts_with(&key) {
                700
            } else if lower.contains(&key) {
                500
            } else if file_paths.contains(p) {
                400
            } else {
                100
            };
            if let Some((n, t)) = self.use_history.get(p) {
                rank += (*n).min(10) * 10 + if now - *t < 86400 { 80 } else { 0 };
            }
            (u32::MAX - rank, lower)
        });
        let mut seen = std::collections::HashSet::new();
        for item in &self.hits {
            if let Action::Open(p) = &item.1 {
                seen.insert(p.to_string_lossy().to_lowercase());
            }
        }
        for row in rows {
            if let Action::Open(p) = &row.1 {
                if seen.insert(p.to_string_lossy().to_lowercase()) {
                    self.hits.push(row)
                }
            }
        }
        self.selected = self.selected.min(self.hits.len().saturating_sub(1));
    }
    fn events(&mut self, ctx: &Context) {
        while let Ok(event) = self.rx.try_recv() {
            let resume =
                self.busy && matches!(event, Event::Scan(..) | Event::Cancelled | Event::Error(_));
            if resume {
                self.busy = false;
                if self.floating[4] {
                    ctx.send_viewport_cmd_to(Self::child_id(4), ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd_to(Self::child_id(4), ViewportCommand::Focus);
                } else {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus)
                }
            }
            match event {
                Event::Hotkey(s) => self.hot_message = s,
                Event::Restored => {
                    ctx.send_viewport_cmd(ViewportCommand::Focus);
                    self.focus = true;
                }
                Event::Home => {
                    self.go(ctx, HOME);
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                    ctx.send_viewport_cmd(ViewportCommand::Focus)
                }
                Event::Exit => ctx.send_viewport_cmd(ViewportCommand::Close),
                Event::Capture => self.scan(ctx, Job::Capture),
                Event::Everything(q, rows, online, elapsed) => {
                    self.es = online;
                    if !crate::query::Query::parse(&q).body {
                        self.elapsed = elapsed;
                    }
                    if self.query == q {
                        self.external = rows;
                        self.refresh_hits()
                    }
                }
                Event::Library(s) => self.index_state = s,
                Event::Body(q, rows) => {
                    if q == self.query {
                        self.excerpts = rows.into_iter().collect();
                        self.refresh_hits()
                    }
                }
                Event::Count(n) => self.file_count = n,
                Event::Local(q, rows) => {
                    if self.query == q {
                        self.local = rows;
                        self.refresh_hits()
                    }
                }
                Event::Index(mut v) => {
                    self.items.append(&mut v);
                    if !self.query.is_empty() {
                        self.refresh_hits()
                    }
                }
                Event::Toggle => {
                    if ctx.input(|i| i.focused && i.viewport().minimized != Some(true)) {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(true))
                    } else {
                        ctx.send_viewport_cmd(ViewportCommand::Minimized(false));
                        ctx.send_viewport_cmd(ViewportCommand::Focus);
                        self.focus = true
                    }
                }
                Event::Scan(s, image, t) => {
                    if self.page != 4 && !self.floating[4] {
                        continue;
                    }
                    self.recognized = s;
                    self.ocr_status(format!("识别完成 · {t} ms"));
                    self.image =
                        image.map(|v| ctx.load_texture("preview", v, TextureOptions::LINEAR));
                }
                Event::Cancelled => self.ocr_status("已取消截图".into()),
                Event::Error(s) => self.ocr_status(s),
                Event::Software(s) => self.packages.complete(ctx, &self.tx, s),
            }
        }
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone()))
        {
            self.scan(ctx, Job::Read(Some(path)))
        }
    }
    fn theme(&mut self, ctx: &Context) {
        let dark = match self.settings["theme"].as_str() {
            Some("dark") => true,
            Some("light") => false,
            _ => ctx.system_theme() == Some(Theme::Dark),
        };
        let mut v = if dark {
            Visuals::dark()
        } else {
            Visuals::light()
        };
        let (accent, tint) = match self.settings["accent"].as_str() {
            Some("teal") => ([20, 102, 88], [132, 217, 196]),
            Some("violet") => ([103, 70, 161], [203, 177, 246]),
            Some("graphite") => ([75, 84, 98], [189, 199, 213]),
            _ => ([36, 87, 175], [155, 188, 249]),
        };
        self.accent = Color32::from_rgb(
            if dark { tint[0] } else { accent[0] },
            if dark { tint[1] } else { accent[1] },
            if dark { tint[2] } else { accent[2] },
        );
        v.widgets.inactive.bg_stroke = Stroke::new(
            1.,
            if dark {
                Color32::from_gray(86)
            } else {
                Color32::from_rgb(208, 218, 232)
            },
        );
        v.panel_fill = if dark {
            Color32::from_rgb(32, 42, 59)
        } else {
            Color32::WHITE
        };
        v.widgets.noninteractive.fg_stroke.color = if dark {
            Color32::from_rgb(220, 230, 245)
        } else {
            Color32::from_rgb(44, 64, 91)
        };
        v.widgets.inactive.fg_stroke.color = v.widgets.noninteractive.fg_stroke.color;
        v.widgets.noninteractive.bg_stroke = Stroke::new(
            1.,
            if dark {
                Color32::from_gray(66)
            } else {
                Color32::from_rgb(215, 220, 228)
            },
        );
        v.widgets.inactive.weak_bg_fill = if dark {
            Color32::from_gray(53)
        } else {
            Color32::from_rgb(243, 246, 250)
        };
        v.widgets.hovered.weak_bg_fill = v.panel_fill.lerp_to_gamma(self.accent, 0.11);
        v.widgets.hovered.bg_stroke =
            Stroke::new(1., v.panel_fill.lerp_to_gamma(self.accent, 0.42));
        v.widgets.hovered.fg_stroke.color = self.accent;
        v.widgets.active.bg_stroke = Stroke::new(1., self.accent);
        v.widgets.active.weak_bg_fill = v.panel_fill.lerp_to_gamma(self.accent, 0.17);
        v.selection.bg_fill = v
            .panel_fill
            .lerp_to_gamma(self.accent, if dark { 0.2 } else { 0.12 });
        v.selection.stroke = Stroke::new(1., self.accent);
        v.hyperlink_color = self.accent;
        for w in [
            &mut v.widgets.inactive,
            &mut v.widgets.active,
            &mut v.widgets.hovered,
        ] {
            w.corner_radius = CornerRadius::same(7)
        }
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            s.spacing.button_padding = vec2(10., 6.);
            s.spacing.item_spacing = vec2(7., 8.);
            s.spacing.interact_size.y = 28.;
            s.text_styles
                .insert(TextStyle::Small, FontId::proportional(11.5));
            for t in [TextStyle::Body, TextStyle::Button] {
                s.text_styles.insert(t, FontId::proportional(13.));
            }
            s.text_styles.insert(
                TextStyle::Heading,
                FontId::new(17., FontFamily::Name("yahei".into())),
            );
        });
    }
}
impl eframe::App for App {
    #[cfg(feature = "ui-smoke")]
    fn raw_input_hook(&mut self, ctx: &Context, raw: &mut RawInput) {
        self.probe.tick(ctx, raw)
    }
    fn clear_color(&self, _: &Visuals) -> [f32; 4] {
        [0.; 4]
    }
    fn update(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.events(ctx);
        self.theme(ctx);
        if self.page == 5 && ctx.input(|i| i.viewport().minimized == Some(true)) {
            self.vault.lock()
        }
        self.vault.tick(ctx);
        if ctx.input(|i| i.viewport().close_requested()) {
            if let Err(e) = self.save_note() {
                ctx.send_viewport_cmd(ViewportCommand::CancelClose);
                self.status = e
            }
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            if self.page == HOME {
                if self.query.is_empty() {
                    ctx.send_viewport_cmd(ViewportCommand::Minimized(true))
                } else {
                    self.query.clear();
                    self.focus = true
                }
            } else {
                self.go(ctx, HOME)
            }
        }
        ctx.request_repaint_after(Duration::from_secs(1));
        let bg = if ctx.style().visuals.dark_mode {
            Color32::from_rgb(28, 29, 32)
        } else {
            Color32::from_rgb(240, 244, 249)
        };
        CentralPanel::default()
            .frame(Frame::new().fill(bg).corner_radius(12))
            .show(ctx, |ui| {
                if self.page == HOME {
                    self.home(ui)
                } else {
                    self.tools(ui)
                }
            });
        self.children(ctx, bg);
    }
}
