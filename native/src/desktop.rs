use crate::{ocr, search::Item};
use eframe::egui::{ColorImage, Context};
use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    sync::mpsc::{self, Receiver, Sender},
    thread,
    time::{Duration, Instant},
};
use windows::{
    core::{w, HSTRING, PWSTR},
    Win32::{
        System::DataExchange::*,
        UI::{Controls::Dialogs::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};
pub enum Event {
    Restored,
    Local(String, Vec<Item>),
    Count(usize),
    Body(String, Vec<(PathBuf, String)>),
    Library(String),
    Toggle,
    Home,
    Capture,
    Exit,
    Hotkey(String),
    Everything(String, Vec<Item>, bool, u128),
    Error(String),
    Scan(String, Option<ColorImage>, u128),
    Index(Vec<Item>),
    Software(String),
    Cancelled,
}
use std::sync::atomic::{AtomicIsize, Ordering};
pub static MAIN_WINDOW: AtomicIsize = AtomicIsize::new(0);
pub fn send(tx: &Sender<Event>, ctx: &Context, mut e: Event) {
    if matches!(
        e,
        Event::Toggle
            | Event::Home
            | Event::Exit
            | Event::Scan(..)
            | Event::Error(_)
            | Event::Cancelled
            | Event::Capture
    ) {
        let hwnd = windows::Win32::Foundation::HWND(MAIN_WINDOW.load(Ordering::Relaxed) as _);
        unsafe {
            if !hwnd.0.is_null() && IsIconic(hwnd).as_bool() {
                if matches!(e, Event::Toggle) {
                    e = Event::Restored
                }
                let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            }
        }
    }
    let _ = tx.send(e);
    ctx.request_repaint();
}
pub fn hotkeys(ctx: Context, tx: Sender<Event>) -> Sender<String> {
    let (input, rx) = mpsc::channel::<String>();
    thread::spawn(move || unsafe {
        let mut msg = MSG::default();
        loop {
            if let Ok(value) = rx.try_recv() {
                let mut mods = MOD_NOREPEAT;
                let mut code = 0;
                for s in value.to_lowercase().split('+') {
                    match s.trim() {
                        "alt" => mods |= MOD_ALT,
                        "shift" => mods |= MOD_SHIFT,
                        "ctrl" | "control" => mods |= MOD_CONTROL,
                        "win" => mods |= MOD_WIN,
                        "space" => code = 32,
                        k if k.len() == 1 && k.as_bytes()[0].is_ascii_alphanumeric() => {
                            code = k.as_bytes()[0].to_ascii_uppercase() as u32
                        }
                        _ => {}
                    }
                }
                let _ = UnregisterHotKey(None, 1);
                if code == 0 || mods == MOD_NOREPEAT || RegisterHotKey(None, 1, mods, code).is_err()
                {
                    let msg = if RegisterHotKey(None, 1, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, 32)
                        .is_ok()
                    {
                        format!("{value} 被占用，已临时使用 Ctrl+Shift+Space")
                    } else {
                        "快捷键不可用，请在设置中更换".into()
                    };
                    send(&tx, &ctx, Event::Hotkey(msg))
                } else {
                    send(&tx, &ctx, Event::Hotkey(String::new()))
                }
            }
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_HOTKEY {
                    send(&tx, &ctx, Event::Toggle)
                }
            }
            thread::sleep(Duration::from_millis(45));
        }
    });
    input
}
pub fn pick() -> Option<PathBuf> {
    choose(false)
}
pub fn choose(backup: bool) -> Option<PathBuf> {
    unsafe {
        let mut buf = vec![0u16; 32768];
        let mut spec = OPENFILENAMEW {
            lStructSize: std::mem::size_of::<OPENFILENAMEW>() as u32,
            lpstrFile: PWSTR(buf.as_mut_ptr()),
            nMaxFile: buf.len() as u32,
            lpstrFilter: if backup {
                w!("加密备份\0*.json;*.backup;*.vault\0所有文件\0*.*\0\0")
            } else {
                w!("图片文件\0*.png;*.jpg;*.jpeg;*.bmp;*.webp;*.gif\0\0")
            },
            Flags: OFN_FILEMUSTEXIST | OFN_NOCHANGEDIR,
            ..Default::default()
        };
        if !GetOpenFileNameW(&mut spec).as_bool() {
            return None;
        }
        Some(PathBuf::from(String::from_utf16_lossy(
            &buf[..buf.iter().position(|c| *c == 0)?],
        )))
    }
}
pub fn launch(path: &std::ffi::OsStr) -> bool {
    unsafe {
        ShellExecuteW(
            None,
            w!("open"),
            &HSTRING::from(path),
            None,
            None,
            SW_SHOWNORMAL,
        )
        .0 as usize
            > 32
    }
}
pub fn locate(path: &std::path::Path) {
    let _ = Command::new("explorer.exe")
        .arg(format!("/select,{}", path.display()))
        .spawn();
}
pub enum Job {
    Capture,
    Read(Option<PathBuf>),
}
pub fn worker(ctx: Context, tx: Sender<Event>) -> Sender<Job> {
    let (sender, rx): (Sender<Job>, Receiver<Job>) = mpsc::channel();
    thread::spawn(move || {
        let engine = ocr::engine();
        while let Ok(job) = rx.recv() {
            let file = match job {
                Job::Read(p) => p,
                Job::Capture => unsafe {
                    thread::sleep(Duration::from_millis(200));
                    let seq = GetClipboardSequenceNumber();
                    if !launch("ms-screenclip:".as_ref()) {
                        send(&tx, &ctx, Event::Error("无法打开系统截图工具".into()));
                        continue;
                    }
                    let start = Instant::now();
                    while GetClipboardSequenceNumber() == seq
                        && start.elapsed().as_secs() < 30
                        && GetAsyncKeyState(27) >= 0
                    {
                        thread::sleep(Duration::from_millis(35))
                    }
                    thread::sleep(Duration::from_millis(100));
                    if seq == GetClipboardSequenceNumber() || IsClipboardFormatAvailable(8).is_err()
                    {
                        send(&tx, &ctx, Event::Cancelled);
                        continue;
                    }
                    None
                },
            };
            let t = Instant::now();
            let result = match &engine {
                Ok(e) => match ocr::read(e, file) {
                    Ok((s, image)) => Event::Scan(s, image, t.elapsed().as_millis()),
                    Err(e) => Event::Error(format!("无法识别图片，请检查文件或剪贴板。{e}")),
                },
                Err(_) => Event::Error("请在系统中安装 OCR 语言包".into()),
            };
            send(&tx, &ctx, result);
        }
    });
    sender
}
pub fn winget(ctx: Context, tx: Sender<Event>, verb: &'static str, query: String) {
    thread::spawn(move || {
        let mut cmd = Command::new("winget.exe");
        cmd.creation_flags(0x08000000).arg(verb);
        if !query.is_empty() {
            if matches!(verb, "show" | "install" | "upgrade" | "uninstall") {
                cmd.args(["--id", &query, "--exact"]);
            } else {
                cmd.args(["--query", &query]);
            }
        }
        cmd.arg("--disable-interactivity");
        let output = match cmd.output() {
            Ok(o) => format!(
                "{}\n{}",
                String::from_utf8_lossy(&o.stdout),
                String::from_utf8_lossy(&o.stderr)
            ),
            Err(e) => format!("无法运行 WinGet · {e}"),
        };
        send(&tx, &ctx, Event::Software(output))
    });
}
