use crate::{
    desktop::{send, Event},
    search::{Action, Item},
};
use eframe::egui::Context;
use std::{
    env, fs,
    os::windows::fs::MetadataExt,
    path::PathBuf,
    sync::mpsc::{self, Sender},
    thread,
    time::Duration,
};
#[link(name = "kernel32")]
extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
}
struct Entry {
    path: PathBuf,
    lower: String,
}
fn roots() -> Vec<PathBuf> {
    let mut roots = vec![];
    for drive in ('C'..='Z').rev() {
        let path = format!("{drive}:\\");
        let wide: Vec<u16> = path.encode_utf16().chain([0]).collect();
        if unsafe { GetDriveTypeW(wide.as_ptr()) } == 3 {
            roots.push(PathBuf::from(path))
        }
    }
    if let Some(home) = env::var_os("USERPROFILE") {
        for n in ["Downloads", "Documents", "Desktop"] {
            roots.push(PathBuf::from(&home).join(n))
        }
    }
    roots
}
fn lookup(entries: &[Entry], query: &str) -> Vec<Item> {
    let parsed = crate::query::Query::parse(query);
    let tokens = &parsed.terms;
    let mut results = vec![];
    if parsed.body || (tokens.is_empty() && parsed.ext.is_empty() && !parsed.week) {
        return vec![];
    }
    for e in entries {
        if tokens.iter().all(|token| {
            if token.starts_with('.') && token.len() > 1 {
                e.lower.ends_with(token)
            } else {
                e.lower.contains(token)
            }
        }) && parsed.accepts(&e.path)
        {
            results.push(Item(
                e.path
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                Action::Open(e.path.clone()),
            ));
            if results.len() == 200 {
                break;
            }
        }
    }
    results
}
pub fn spawn(ctx: Context, tx: Sender<Event>) -> Sender<String> {
    let (input, rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        if env::var_os("UTOOLS_NATIVE_TEST_DIR").is_some() {
            return;
        }
        let mut dirs = roots();
        let mut visited = std::collections::HashSet::new();
        let mut entries = vec![];
        let mut last_query = String::new();
        let mut next = 5000;
        loop {
            let mut update = false;
            match rx.try_recv() {
                Ok(s) => {
                    last_query = s;
                    update = true
                }
                Err(mpsc::TryRecvError::Disconnected) => return,
                _ => {}
            }
            while let Ok(s) = rx.try_recv() {
                last_query = s;
                update = true;
            }
            if update || entries.len() >= next {
                if !last_query.is_empty() {
                    send(
                        &tx,
                        &ctx,
                        Event::Local(last_query.clone(), lookup(&entries, &last_query)),
                    )
                }
                if entries.len() >= next {
                    next += 25000;
                    send(&tx, &ctx, Event::Count(entries.len()))
                }
            }
            if dirs.is_empty() || entries.len() >= 600000 {
                break;
            }
            let dir = dirs.pop().unwrap();
            if !visited.insert(dir.clone()) {
                continue;
            }
            let Ok(files) = fs::read_dir(dir) else {
                continue;
            };
            for file in files.flatten() {
                let Ok(m) = file.metadata() else { continue };
                if m.file_attributes() & 0x406 != 0 {
                    continue;
                }
                let lower = file.file_name().to_string_lossy().to_lowercase();
                if lower.starts_with('.')
                    || matches!(
                        lower.as_str(),
                        "node_modules"
                            | "winsxs"
                            | "perflogs"
                            | "recovery"
                            | "system volume information"
                            | "installer"
                            | "package cache"
                            | "target"
                            | "appdata"
                            | "$recycle.bin"
                    )
                {
                    continue;
                }
                if m.is_dir() {
                    dirs.push(file.path())
                }
                entries.push(Entry {
                    path: file.path(),
                    lower,
                });
                if entries.len() >= 600000 {
                    break;
                }
            }
            if visited.len() % 100 == 0 {
                thread::sleep(Duration::from_millis(8))
            }
        }
        send(&tx, &ctx, Event::Count(entries.len()));
        loop {
            if !last_query.is_empty() {
                send(
                    &tx,
                    &ctx,
                    Event::Local(last_query.clone(), lookup(&entries, &last_query)),
                )
            }
            let Ok(q) = rx.recv() else { break };
            last_query = q;
            while let Ok(q) = rx.try_recv() {
                last_query = q
            }
        }
    });
    input
}
#[test]
fn filter() {
    let rows = vec![Entry {
        path: "main.rs".into(),
        lower: "main.rs".into(),
    }];
    assert_eq!(lookup(&rows, "mai .rs").len(), 1);
    assert!(lookup(&rows, ".r").is_empty());
}
