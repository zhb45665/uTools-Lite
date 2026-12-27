use crate::{
    desktop::{self, Event},
    query::Query,
    search::{Action, Item},
};
use eframe::egui::Context;
use everything_sdk_sys::*;
use std::{
    io::{BufRead, BufReader, Write},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
use windows52::core::{PCWSTR, PWSTR};

// The SDK has global state. Only the single-threaded helper calls it.
fn lookup(q: &str) -> Option<Vec<PathBuf>> {
    let wide: Vec<_> = q.encode_utf16().chain([0]).collect();
    unsafe {
        Everything_Reset();
        if q.is_empty() {
            return (Everything_GetMajorVersion() != 0).then(Vec::new);
        }
        Everything_SetSearchW(PCWSTR(wide.as_ptr()));
        Everything_SetMax(200);
        if !Everything_QueryW(true.into()).as_bool() {
            return None;
        }
        let mut buf = vec![0u16; 32768];
        let mut rows = vec![];
        for i in 0..Everything_GetNumResults().min(200) {
            let n = Everything_GetResultFullPathNameW(i, PWSTR(buf.as_mut_ptr()), buf.len() as u32)
                as usize;
            if n > 0 && n < buf.len() {
                let p = PathBuf::from(String::from_utf16_lossy(&buf[..n]));
                if p.is_absolute() {
                    rows.push(p)
                }
            }
        }
        Some(rows)
    }
}
pub fn helper() {
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines().map_while(Result::ok) {
        let Ok(q) = serde_json::from_str::<String>(&line) else {
            break;
        };
        if writeln!(out, "{}", serde_json::json!(lookup(&q)))
            .and_then(|_| out.flush())
            .is_err()
        {
            break;
        }
    }
}
struct Worker {
    child: Child,
    rx: Receiver<Option<Vec<PathBuf>>>,
}
impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Worker {
    fn new() -> Option<Self> {
        let mut child = Command::new(std::env::current_exe().ok()?)
            .arg("--everything-worker")
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .ok()?;
        let out = child.stdout.take()?;
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx
                    .send(serde_json::from_str(&line).unwrap_or(None))
                    .is_err()
                {
                    break;
                }
            }
        });
        Some(Self { child, rx })
    }
    fn request(&mut self, q: &str, rx: &Receiver<String>) -> Result<Option<Vec<PathBuf>>, String> {
        if writeln!(
            self.child.stdin.as_mut().unwrap(),
            "{}",
            serde_json::json!(q)
        )
        .is_err()
        {
            return Ok(None);
        }
        let started = Instant::now();
        loop {
            match self.rx.recv_timeout(Duration::from_millis(25)) {
                Ok(rows) => return Ok(rows),
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(None),
                _ => {}
            }
            if started.elapsed() >= Duration::from_millis(100) {
                if let Ok(next) = rx.try_recv() {
                    return Err(next);
                }
            }
            if started.elapsed() >= Duration::from_millis(1800) {
                return Ok(None);
            }
        }
    }
}
pub fn spawn(ctx: Context, tx: Sender<Event>) -> Sender<String> {
    let (input, rx) = mpsc::channel::<String>();
    thread::spawn(move || {
        if std::env::var_os("UTOOLS_NATIVE_TEST_DIR").is_some()
            && std::env::var_os("UTOOLS_TEST_SEARCH").is_none()
        {
            return;
        }
        let mut worker = Worker::new();
        let mut fallback = None;
        let mut q = String::new();
        let mut online = false;
        loop {
            let parsed = Query::parse(&q);
            let search = parsed.everything();
            let start = Instant::now();
            let rows = if parsed.body || search.trim().is_empty() && !q.is_empty() {
                Some(vec![])
            } else {
                if worker.is_none() {
                    worker = Worker::new();
                }
                let paths = match worker.as_mut().map(|w| w.request(&search, &rx)) {
                    Some(Ok(rows)) => rows,
                    Some(Err(next)) => {
                        worker = None;
                        q = next;
                        while let Ok(next) = rx.try_recv() {
                            q = next
                        }
                        continue;
                    }
                    None => None,
                };
                online = paths.is_some();
                paths
            };
            if !online {
                worker = None;
                if !parsed.body {
                    let local = fallback
                        .get_or_insert_with(|| crate::files::spawn(ctx.clone(), tx.clone()));
                    let _ = local.send(q.clone());
                }
            } else {
                fallback = None;
            }
            let items = rows
                .unwrap_or_default()
                .into_iter()
                .filter_map(|p| {
                    Some(Item(
                        p.file_name()?.to_string_lossy().into_owned(),
                        Action::Open(p),
                    ))
                })
                .collect();
            desktop::send(
                &tx,
                &ctx,
                Event::Everything(q.clone(), items, online, start.elapsed().as_millis()),
            );
            let Ok(next) = rx.recv() else { break };
            q = next;
            thread::sleep(Duration::from_millis(36));
            while let Ok(next) = rx.try_recv() {
                q = next
            }
        }
    });
    input
}
#[test]
#[ignore]
fn live_sdk() {
    let folder = std::env::current_dir().unwrap().join("src").join("ui");
    for q in [
        "translate.rs",
        "translate ext:rs",
        "ext:rs content:粘贴并翻译",
    ] {
        let t = Instant::now();
        let list = lookup(&format!("\"{}\\\" {q}", folder.display())).unwrap();
        println!("{q} {} {:?}", list.len(), t.elapsed());
        assert!(list.iter().any(|p| p.ends_with("translate.rs")));
    }
}
