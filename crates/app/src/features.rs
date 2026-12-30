//! Rename, peek, snapping, sorting, the tray icon and start-with-Windows.
use super::*;
use std::os::windows::process::CommandExt;

pub const HOTKEY_PEEK: i32 = 1;
const WM_TRAY: u32 = WM_APP + 1;
const TRAY_NEW: usize = 101;
const TRAY_PEEK: usize = 102;
const TRAY_STARTUP: usize = 103;
const TRAY_THEME: usize = 104;
const TRAY_EXIT: usize = 105;
const SNAP: i32 = 12;
const CONTROLLER: PCWSTR = w!("MOFenceController");
const RENAME: PCWSTR = w!("MOFenceRename");
const RUN_KEY: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
const RUN_VALUE: PCWSTR = w!("MOFence");

fn fence_windows() -> Vec<HWND> {
    with(|s| s.windows.keys().map(|&k| HWND(k as *mut _)).collect())
}

/// Brings every fence above other applications, or sends them back to the desktop.
pub unsafe fn set_peek(on: bool) {
    if with(|s| std::mem::replace(&mut s.peek, on)) == on { return; }
    let windows = fence_windows();
    unsafe {
        for &hwnd in &windows {
            let after = if on { HWND_TOPMOST } else { HWND_NOTOPMOST };
            let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE;
            let _ = SetWindowPos(hwnd, Some(after), 0, 0, 0, 0, flags);
            if !on { let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0, flags); }
        }
        // Focus one fence so that Esc works immediately.
        if on && let Some(&first) = windows.first() {
            let _ = SetForegroundWindow(first);
        }
    }
}

pub unsafe fn new_fence(at: POINT) {
    let fence = Fence::new("New fence", Point { x: at.x as f32, y: at.y as f32 });
    with(|s| if let Some(ws) = s.config.active_workspace_mut() { ws.fences.push(fence.clone()); });
    persist();
    if let Err(error) = unsafe { create_window(&fence) } { tracing::error!(%error, "could not create fence"); }
}

/// Aligns a fence being dragged with screen edges and with other fences.
pub unsafe fn snap(hwnd: HWND, rect: &mut RECT) {
    let distance = scale(hwnd, SNAP);
    let (width, height) = (rect.right - rect.left, rect.bottom - rect.top);
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    unsafe {
        let mut monitor = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(MonitorFromRect(rect, MONITOR_DEFAULTTONEAREST), &mut monitor).as_bool() {
            let w = monitor.rcWork;
            xs.extend([w.left, w.right - width]);
            ys.extend([w.top, w.bottom - height]);
        }
        for other in fence_windows() {
            let mut o = RECT::default();
            if other == hwnd || GetWindowRect(other, &mut o).is_err() { continue; }
            // Same edge, or side by side with a small gap.
            xs.extend([o.left, o.right - width, o.right + distance / 2, o.left - width - distance / 2]);
            ys.extend([o.top, o.bottom - height, o.bottom + distance / 2, o.top - height - distance / 2]);
        }
    }
    let nearest = |value: i32, targets: &[i32]| targets.iter().copied()
        .filter(|t| (t - value).abs() <= distance).min_by_key(|t| (t - value).abs()).unwrap_or(value);
    let (left, top) = (nearest(rect.left, &xs), nearest(rect.top, &ys));
    *rect = RECT { left, top, right: left + width, bottom: top + height };
}

pub fn sort_items(fence: &mut Fence, by_type: bool) {
    fence.items.sort_by_cached_key(|i| {
        let path = std::path::Path::new(&i.path);
        let kind = if !by_type { String::new() } else if path.is_dir() { String::new() } else {
            format!(".{}", path.extension().and_then(|e| e.to_str()).unwrap_or("").to_lowercase())
        };
        (kind, i.display_name.to_lowercase())
    });
}

pub fn show_in_explorer(path: &str) {
    // explorer.exe needs the quotes around the path only, not around the whole switch.
    let result = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
    if let Err(error) = result { tracing::error!(%error, "could not open Explorer"); }
}

fn starts_with_windows() -> bool {
    unsafe { RegGetValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE, RRF_RT_REG_SZ, None, None, None).is_ok() }
}

unsafe fn toggle_startup() {
    unsafe {
        if starts_with_windows() {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE);
        } else if let Ok(exe) = std::env::current_exe() {
            let value = wide(&format!("\"{}\"", exe.display()));
            let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN_KEY, RUN_VALUE, REG_SZ.0,
                Some(value.as_ptr() as *const _), (value.len() * 2) as u32);
        }
    }
}

unsafe fn add_tray_icon(hwnd: HWND) {
    unsafe {
        let mut data = NOTIFYICONDATAW {
            cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: 1,
            uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default()
        };
        let logo = include_bytes!("../../../assets/logo48.png");
        data.hIcon = CreateIconFromResourceEx(logo, true, 0x0003_0000, 32, 32, LR_DEFAULTCOLOR).unwrap_or_default();
        for (slot, c) in data.szTip.iter_mut().zip("MO Fence".encode_utf16()) { *slot = c; }
        let _ = Shell_NotifyIconW(NIM_ADD, &data);
    }
}

unsafe fn tray_menu(hwnd: HWND) {
    unsafe {
        let Ok(menu) = CreatePopupMenu() else { return };
        let checked = if starts_with_windows() { MF_CHECKED } else { MF_UNCHECKED };
        let _ = AppendMenuW(menu, MF_STRING, TRAY_NEW, w!("New fence"));
        let _ = AppendMenuW(menu, MF_STRING, TRAY_PEEK, w!("Show fences above apps\tCtrl+Alt+Space"));
        let _ = AppendMenuW(menu, MF_STRING, TRAY_THEME, w!("Theme style…"));
        let _ = AppendMenuW(menu, MF_STRING | checked, TRAY_STARTUP, w!("Start with Windows"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, TRAY_EXIT, w!("Exit MO Fence"));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, p.x, p.y, None, hwnd, None).0 as usize;
        let _ = DestroyMenu(menu);
        match command {
            TRAY_NEW => new_fence(POINT { x: 120, y: 120 }),
            TRAY_PEEK => set_peek(true),
            TRAY_STARTUP => toggle_startup(),
            TRAY_THEME => themes::open_picker(),
            TRAY_EXIT => PostQuitMessage(0),
            _ => {}
        }
    }
}

unsafe extern "system" fn controller_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_HOTKEY if wparam.0 == HOTKEY_PEEK as usize => { set_peek(!with(|s| s.peek)); LRESULT(0) }
            WM_TRAY => {
                match lparam.0 as u32 {
                    WM_RBUTTONUP => tray_menu(hwnd),
                    WM_LBUTTONUP => set_peek(!with(|s| s.peek)),
                    _ => {}
                }
                LRESULT(0)
            }
            _ => {
                // Explorer restarted: the notification area is empty again.
                if msg == RegisterWindowMessageW(w!("TaskbarCreated")) { add_tray_icon(hwnd); }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
        }
    }
}

/// A hidden window that owns the global shortcut and the tray icon.
pub unsafe fn start_controller() -> windows::core::Result<HWND> {
    unsafe {
        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW { hInstance: instance.into(), lpszClassName: CONTROLLER,
            lpfnWndProc: Some(controller_proc), ..Default::default() };
        RegisterClassW(&class);
        let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW, CONTROLLER, w!("MO Fence"), WS_POPUP,
            0, 0, 0, 0, None, None, Some(instance.into()), None)?;
        if let Err(error) = RegisterHotKey(Some(hwnd), HOTKEY_PEEK, MOD_CONTROL | MOD_ALT | MOD_NOREPEAT, VK_SPACE.0 as u32) {
            tracing::warn!(%error, "Ctrl+Alt+Space is taken by another program");
        }
        add_tray_icon(hwnd);
        Ok(hwnd)
    }
}

pub unsafe fn stop_controller(hwnd: HWND) {
    unsafe {
        let data = NOTIFYICONDATAW { cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
            hWnd: hwnd, uID: 1, ..Default::default() };
        let _ = Shell_NotifyIconW(NIM_DELETE, &data);
        let _ = UnregisterHotKey(Some(hwnd), HOTKEY_PEEK);
    }
}

/// A small dialog with one text box. Enter saves, Esc cancels.
pub unsafe fn open_rename(target: HWND) {
    unsafe {
        if let Ok(existing) = FindWindowW(RENAME, None) { let _ = DestroyWindow(existing); }
        let Some(fence) = fence_of(target) else { return };
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW { hInstance: instance.into(), lpszClassName: RENAME, lpfnWndProc: Some(rename_proc),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            hbrBackground: HBRUSH(GetStockObject(WHITE_BRUSH).0), ..Default::default() };
        RegisterClassW(&class);
        let s = |v| scale(target, v);
        let mut at = RECT::default();
        let _ = GetWindowRect(target, &mut at);
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE;
        let mut r = RECT { left: 0, top: 0, right: s(300), bottom: s(92) };
        let _ = AdjustWindowRectEx(&mut r, style, false, WS_EX_TOPMOST);
        let Ok(dialog) = CreateWindowExW(WS_EX_TOPMOST, RENAME, w!("Rename fence"), style, at.left, at.top,
            r.right - r.left, r.bottom - r.top, None, None, Some(instance.into()), None) else { return };
        SetWindowLongPtrW(dialog, GWLP_USERDATA, target.0 as isize);
        let child = |class: PCWSTR, text: PCWSTR, extra: u32, x: i32, y: i32, w: i32, id: usize| {
            CreateWindowExW(WINDOW_EX_STYLE(0), class, text, WS_CHILD | WS_VISIBLE | WS_TABSTOP | WINDOW_STYLE(extra),
                s(x), s(y), s(w), s(28), Some(dialog), Some(HMENU(id as *mut _)), Some(instance.into()), None)
        };
        let title = wide(&fence.title);
        // ES_AUTOHSCROLL | WS_BORDER
        let edit = child(w!("EDIT"), PCWSTR(title.as_ptr()), 0x0080 | WS_BORDER.0, 12, 14, 276, 100);
        let _ = child(w!("BUTTON"), w!("Save"), BS_DEFPUSHBUTTON as u32, 12, 54, 90, IDOK.0 as usize);
        let _ = child(w!("BUTTON"), w!("Cancel"), 0, 110, 54, 90, IDCANCEL.0 as usize);
        let _ = SetForegroundWindow(dialog);
        if let Ok(edit) = edit {
            let font = GetStockObject(DEFAULT_GUI_FONT);
            SendMessageW(edit, WM_SETFONT, Some(WPARAM(font.0 as usize)), Some(LPARAM(1)));
            SendMessageW(edit, 0x00B1 /* EM_SETSEL */, Some(WPARAM(0)), Some(LPARAM(-1)));
            let _ = SetFocus(Some(edit));
        }
    }
}

/// Lets the message loop give Tab, Enter and Esc their dialog meaning.
pub unsafe fn dialog_message(message: &MSG) -> bool {
    unsafe { FindWindowW(RENAME, None).is_ok_and(|d| IsDialogMessageW(d, message).as_bool()) }
}

unsafe extern "system" fn rename_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if msg != WM_COMMAND { return DefWindowProcW(hwnd, msg, wparam, lparam); }
        let id = (wparam.0 & 0xFFFF) as i32;
        if id == IDOK.0 {
            let target = HWND(GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut _);
            let mut buffer = [0u16; 256];
            let length = GetDlgItemTextW(hwnd, 100, &mut buffer) as usize;
            let title = String::from_utf16_lossy(&buffer[..length]).trim().to_owned();
            if !title.is_empty() {
                edit_fence(target, |f| f.title = title);
                let _ = InvalidateRect(Some(target), None, false);
            }
        }
        if id == IDOK.0 || id == IDCANCEL.0 { let _ = DestroyWindow(hwnd); }
        LRESULT(0)
    }
}
