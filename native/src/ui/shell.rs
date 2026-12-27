use super::{desktop, thread, Action, Context, Duration, Event, Item, Sender};
use std::sync::mpsc;
use windows::{
    core::w,
    Win32::{
        Foundation::*,
        System::{Com::*, Registry::*},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
pub fn apps() -> windows::core::Result<Vec<Item>> {
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
        struct Apartment;
        impl Drop for Apartment {
            fn drop(&mut self) {
                unsafe { CoUninitialize() }
            }
        }
        let _guard = Apartment;
        let dir: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let list: IEnumShellItems = dir.BindToHandler(None, &BHID_EnumItems)?;
        let mut items = vec![];
        let mut arr = [None];
        while list.Next(&mut arr, None).is_ok() {
            let Some(it) = arr[0].take() else { break };
            let read = |kind| -> Option<String> {
                let p = it.GetDisplayName(kind).ok()?;
                let s = p.to_string().ok();
                CoTaskMemFree(Some(p.0.cast()));
                s
            };
            if let (Some(name), Some(key)) =
                (read(SIGDN_NORMALDISPLAY), read(SIGDN_PARENTRELATIVEPARSING))
            {
                if key.contains('!') {
                    items.push(Item(
                        name,
                        Action::Open(format!("shell:AppsFolder\\{key}").into()),
                    ))
                }
            }
        }
        Ok(items)
    }
}
pub fn startup_enabled() -> bool {
    unsafe {
        let mut key = HKEY::default();
        if RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            0,
            KEY_QUERY_VALUE,
            &mut key,
        ) != ERROR_SUCCESS
        {
            return false;
        }
        let active =
            RegQueryValueExW(key, w!("UToolsNative"), None, None, None, None) == ERROR_SUCCESS;
        let _ = RegCloseKey(key);
        active
    }
}
pub fn startup(on: bool) -> Result<(), String> {
    unsafe {
        let mut key = HKEY::default();
        let path = std::env::current_exe().map_err(|e| e.to_string())?;
        RegOpenKeyExW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run"),
            0,
            KEY_SET_VALUE,
            &mut key,
        )
        .ok()
        .map_err(|e| e.to_string())?;
        let name = w!("UToolsNative");
        let code = if on {
            let data: Vec<u8> = format!("\"{}\"\0", path.display())
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect();
            RegSetValueExW(key, name, 0, REG_SZ, Some(&data))
        } else {
            RegDeleteValueW(key, name)
        };
        let _ = RegCloseKey(key);
        if code == ERROR_FILE_NOT_FOUND && !on {
            return Ok(());
        }
        code.ok().map_err(|e| e.to_string())
    }
}
struct TrayIcon(HICON);
impl TrayIcon {
    fn load(width: i32, height: i32) -> windows::core::Result<Self> {
        let bytes = include_bytes!("../../../build/tray-icon.png");
        // Windows expects a PNG icon resource, not an ICO directory.
        unsafe {
            CreateIconFromResourceEx(bytes, true, 0x30000, width, height, LR_DEFAULTCOLOR).map(Self)
        }
    }
}
impl Drop for TrayIcon {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}
#[test]
fn tray_resource_scales() {
    use windows::Win32::Graphics::Gdi::{DeleteObject, GetObjectW, BITMAP};
    for side in [16, 20, 24, 32] {
        let icon = TrayIcon::load(side, side).unwrap();
        unsafe {
            let mut info = ICONINFO::default();
            GetIconInfo(icon.0, &mut info).unwrap();
            let mut bitmap = BITMAP::default();
            let len = std::mem::size_of::<BITMAP>() as i32;
            assert_eq!(
                GetObjectW(
                    info.hbmColor,
                    len,
                    Some((&mut bitmap as *mut BITMAP).cast())
                ),
                len
            );
            let _ = DeleteObject(info.hbmColor);
            let _ = DeleteObject(info.hbmMask);
            assert_eq!((bitmap.bmWidth, bitmap.bmHeight), (side, side));
        }
    }
}
pub struct Tray(isize);
impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = PostMessageW(HWND(self.0 as _), WM_CLOSE, None, None);
        }
    }
}
pub fn tray(ctx: Context, tx: Sender<Event>) -> Option<Tray> {
    if std::env::var_os("UTOOLS_NATIVE_TEST_DIR").is_some() {
        return None;
    }
    let (reply, rx) = mpsc::channel();
    thread::spawn(move || unsafe {
        let Ok(icon) = TrayIcon::load(GetSystemMetrics(SM_CXSMICON), GetSystemMetrics(SM_CYSMICON))
        else {
            return;
        };
        let Ok(hwnd) = CreateWindowExW(
            WINDOW_EX_STYLE(0),
            w!("STATIC"),
            w!("uToolsNativeTray"),
            WINDOW_STYLE(0),
            0,
            0,
            0,
            0,
            None,
            None,
            None,
            None,
        ) else {
            return;
        };
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd,
            uID: 1,
            uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP,
            uCallbackMessage: WM_APP + 3,
            hIcon: icon.0,
            ..Default::default()
        };
        for (dest, c) in data.szTip.iter_mut().zip("uTools Lite".encode_utf16()) {
            *dest = c
        }
        if !Shell_NotifyIconW(NIM_ADD, &data).as_bool() {
            let _ = DestroyWindow(hwnd);
            return;
        }
        let _ = reply.send(hwnd.0 as isize);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            if msg.message == WM_CLOSE {
                break;
            }
            if msg.message == WM_APP + 3 {
                match msg.lParam.0 as u32 {
                    WM_LBUTTONUP => desktop::send(&tx, &ctx, Event::Home),
                    WM_RBUTTONUP => {
                        let Ok(menu) = CreatePopupMenu() else {
                            continue;
                        };
                        let _ = AppendMenuW(menu, MF_STRING, 1, w!("打开启动器"));
                        let _ = AppendMenuW(menu, MF_STRING, 2, w!("截图文字识别"));
                        let _ = AppendMenuW(menu, MF_STRING, 3, w!("退出"));
                        let mut pt = POINT::default();
                        let _ = GetCursorPos(&mut pt);
                        let _ = SetForegroundWindow(hwnd);
                        let choice = TrackPopupMenu(
                            menu,
                            TPM_RETURNCMD | TPM_RIGHTBUTTON,
                            pt.x,
                            pt.y,
                            0,
                            hwnd,
                            None,
                        )
                        .0;
                        let _ = DestroyMenu(menu);
                        match choice {
                            1 => desktop::send(&tx, &ctx, Event::Home),
                            2 => desktop::send(&tx, &ctx, Event::Capture),
                            3 => desktop::send(&tx, &ctx, Event::Exit),
                            _ => {}
                        }
                    }
                    _ => {}
                }
            } else {
                DispatchMessageW(&msg);
            }
        }
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        let _ = DestroyWindow(hwnd);
    });
    rx.recv_timeout(Duration::from_secs(2)).ok().map(Tray)
}
