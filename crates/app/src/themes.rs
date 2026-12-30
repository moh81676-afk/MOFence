//! Theme styles and the picker window. Some colour values and radii are adapted from
//! PecoFence's theme files (Apache-2.0); see THIRD_PARTY.md.
use super::*;

pub struct Theme {
    pub key: &'static str,
    pub name: &'static str,
    pub bg: u32,
    pub header: u32,
    pub border: u32,
    pub rim: u32,
    pub accent: u32,
    pub text: u32,
    pub radius: i32,
    /// Window alpha, 0..=255.
    pub alpha: u8,
}

macro_rules! theme {
    ($k:literal, $n:literal, $bg:literal, $h:literal, $b:literal, $r:literal, $a:literal, $rad:literal, $al:literal) => {
        Theme { key: $k, name: $n, bg: rgb($bg), header: rgb($h), border: rgb($b), rim: rgb($r), accent: rgb($a),
            text: rgb(0xF0F6FF), radius: $rad, alpha: $al }
    };
}

pub const THEMES: [Theme; 6] = [
    theme!("fluent", "Fluent · Classic", 0x262B3A, 0x2E3446, 0x444C62, 0x8A93AA, 0x3976B9, 12, 235),
    theme!("liquid", "Liquid Glass", 0x1C2740, 0x2A3A5C, 0x8FA6CC, 0xFFFFFF, 0x5AA2FF, 22, 190),
    theme!("solid", "Solid", 0x202020, 0x202020, 0x3A3A3A, 0x555555, 0x4A6FA5, 6, 255),
    theme!("frosted", "Frosted Glass", 0x1A1D24, 0x252A35, 0x6C7484, 0xD8DEEA, 0x3976B9, 22, 210),
    theme!("warm", "Warm", 0x33200F, 0x3F2814, 0x6B4A2E, 0xA07850, 0xB85C0C, 12, 235),
    // The official MO Fence palette is the default.
    theme!("midnight", "Midnight", 0x071B3B, 0x123766, 0x123766, 0xA8CBEF, 0x3976B9, 16, 232),
];

pub fn current() -> &'static Theme {
    with(|s| THEMES.iter().find(|t| t.key == s.config.theme).unwrap_or(&THEMES[5]))
}

const PICKER: PCWSTR = w!("MOFenceThemes");
const CARD_W: i32 = 190;
const CARD_H: i32 = 160;
const GAP: i32 = 12;

fn card(hwnd: HWND, i: usize) -> RECT {
    let (w, h, g) = (scale(hwnd, CARD_W), scale(hwnd, CARD_H), scale(hwnd, GAP));
    let (left, top) = (g + (i as i32 % 3) * (w + g), g + (i as i32 / 3) * (h + g));
    RECT { left, top, right: left + w, bottom: top + h }
}

pub unsafe fn open_picker() {
    unsafe {
        if let Ok(existing) = FindWindowW(PICKER, None) { let _ = SetForegroundWindow(existing); return; }
        let Ok(instance) = GetModuleHandleW(None) else { return };
        let class = WNDCLASSW { hInstance: instance.into(), lpszClassName: PICKER, lpfnWndProc: Some(picker_proc),
            hCursor: LoadCursorW(None, IDC_HAND).unwrap_or_default(), ..Default::default() };
        RegisterClassW(&class); // fails harmlessly after the first time
        let dpi = GetDpiForSystem().max(96) as i32;
        let mut r = RECT { left: 0, top: 0, right: (3 * CARD_W + 4 * GAP) * dpi / 96, bottom: (2 * CARD_H + 3 * GAP) * dpi / 96 };
        let style = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU | WS_VISIBLE;
        let _ = AdjustWindowRectEx(&mut r, style, false, WINDOW_EX_STYLE(0));
        if let Err(error) = CreateWindowExW(WINDOW_EX_STYLE(0), PICKER, w!("Theme style - MO Fence"), style,
            CW_USEDEFAULT, CW_USEDEFAULT, r.right - r.left, r.bottom - r.top, None, None, Some(instance.into()), None) {
            tracing::error!(%error, "could not open the theme picker");
        }
    }
}

unsafe fn round(dc: HDC, r: RECT, fill_color: u32, line: u32, width: i32, radius: i32) {
    unsafe {
        let brush = CreateSolidBrush(COLORREF(fill_color));
        let pen = CreatePen(PS_SOLID, width, COLORREF(line));
        let (old_b, old_p) = (SelectObject(dc, brush.into()), SelectObject(dc, pen.into()));
        let _ = RoundRect(dc, r.left, r.top, r.right, r.bottom, radius * 2, radius * 2);
        SelectObject(dc, old_b);
        SelectObject(dc, old_p);
        let _ = DeleteObject(brush.into());
        let _ = DeleteObject(pen.into());
    }
}

unsafe fn paint_picker(hwnd: HWND) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut ps);
        let mut all = RECT::default();
        let _ = GetClientRect(hwnd, &mut all);
        fill(dc, &all, rgb(0x020B20));
        SetBkMode(dc, TRANSPARENT);
        let font = CreateFontW(-scale(hwnd, 13), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET,
            OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let old = SelectObject(dc, font.into());
        let chosen = current().key;
        let s = |v| scale(hwnd, v);
        for (i, t) in THEMES.iter().enumerate() {
            let c = card(hwnd, i);
            let on = t.key == chosen;
            round(dc, c, rgb(0x071B3B), if on { rgb(0xA8CBEF) } else { rgb(0x123766) }, if on { 2 } else { 1 }, s(8));
            let preview = RECT { left: c.left + s(10), top: c.top + s(10), right: c.right - s(10), bottom: c.bottom - s(36) };
            fill(dc, &preview, rgb(0x3A5488));
            let plate = RECT { left: preview.left + s(14), top: preview.top + s(14), right: preview.right - s(14), bottom: preview.bottom - s(14) };
            round(dc, plate, t.bg, t.border, 1, s(t.radius));
            // A bright top edge stands in for the glass rim.
            fill(dc, &RECT { left: plate.left + s(t.radius), right: plate.right - s(t.radius), top: plate.top, bottom: plate.top + 1 }, t.rim);
            SetTextColor(dc, COLORREF(t.text));
            text(dc, "Workspace", RECT { left: plate.left + s(14), top: plate.top + s(10), ..plate }, DT_LEFT | DT_SINGLELINE);
            for (n, color) in [rgb(0xD4AE66), rgb(0x729BC9)].into_iter().enumerate() {
                let left = plate.left + s(14) + n as i32 * s(42);
                round(dc, RECT { left, top: plate.top + s(36), right: left + s(32), bottom: plate.top + s(68) }, color, color, 1, s(4));
            }
            SetTextColor(dc, COLORREF(rgb(0xF0F6FF)));
            let label = format!("{}  {}", if on { "●" } else { "○" }, t.name);
            text(dc, &label, RECT { left: c.left + s(10), top: c.bottom - s(28), ..c }, DT_LEFT | DT_SINGLELINE);
        }
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
        let _ = EndPaint(hwnd, &ps);
    }
}

unsafe extern "system" fn picker_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => { paint_picker(hwnd); LRESULT(0) }
            WM_LBUTTONUP => {
                let p = point_of(lparam);
                if let Some(i) = (0..THEMES.len()).find(|&i| PtInRect(&card(hwnd, i), p).as_bool()) {
                    with(|s| s.config.theme = THEMES[i].key.into());
                    persist();
                    apply_theme();
                    let _ = InvalidateRect(Some(hwnd), None, false);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
