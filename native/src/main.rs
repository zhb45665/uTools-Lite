#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod convert;
mod desktop;
mod everything;
mod files;
mod fulltext;
#[cfg(test)]
mod legacy_test;
mod ocr;
mod query;
mod search;
mod store;
mod ui;
mod vault;
fn main() {
    if std::env::args_os().nth(1).as_deref() == Some(std::ffi::OsStr::new("--everything-worker")) {
        everything::helper();
        return;
    }
    if std::env::var_os("UTOOLS_NATIVE_TEST_DIR").is_none() && !primary_instance() {
        return;
    }
    let file = std::env::args_os()
        .nth(1)
        .and_then(|p| std::path::absolute(p).ok());
    unsafe {
        if let Err(e) = ui::run(file) {
            if let Some(dir) = std::env::var_os("UTOOLS_NATIVE_TEST_DIR") {
                let _ = std::fs::write(std::path::PathBuf::from(dir).join("error.txt"), &e);
                std::process::exit(1);
            }
            use windows::{
                core::{w, HSTRING},
                Win32::UI::WindowsAndMessaging::*,
            };
            let _ = MessageBoxW(
                None,
                &HSTRING::from(e.to_string()),
                w!("启动器初始化失败"),
                MB_ICONERROR,
            );
        }
    }
}

fn primary_instance() -> bool {
    use windows::{
        core::w,
        Win32::{
            Foundation::{GetLastError, ERROR_ALREADY_EXISTS},
            UI::WindowsAndMessaging::*,
        },
    };
    #[link(name = "kernel32")]
    extern "system" {
        fn CreateMutexW(
            sa: *const std::ffi::c_void,
            owned: i32,
            name: *const u16,
        ) -> *mut std::ffi::c_void;
    }
    unsafe {
        // The system closes this handle at process exit.
        let lock = CreateMutexW(
            std::ptr::null(),
            0,
            w!("Local\\uToolsLiteRust_0c54780d_2307").as_ptr(),
        );
        if lock.is_null() || GetLastError() != ERROR_ALREADY_EXISTS {
            return true;
        }
        if let Ok(hwnd) = FindWindowW(None, w!("uTools Lite · Rust")) {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
            let _ = SetForegroundWindow(hwnd);
        }
    }
    false
}
