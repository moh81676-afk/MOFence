//! Desktop fences: one borderless window per fence, pinned behind normal windows.
use crate::{load_config, save_config};
use mo_fence_core::{AppConfig, Fence, Point, Workspace};
use std::{cell::RefCell, collections::HashMap, time::Instant};
use uuid::Uuid;
use windows::{
    core::{w, BOOL, PCWSTR},
    Win32::{
        Foundation::*, Graphics::Gdi::*, System::Registry::*, Storage::FileSystem::FILE_FLAGS_AND_ATTRIBUTES,
        System::{Com::*, LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{HiDpi::*, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
    },
};

const CLASS: PCWSTR = w!("MOFenceWindow");
const TITLE_H: i32 = 36;
const CELL_W: i32 = 92;
const CELL_H: i32 = 86;
const EDGE: i32 = 8;
const CMD_NEW: usize = 1;
const CMD_DELETE: usize = 2;
const CMD_REMOVE_ITEM: usize = 3;
const CMD_EXIT: usize = 4;
const CMD_THEME: usize = 5;
const CMD_RENAME: usize = 6;
const CMD_LOCK: usize = 7;
const CMD_SORT_NAME: usize = 8;
const CMD_SORT_TYPE: usize = 9;
const CMD_OPEN: usize = 10;
const CMD_SHOW: usize = 11;

#[path = "features.rs"]
mod features;

#[path = "themes.rs"]
mod themes;
const MOUSE_LEFT: u32 = 0x02A3; // WM_MOUSELEAVE

// Motion tokens (milliseconds). Timers run only while something is changing.
const ENTRANCE_MS: f32 = 260.0;
const COLLAPSE_MS: f32 = 240.0;
const HOVER_MS: f32 = 140.0;
const FRAME_MS: u32 = 15;
const TIMER_FADE: usize = 1;
const TIMER_HEIGHT: usize = 2;
const TIMER_GLOW: usize = 3;

#[derive(Clone, Copy)]
struct Tween { start: Instant, from: f32, to: f32, ms: f32 }

impl Tween {
    fn new(from: f32, to: f32, ms: f32) -> Self { Self { start: Instant::now(), from, to, ms } }
    /// Current value with cubic ease-out, and whether the tween has finished.
    fn value(&self) -> (f32, bool) {
        let t = (self.start.elapsed().as_secs_f32() * 1000.0 / self.ms).min(1.0);
        (self.from + (self.to - self.from) * (1.0 - (1.0 - t).powi(3)), t >= 1.0)
    }
}

/// Follows the Windows "show animations" accessibility setting.
fn animations_enabled() -> bool {
    let mut enabled = BOOL(1);
    let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0,
        Some(&mut enabled as *mut BOOL as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) };
    ok.is_err() || enabled.as_bool()
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let channel = |shift: u32| {
        let (x, y) = (((a >> shift) & 0xFF) as f32, ((b >> shift) & 0xFF) as f32);
        ((x + (y - x) * t) as u32) << shift
    };
    channel(0) | channel(8) | channel(16)
}

fn start_tween(hwnd: HWND, timer: usize, tween: Tween) {
    with(|s| s.tweens.insert((hwnd.0 as isize, timer), tween));
    unsafe { SetTimer(Some(hwnd), timer, FRAME_MS, None) };
}

unsafe fn set_height(hwnd: HWND, height: i32) {
    unsafe {
        let mut r = RECT::default();
        if GetWindowRect(hwnd, &mut r).is_ok() {
            let _ = SetWindowPos(hwnd, None, 0, 0, r.right - r.left, height,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

unsafe fn toggle_collapsed(hwnd: HWND) {
    let Some(fence) = fence_of(hwnd) else { return };
    let collapsed = !fence.collapsed;
    edit_fence(hwnd, |f| f.collapsed = collapsed);
    let target = if collapsed { scale(hwnd, TITLE_H) } else { fence.size.height as i32 };
    unsafe {
        let mut r = RECT::default();
        if animations_enabled() && GetWindowRect(hwnd, &mut r).is_ok() {
            start_tween(hwnd, TIMER_HEIGHT, Tween::new((r.bottom - r.top) as f32, target as f32, COLLAPSE_MS));
        } else {
            set_height(hwnd, target);
        }
    }
}

unsafe fn step(hwnd: HWND, timer: usize) {
    let key = (hwnd.0 as isize, timer);
    let Some(tween) = with(|s| s.tweens.get(&key).copied()) else { return };
    let (value, done) = tween.value();
    unsafe {
        match timer {
            TIMER_FADE => { let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), value as u8, LWA_ALPHA); }
            TIMER_HEIGHT => set_height(hwnd, value.round() as i32),
            _ => { let _ = InvalidateRect(Some(hwnd), None, false); }
        }
        if done {
            let _ = KillTimer(Some(hwnd), timer);
            // The glow keeps its final value; the others are finished.
            if timer != TIMER_GLOW { with(|s| s.tweens.remove(&key)); }
        }
    }
}

fn glow_to(hwnd: HWND, to: f32) {
    let from = with(|s| s.tweens.get(&(hwnd.0 as isize, TIMER_GLOW)).map_or(0.0, |t| t.value().0));
    let ms = if animations_enabled() { HOVER_MS } else { 1.0 };
    start_tween(hwnd, TIMER_GLOW, Tween::new(from, to, ms));
}

/// 0xRRGGBB to COLORREF (0x00BBGGRR).
const fn rgb(c: u32) -> u32 { (c >> 16) | (c & 0xFF00) | ((c & 0xFF) << 16) }
const COSMIC_BLACK: u32 = rgb(0x020B20);

#[derive(Default)]
struct State {
    config: AppConfig,
    windows: HashMap<isize, Uuid>,
    hover: Option<(isize, Option<usize>)>,
    selected: Option<(isize, usize)>,
    scroll: HashMap<isize, i32>,
    filter: HashMap<isize, String>,
    peek: bool,
    tweens: HashMap<(isize, usize), Tween>,
}

thread_local! { static STATE: RefCell<State> = RefCell::new(State::default()); }

// Never call a window-creating or message-pumping API inside these closures:
// Windows would re-enter wnd_proc while STATE is still borrowed.
fn with<R>(f: impl FnOnce(&mut State) -> R) -> R { STATE.with(|s| f(&mut s.borrow_mut())) }

fn workspace(config: &AppConfig) -> Option<&Workspace> { config.workspaces.get(config.active_workspace) }

fn fence_of(hwnd: HWND) -> Option<Fence> {
    with(|s| {
        let id = *s.windows.get(&(hwnd.0 as isize))?;
        workspace(&s.config)?.fences.iter().find(|f| f.id == id).cloned()
    })
}

fn edit_fence(hwnd: HWND, change: impl FnOnce(&mut Fence)) {
    with(|s| {
        let Some(id) = s.windows.get(&(hwnd.0 as isize)).copied() else { return };
        if let Some(ws) = s.config.active_workspace_mut() {
            if let Some(fence) = ws.fences.iter_mut().find(|f| f.id == id) { change(fence); }
        }
    });
    persist();
}

fn persist() {
    if let Err(error) = with(|s| save_config(&s.config)) { tracing::error!(%error, "save failed"); }
}

fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() }

fn scale(hwnd: HWND, v: i32) -> i32 { v * unsafe { GetDpiForWindow(hwnd) }.max(96) as i32 / 96 }

pub fn run() -> anyhow::Result<()> {
    unsafe {
        // Only one instance may own the configuration file.
        let _mutex = CreateMutexW(None, false, w!("Local\\MOFenceSingleInstance"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS { return Ok(()); }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;

        let mut config = load_config()?;
        if config.active_workspace >= config.workspaces.len() { config.active_workspace = 0; }
        if config.workspaces.is_empty() { config.add_workspace("Main workspace"); }
        if let Some(ws) = config.active_workspace_mut() {
            if ws.fences.is_empty() { ws.fences.push(Fence::new("My files", Point { x: 80.0, y: 100.0 })); }
        }
        let fences = workspace(&config).map(|w| w.fences.clone()).unwrap_or_default();
        with(|s| s.config = config);
        persist();

        let instance = GetModuleHandleW(None)?;
        let class = WNDCLASSW {
            style: CS_DBLCLKS | CS_HREDRAW | CS_VREDRAW,
            hInstance: instance.into(),
            lpszClassName: CLASS,
            lpfnWndProc: Some(wnd_proc),
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 { anyhow::bail!("could not register the window class"); }
        for fence in &fences { create_window(fence)?; }

        let controller = features::start_controller()?;
        let mut message = MSG::default();
        while GetMessageW(&mut message, None, 0, 0).0 > 0 {
            if features::dialog_message(&message) { continue; }
            let _ = TranslateMessage(&message);
            DispatchMessageW(&message);
        }
        features::stop_controller(controller);
        CoUninitialize();
    }
    Ok(())
}

unsafe fn apply_theme() {
    let windows: Vec<isize> = with(|s| s.windows.keys().copied().collect());
    for key in windows {
        let hwnd = HWND(key as *mut _);
        unsafe {
            let _ = KillTimer(Some(hwnd), TIMER_FADE);
            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), themes::current().alpha, LWA_ALPHA);
            round_corners(hwnd);
            let _ = InvalidateRect(Some(hwnd), None, false);
        }
    }
}

unsafe fn create_window(fence: &Fence) -> windows::core::Result<()> {
    unsafe {
        let (width, height) = (fence.size.width as i32, fence.size.height as i32);
        let (mut x, mut y) = (fence.position.x as i32, fence.position.y as i32);
        // Keep the whole fence inside the work area of the nearest monitor.
        let wanted = RECT { left: x, top: y, right: x + width, bottom: y + height };
        let mut monitor = MONITORINFO { cbSize: std::mem::size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetMonitorInfoW(MonitorFromRect(&wanted, MONITOR_DEFAULTTONEAREST), &mut monitor).as_bool() {
            let work = monitor.rcWork;
            x = x.min(work.right - width).max(work.left);
            y = y.min(work.bottom - height).max(work.top);
        }
        // Owning the window by the desktop (Progman) keeps it visible after Win+D.
        let desktop = FindWindowW(w!("Progman"), None).ok();
        let instance = GetModuleHandleW(None)?;
        let name = wide(&fence.title);
        let hwnd = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_ACCEPTFILES,
            CLASS, PCWSTR(name.as_ptr()), WS_POPUP | WS_THICKFRAME,
            x, y, width, if fence.collapsed { TITLE_H } else { height }, desktop, None, Some(instance.into()), None,
        )?;
        with(|s| s.windows.insert(hwnd.0 as isize, fence.id));
        let alpha = themes::current().alpha;
        let animate = animations_enabled();
        SetLayeredWindowAttributes(hwnd, COLORREF(0), if animate { 0 } else { alpha }, LWA_ALPHA)?;
        if fence.collapsed { set_height(hwnd, scale(hwnd, TITLE_H)); }
        if animate { start_tween(hwnd, TIMER_FADE, Tween::new(0.0, alpha as f32, ENTRANCE_MS)); }
        round_corners(hwnd);
        let _ = SetWindowPos(hwnd, Some(HWND_BOTTOM), 0, 0, 0, 0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_SHOWWINDOW);
        Ok(())
    }
}

unsafe fn round_corners(hwnd: HWND) {
    unsafe {
        let mut r = RECT::default();
        if GetClientRect(hwnd, &mut r).is_ok() {
            let radius = scale(hwnd, themes::current().radius * 2);
            let region = CreateRoundRectRgn(0, 0, r.right + 1, r.bottom + 1, radius, radius);
            SetWindowRgn(hwnd, Some(region), true); // the system owns the region now
        }
    }
}

fn cell_rect(hwnd: HWND, index: usize, width: i32) -> RECT {
    let (w, h, pad) = (scale(hwnd, CELL_W), scale(hwnd, CELL_H), scale(hwnd, 8));
    let columns = ((width - pad * 2) / w).max(1) as usize;
    let left = pad + (index % columns) as i32 * w;
    let scroll = with(|s| s.scroll.get(&(hwnd.0 as isize)).copied().unwrap_or(0));
    let top = scale(hwnd, TITLE_H) + pad + (index / columns) as i32 * h - scroll;
    RECT { left, top, right: left + w, bottom: top + h }
}

/// Indexes of the items that match what was typed in this fence.
fn visible_items(hwnd: HWND, fence: &Fence) -> Vec<usize> {
    let needle = with(|s| s.filter.get(&(hwnd.0 as isize)).map(|f| f.to_lowercase())).unwrap_or_default();
    (0..fence.items.len()).filter(|&i| fence.items[i].display_name.to_lowercase().contains(&needle)).collect()
}

fn item_at(hwnd: HWND, point: POINT) -> Option<usize> {
    let fence = fence_of(hwnd)?;
    let mut client = RECT::default();
    unsafe { GetClientRect(hwnd, &mut client).ok()? };
    if point.y < scale(hwnd, TITLE_H) { return None; }
    visible_items(hwnd, &fence).into_iter().enumerate().find(|&(slot, _)| {
        let r = cell_rect(hwnd, slot, client.right);
        unsafe { PtInRect(&r, point).as_bool() }
    }).map(|(_, i)| i)
}

unsafe fn scroll_by(hwnd: HWND, amount: i32) {
    let Some(fence) = fence_of(hwnd) else { return };
    let mut client = RECT::default();
    if unsafe { GetClientRect(hwnd, &mut client) }.is_err() { return; }
    let count = visible_items(hwnd, &fence).len();
    let columns = ((client.right - scale(hwnd, 16)) / scale(hwnd, CELL_W)).max(1) as usize;
    let content = count.div_ceil(columns) as i32 * scale(hwnd, CELL_H) + scale(hwnd, 16);
    let max = (content - (client.bottom - scale(hwnd, TITLE_H))).max(0);
    let key = hwnd.0 as isize;
    with(|s| {
        let value = s.scroll.entry(key).or_insert(0);
        *value = (*value + amount).clamp(0, max);
    });
    unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
}

fn open_item(hwnd: HWND, path: &str) {
    let path = wide(path);
    unsafe {
        let result = ShellExecuteW(Some(hwnd), w!("open"), PCWSTR(path.as_ptr()), None, None, SW_SHOWNORMAL);
        if result.0 as usize <= 32 {
            MessageBoxW(Some(hwnd), w!("Could not open this item. It may have been moved or deleted."), w!("MO Fence"), MB_ICONWARNING);
        } else {
            features::set_peek(false);
        }
    }
}

fn remove_item(hwnd: HWND, index: usize) {
    with(|s| s.selected = None);
    edit_fence(hwnd, |f| if index < f.items.len() { f.items.remove(index); });
    unsafe {
        scroll_by(hwnd, 0);
    }
}

unsafe fn text(dc: HDC, value: &str, mut r: RECT, format: DRAW_TEXT_FORMAT) {
    let mut buffer: Vec<u16> = value.encode_utf16().collect();
    if !buffer.is_empty() { unsafe { DrawTextW(dc, &mut buffer, &mut r, format) }; }
}

unsafe fn fill(dc: HDC, r: &RECT, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(COLORREF(color));
        FillRect(dc, r, brush);
        let _ = DeleteObject(brush.into());
    }
}

unsafe fn paint(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let screen = BeginPaint(hwnd, &mut ps);
        let mut r = RECT::default();
        let _ = GetClientRect(hwnd, &mut r);
        // Draw off screen to avoid flicker.
        let dc = CreateCompatibleDC(Some(screen));
        let bitmap = CreateCompatibleBitmap(screen, r.right, r.bottom);
        let old_bitmap = SelectObject(dc, bitmap.into());
        let font = CreateFontW(-scale(hwnd, 13), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let old_font = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        let theme = themes::current();
        SetTextColor(dc, COLORREF(theme.text));
        let key = hwnd.0 as isize;
        let (hover, selected) = with(|s| (s.hover, s.selected));
        let glow = with(|s| s.tweens.get(&(key, TIMER_GLOW)).map_or(0.0, |t| t.value().0));
        fill(dc, &r, theme.bg);
        let title_h = scale(hwnd, TITLE_H);
        fill(dc, &RECT { bottom: title_h, ..r }, theme.header);
        fill(dc, &RECT { top: title_h - 1, bottom: title_h, ..r }, mix(COSMIC_BLACK, theme.accent, glow));
        let logo = include_bytes!("../../../assets/logo48.png");
        let size = scale(hwnd, 20);
        if let Ok(icon) = CreateIconFromResourceEx(logo, true, 0x0003_0000, size, size, LR_DEFAULTCOLOR) {
            let _ = DrawIconEx(dc, scale(hwnd, 10), (title_h - size) / 2, icon, size, size, 0, None, DI_NORMAL);
            let _ = DestroyIcon(icon);
        }

        if let Some(fence) = fence_of(hwnd) {
            let typed = with(|s| s.filter.get(&key).cloned()).unwrap_or_default();
            let lock = if fence.locked { "🔒 " } else { "" };
            let title = if typed.is_empty() { format!("{lock}{}", fence.title) } else { format!("🔍 {typed}") };
            text(dc, &title, RECT { left: title_h, right: r.right - title_h, top: 0, bottom: title_h },
                DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS);
            let shown = visible_items(hwnd, &fence);
            // Scrolled items must not paint over the title.
            IntersectClipRect(dc, 0, title_h, r.right, r.bottom);
            if fence.items.is_empty() {
                SetTextColor(dc, COLORREF(theme.rim));
                text(dc, "Drop files and folders here", RECT { top: title_h, ..r },
                    DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            }
            for (slot, &i) in shown.iter().enumerate() {
                let item = &fence.items[i];
                let cell = cell_rect(hwnd, slot, r.right);
                if cell.bottom < title_h || cell.top > r.bottom { continue; }
                let chosen = selected == Some((key, i));
                if chosen || hover == Some((key, Some(i))) {
                    let brush = CreateSolidBrush(COLORREF(if chosen { theme.accent } else { theme.header }));
                    let pen = CreatePen(PS_SOLID, 1, COLORREF(if chosen { theme.rim } else { theme.accent }));
                    let (old_b, old_p) = (SelectObject(dc, brush.into()), SelectObject(dc, pen.into()));
                    let round = scale(hwnd, 12);
                    let _ = RoundRect(dc, cell.left + 2, cell.top, cell.right - 2, cell.bottom - 2, round, round);
                    SelectObject(dc, old_b);
                    SelectObject(dc, old_p);
                    let _ = DeleteObject(brush.into());
                    let _ = DeleteObject(pen.into());
                }
                let path = wide(&item.path);
                let mut info = SHFILEINFOW::default();
                let found = SHGetFileInfoW(PCWSTR(path.as_ptr()), FILE_FLAGS_AND_ATTRIBUTES(0), Some(&mut info),
                    std::mem::size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
                let size = scale(hwnd, 36);
                if found != 0 && !info.hIcon.is_invalid() {
                    let _ = DrawIconEx(dc, cell.left + (cell.right - cell.left - size) / 2, cell.top + scale(hwnd, 6),
                        info.hIcon, size, size, 0, None, DI_NORMAL);
                    let _ = DestroyIcon(info.hIcon);
                }
                let label = RECT { left: cell.left + 3, right: cell.right - 3, top: cell.top + scale(hwnd, 48), ..cell };
                text(dc, &item.display_name, label, DT_CENTER | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX);
            }
        }
        SelectClipRgn(dc, None);
        // Soft rounded border; brighter while the pointer is over the fence.
        let radius = scale(hwnd, theme.radius * 2);
        let region = CreateRoundRectRgn(0, 0, r.right + 1, r.bottom + 1, radius, radius);
        let brush = CreateSolidBrush(COLORREF(mix(theme.border, theme.rim, glow)));
        let _ = FrameRgn(dc, region, brush, 1, 1);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(region.into());
        let _ = BitBlt(screen, 0, 0, r.right, r.bottom, Some(dc), 0, 0, SRCCOPY);
        SelectObject(dc, old_font);
        SelectObject(dc, old_bitmap);
        let _ = DeleteObject(font.into());
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe fn drop_files(hwnd: HWND, drop: HDROP) {
    let mut paths = Vec::new();
    unsafe {
        let count = DragQueryFileW(drop, u32::MAX, None);
        for i in 0..count {
            let length = DragQueryFileW(drop, i, None) as usize;
            let mut buffer = vec![0u16; length + 1];
            DragQueryFileW(drop, i, Some(&mut buffer));
            paths.push(String::from_utf16_lossy(&buffer[..length]));
        }
        DragFinish(drop);
    }
    edit_fence(hwnd, |fence| for path in paths { fence.add_path(path); });
    unsafe { let _ = InvalidateRect(Some(hwnd), None, false); }
}

unsafe fn context_menu(hwnd: HWND, client: POINT) {
    unsafe {
        let item = item_at(hwnd, client);
        let Ok(menu) = CreatePopupMenu() else { return };
        if item.is_some() {
            let _ = AppendMenuW(menu, MF_STRING, CMD_OPEN, w!("Open"));
            let _ = AppendMenuW(menu, MF_STRING, CMD_SHOW, w!("Show in File Explorer"));
            let _ = AppendMenuW(menu, MF_STRING, CMD_REMOVE_ITEM, w!("Remove from fence (file is not deleted)"));
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        }
        let locked = fence_of(hwnd).is_some_and(|f| f.locked);
        let _ = AppendMenuW(menu, MF_STRING, CMD_RENAME, w!("Rename\tF2"));
        let _ = AppendMenuW(menu, MF_STRING | if locked { MF_CHECKED } else { MF_UNCHECKED }, CMD_LOCK, w!("Lock position and size"));
        let _ = AppendMenuW(menu, MF_STRING, CMD_SORT_NAME, w!("Sort by name"));
        let _ = AppendMenuW(menu, MF_STRING, CMD_SORT_TYPE, w!("Sort by type"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, CMD_NEW, w!("New fence"));
        let _ = AppendMenuW(menu, MF_STRING, CMD_DELETE, w!("Delete this fence"));
        let _ = AppendMenuW(menu, MF_STRING, CMD_THEME, w!("Theme style…"));
        let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
        let _ = AppendMenuW(menu, MF_STRING, CMD_EXIT, w!("Exit MO Fence"));
        let mut screen = client;
        let _ = ClientToScreen(hwnd, &mut screen);
        let _ = SetForegroundWindow(hwnd);
        let command = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, screen.x, screen.y, None, hwnd, None).0 as usize;
        let _ = DestroyMenu(menu);
        match command {
            CMD_REMOVE_ITEM => if let Some(i) = item { remove_item(hwnd, i) },
            CMD_OPEN | CMD_SHOW => {
                if let Some(found) = item.and_then(|i| fence_of(hwnd)?.items.get(i).cloned()) {
                    if command == CMD_OPEN { open_item(hwnd, &found.path) } else { features::show_in_explorer(&found.path) }
                }
            }
            CMD_RENAME => features::open_rename(hwnd),
            CMD_LOCK => {
                edit_fence(hwnd, |f| f.locked = !f.locked);
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            CMD_SORT_NAME | CMD_SORT_TYPE => {
                with(|s| s.selected = None);
                edit_fence(hwnd, |f| features::sort_items(f, command == CMD_SORT_TYPE));
                let _ = InvalidateRect(Some(hwnd), None, false);
            }
            CMD_NEW => features::new_fence(POINT { x: screen.x + 30, y: screen.y + 30 }),
            CMD_DELETE => {
                let answer = MessageBoxW(Some(hwnd), w!("Delete this fence? The files themselves will not be deleted."), w!("MO Fence"),
                    MB_YESNO | MB_ICONQUESTION | MB_DEFBUTTON2);
                if answer == IDYES {
                    with(|s| {
                        let id = s.windows.get(&(hwnd.0 as isize)).copied();
                        if let Some(ws) = s.config.active_workspace_mut() { ws.fences.retain(|f| Some(f.id) != id); }
                    });
                    persist();
                    let _ = DestroyWindow(hwnd);
                }
            }
            CMD_THEME => themes::open_picker(),
            CMD_EXIT => PostQuitMessage(0),
            _ => {}
        }
    }
}

fn point_of(lparam: LPARAM) -> POINT {
    POINT { x: (lparam.0 & 0xFFFF) as u16 as i16 as i32, y: ((lparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32 }
}

unsafe fn hit_test(hwnd: HWND, lparam: LPARAM) -> u32 {
    unsafe {
        let mut p = point_of(lparam);
        let _ = ScreenToClient(hwnd, &mut p);
        let mut r = RECT::default();
        let _ = GetClientRect(hwnd, &mut r);
        if fence_of(hwnd).is_some_and(|f| f.locked) { return HTCLIENT; }
        let edge = scale(hwnd, EDGE);
        let (left, right) = (p.x < edge, p.x >= r.right - edge);
        let collapsed = fence_of(hwnd).is_some_and(|f| f.collapsed);
        let (top, bottom) = (!collapsed && p.y < edge, !collapsed && p.y >= r.bottom - edge);
        match (left, right, top, bottom) {
            (true, _, true, _) => HTTOPLEFT,
            (_, true, true, _) => HTTOPRIGHT,
            (true, _, _, true) => HTBOTTOMLEFT,
            (_, true, _, true) => HTBOTTOMRIGHT,
            (true, ..) => HTLEFT,
            (_, true, ..) => HTRIGHT,
            (_, _, true, _) => HTTOP,
            (_, _, _, true) => HTBOTTOM,
            _ if p.y < scale(hwnd, TITLE_H) => HTCAPTION,
            _ => HTCLIENT,
        }
    }
}

const WM_NCMOUSELEAVE_ID: u32 = 0x02A2;

/// Moving between the title and the body also reports "leave", so check the pointer.
unsafe fn fade_out_if_outside(hwnd: HWND) {
    unsafe {
        let (mut p, mut r) = (POINT::default(), RECT::default());
        if GetCursorPos(&mut p).is_ok() && GetWindowRect(hwnd, &mut r).is_ok() && !PtInRect(&r, p).as_bool() {
            glow_to(hwnd, 0.0);
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_NCCALCSIZE if wparam.0 != 0 => LRESULT(0), // no system frame
            WM_NCHITTEST => LRESULT(hit_test(hwnd, lparam) as isize),
            WM_WINDOWPOSCHANGING => {
                // Stay behind normal application windows.
                let position = &mut *(lparam.0 as *mut WINDOWPOS);
                if !position.flags.contains(SWP_NOZORDER) && !with(|s| s.peek) { position.hwndInsertAfter = HWND_BOTTOM; }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_GETMINMAXINFO => {
                let info = &mut *(lparam.0 as *mut MINMAXINFO);
                info.ptMinTrackSize = POINT { x: scale(hwnd, 180), y: scale(hwnd, 120) };
                let moving = with(|s| s.tweens.contains_key(&(hwnd.0 as isize, TIMER_HEIGHT)));
                if moving || fence_of(hwnd).is_some_and(|f| f.collapsed) { info.ptMinTrackSize.y = scale(hwnd, TITLE_H); }
                LRESULT(0)
            }
            WM_SIZE => { round_corners(hwnd); LRESULT(0) }
            WM_EXITSIZEMOVE => {
                let mut r = RECT::default();
                if GetWindowRect(hwnd, &mut r).is_ok() {
                    edit_fence(hwnd, |f| {
                        f.position = Point { x: r.left as f32, y: r.top as f32 };
                        f.size.width = (r.right - r.left) as f32;
                        if !f.collapsed { f.size.height = (r.bottom - r.top) as f32; }
                    });
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                let now = Some((hwnd.0 as isize, item_at(hwnd, point_of(lparam))));
                if with(|s| s.tweens.get(&(hwnd.0 as isize, TIMER_GLOW)).is_none_or(|t| t.to < 0.5)) { glow_to(hwnd, 1.0); }
                if with(|s| std::mem::replace(&mut s.hover, now)) != now {
                    let mut track = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut track);
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            MOUSE_LEFT => {
                with(|s| if s.hover.is_some_and(|(w, _)| w == hwnd.0 as isize) { s.hover = None; });
                fade_out_if_outside(hwnd);
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            WM_LBUTTONDOWN => {
                let _ = SetFocus(Some(hwnd));
                let now = item_at(hwnd, point_of(lparam)).map(|i| (hwnd.0 as isize, i));
                let before = with(|s| std::mem::replace(&mut s.selected, now));
                let _ = InvalidateRect(Some(hwnd), None, false);
                if let Some((other, _)) = before {
                    let _ = InvalidateRect(Some(HWND(other as *mut _)), None, false);
                }
                LRESULT(0)
            }
            WM_TIMER => { step(hwnd, wparam.0); LRESULT(0) }
            WM_NCLBUTTONDBLCLK if wparam.0 == HTCAPTION as usize => { toggle_collapsed(hwnd); LRESULT(0) }
            WM_NCMOUSEMOVE => {
                let lit = with(|s| s.tweens.get(&(hwnd.0 as isize, TIMER_GLOW)).is_some_and(|t| t.to > 0.5));
                if !lit {
                    glow_to(hwnd, 1.0);
                    let mut track = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                        dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: hwnd, dwHoverTime: 0 };
                    let _ = TrackMouseEvent(&mut track);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_NCMOUSELEAVE_ID => { fade_out_if_outside(hwnd); LRESULT(0) }
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => { paint(hwnd); LRESULT(0) }
            WM_DROPFILES => { drop_files(hwnd, HDROP(wparam.0 as *mut _)); LRESULT(0) }
            WM_LBUTTONDBLCLK => {
                let p = point_of(lparam);
                if p.y < scale(hwnd, TITLE_H) {
                    toggle_collapsed(hwnd); // locked fences report the title as client area
                } else if let Some(found) = item_at(hwnd, p).and_then(|i| fence_of(hwnd)?.items.get(i).cloned()) {
                    open_item(hwnd, &found.path);
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                let notches = ((wparam.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                scroll_by(hwnd, -notches * scale(hwnd, CELL_H) / 2 / 120);
                LRESULT(0)
            }
            WM_KEYDOWN => {
                let key = hwnd.0 as isize;
                let selected = with(|s| s.selected).filter(|s| s.0 == key).map(|s| s.1);
                match VIRTUAL_KEY(wparam.0 as u16) {
                    VK_F2 => features::open_rename(hwnd),
                    VK_DELETE => if let Some(i) = selected { remove_item(hwnd, i) },
                    VK_RETURN => if let Some(found) = selected.and_then(|i| fence_of(hwnd)?.items.get(i).cloned()) {
                        open_item(hwnd, &found.path);
                    },
                    VK_ESCAPE => {
                        if with(|s| s.filter.remove(&key)).is_some() { scroll_by(hwnd, 0); } else { features::set_peek(false); }
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_CHAR => {
                let key = hwnd.0 as isize;
                let Some(c) = char::from_u32(wparam.0 as u32) else { return LRESULT(0) };
                if c.is_control() && c != '\u{8}' { return LRESULT(0); }
                with(|s| {
                    let typed = s.filter.entry(key).or_default();
                    if c == '\u{8}' { typed.pop(); } else { typed.push(c); }
                    if typed.is_empty() { s.filter.remove(&key); }
                    s.scroll.remove(&key);
                    s.selected = None;
                });
                let _ = InvalidateRect(Some(hwnd), None, false);
                LRESULT(0)
            }
            WM_KILLFOCUS => {
                if with(|s| s.filter.remove(&(hwnd.0 as isize))).is_some() { let _ = InvalidateRect(Some(hwnd), None, false); }
                LRESULT(0)
            }
            // Clicking another program ends Peek.
            WM_ACTIVATEAPP if wparam.0 == 0 => { features::set_peek(false); LRESULT(0) }
            WM_MOVING => { features::snap(hwnd, &mut *(lparam.0 as *mut RECT)); LRESULT(1) }
            WM_RBUTTONUP => { context_menu(hwnd, point_of(lparam)); LRESULT(0) }
            WM_NCRBUTTONUP => {
                let mut p = point_of(lparam);
                let _ = ScreenToClient(hwnd, &mut p);
                context_menu(hwnd, p);
                LRESULT(0)
            }
            WM_CLOSE => LRESULT(0), // Alt+F4 must not silently remove a fence
            WM_DESTROY => {
                let key = hwnd.0 as isize;
                with(|s| {
                    s.tweens.retain(|k, _| k.0 != key);
                    s.windows.remove(&key);
                    s.scroll.remove(&key);
                    s.filter.remove(&key);
                });
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
