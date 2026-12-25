#![windows_subsystem = "windows"]

use ddc_hi::{Ddc, Display};
use std::ffi::{c_void, OsStr};
use std::mem::{size_of, zeroed};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::process::CommandExt;
use std::ptr::null_mut;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex };
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{
    BOOL, COLORREF, HINSTANCE, HMODULE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM };
use windows::Win32::Graphics::Gdi::{
    BeginPaint, BitBlt, CreateBitmap, CreateCompatibleBitmap, CreateCompatibleDC, CreateFontW,
    CreatePen, CreateRoundRectRgn, CreateSolidBrush, DeleteObject, DrawTextW, Ellipse, EndPaint,
    FillRect, GetDC, GetMonitorInfoW, GetStockObject, InvalidateRect, LineTo, MonitorFromPoint,
    MoveToEx, ReleaseDC, RoundRect, SelectObject, SetBkMode, SetTextColor, SetWindowRgn,
    DT_CENTER, DT_LEFT, DT_NOPREFIX, DT_RIGHT, DT_SINGLELINE, DT_VCENTER, FW_BOLD, FW_SEMIBOLD,
    HBRUSH, HDC, HGDIOBJ, HPEN, MONITORINFO, MONITOR_DEFAULTTONEAREST, NULL_BRUSH, PAINTSTRUCT,
    PS_SOLID, SRCCOPY, TRANSPARENT };
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Registry::{
    RegCloseKey, RegCreateKeyExW, RegDeleteValueW, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW,
    HKEY, HKEY_CURRENT_USER, KEY_READ, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ };
use windows::Win32::UI::Controls::{DRAWITEMSTRUCT, ODS_SELECTED};
use windows::Win32::UI::HiDpi::{
    GetDpiForWindow, SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2 };
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_ICON, NIF_MESSAGE, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW };
use windows::Win32::UI::WindowsAndMessaging::{CreateIconIndirect,CreateWindowExW, DefWindowProcW,DestroyWindow, DispatchMessageW, GetClientRect, GetCursorPos, GetMessageW, GetWindowLongPtrW,
    GetWindowRect, GetWindowTextW, IDC_ARROW, IsWindowVisible, KillTimer, LoadCursorW,PostQuitMessage, RegisterClassW, SendMessageW, SetForegroundWindow,
    SetLayeredWindowAttributes, SetTimer, SetWindowLongPtrW, SetWindowPos, SetWindowTextW,
    ShowWindow,TranslateMessage, CREATESTRUCTW, CW_USEDEFAULT, GWLP_USERDATA,
    HCURSOR, HICON, HMENU, HWND_TOPMOST, ICONINFO, LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA,MSG, SWP_NOACTIVATE, SWP_NOZORDER, SW_HIDE, SW_SHOWNA,WINDOW_STYLE, WM_APP, WM_CLOSE, WM_COMMAND,
    WM_CREATE, WM_CTLCOLOREDIT, WM_DESTROY, WM_DRAWITEM, WM_ERASEBKGND, WM_LBUTTONDOWN,
    WM_LBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL,WM_PAINT, WM_RBUTTONUP, WM_SIZE, WM_TIMER,
    WNDCLASSW, WS_CHILD, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_VISIBLE };

const WM_TRAYICON: u32 = WM_APP + 1;
const TRAY_UID: u32 = 1;
const TIMER_DDC_DEBOUNCE: usize = 1;
const TIMER_HOVER_LEAVE: usize = 2;
const TIMER_FADE: usize = 3;
const POPUP_ALPHA_TARGET: u8 = 244;

const BS_OWNERDRAW_STYLE: u32 = 0x0000_000B;
const ES_AUTOHSCROLL_STYLE: u32 = 0x0080;

const ID_BTN_PIN: isize = 101;
const ID_BTN_AUTO: isize = 102;
const ID_BTN_EXIT: isize = 103;
const ID_BTN_NIGHT_TOGGLE: isize = 104;
const ID_BTN_PROFILE_ADD: isize = 105;
const ID_BTN_PROFILE_SAVE: isize = 106;
const ID_BTN_PROFILE_EDIT: isize = 107;
const ID_BTN_PROFILE_DEL: isize = 108;
const ID_EDIT_PROFILE_NAME: isize = 109;
#[allow(dead_code)]
const ID_BTN_MON_PREV: isize = 110;
#[allow(dead_code)]
const ID_BTN_MON_NEXT: isize = 111;
#[allow(dead_code)]
const ID_BTN_MON_MODE: isize = 112;
const ID_BTN_ACCENT: isize = 113;

const ID_BAR_BRIGHT: isize = 201;
const ID_BAR_CONTRAST: isize = 202;
const ID_BAR_NIGHT: isize = 203;

#[allow(dead_code)]

const ID_MENU_TOGGLE: usize = 301;
#[allow(dead_code)]
const ID_MENU_EXIT: usize = 302;
#[allow(dead_code)]
const ID_MENU_DEL_BASE: usize = 3000;

const ID_PROFILE_BASE: isize = 400;
const MAX_PROFILE_PILLS: usize = 4;

const POPUP_W: i32 = 432;
const POPUP_H: i32 = 286;
const CORNER_R: i32 = 18;

const COL_BG: u32 = 0x001D1816;
const COL_CARD: u32 = 0x00292320;
const COL_BORDER: u32 = 0x00443E3B;
const COL_TEXT: u32 = 0x00F6F7F8;
const COL_MUTED: u32 = 0x00B2B7BD;
const COL_ACCENT: u32 = 0x006CD278;
const COL_TRACK: u32 = 0x00423E3B;

const RUN_SUBKEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const APP_RUN_NAME: &str = "TrayDisplayControl";
const STATE_SUBKEY: &str = r"Software\TrayDisplayControl";

static DDC_WORKER_ACTIVE: AtomicBool = AtomicBool::new(false);
static DDC_QUEUE: Mutex<Option<(u8, u16)>> = Mutex::new(None);
static DDC_LAST_OK: AtomicBool = AtomicBool::new(true);

unsafe extern "system" {
    fn SetDeviceGammaRamp(hdc: HDC, lp_ramp: *const c_void) -> BOOL;
    fn ReleaseCapture() -> BOOL;
    fn SetCapture(hwnd: HWND) -> HWND;
    fn SetCursor(hcursor: HCURSOR) -> HCURSOR;
}

#[derive(Clone)]
struct DisplayProfile {
    name: String,
    brightness: i32,
    contrast: i32,
    night_on: bool,
    night_strength: i32 }

#[derive(Clone, Copy)]
struct PopupLayout {
    content_left: i32,
    content_right: i32,
    divider_y: i32,
    title_rect: RECT,
    btn_exit: RECT,
    btn_auto: RECT,
    btn_pin: RECT,
    bar_bright: RECT,
    bar_contrast: RECT,
    bar_night: RECT,
    profile_rects: [RECT; MAX_PROFILE_PILLS],
    btn_profile_add: RECT,
    edit_name_rect: RECT,
    btn_save: RECT,
    btn_edit: RECT,
    btn_del: RECT,
    btn_night: RECT }

fn compute_layout(w: i32, h: i32) -> PopupLayout {
    let margin_x = (w as f32 * 0.055).round().clamp(18.0, 32.0) as i32;
    let content_w = (w - margin_x * 2).max(220);
    let content_left = (w - content_w) / 2;
    let content_right = content_left + content_w;

    let header_top = 14;
    let btn_h = 30;
    let gap_btn = 8;

    let exit_w = 64;
    let auto_w = 56;
    let pin_w = 46;

    let btn_exit = RECT { left: content_right - exit_w, top: header_top, right: content_right, bottom: header_top + btn_h };
    let btn_auto = RECT { left: btn_exit.left - gap_btn - auto_w, top: header_top, right: btn_exit.left - gap_btn, bottom: header_top + btn_h };
    let btn_pin = RECT { left: btn_auto.left - gap_btn - pin_w, top: header_top, right: btn_auto.left - gap_btn, bottom: header_top + btn_h };
    let title_rect = RECT { left: content_left, top: header_top, right: btn_pin.left - 12, bottom: header_top + btn_h };

    let divider_y = 54;
    let bar_h = 36;
    let bar_gap = 6;
    let bars_top = 66;

    let bar_bright = RECT { left: content_left, top: bars_top, right: content_right, bottom: bars_top + bar_h };
    let bar_contrast = RECT { left: content_left, top: bars_top + (bar_h + bar_gap), right: content_right, bottom: bars_top + (bar_h + bar_gap) + bar_h };
    let bar_night = RECT { left: content_left, top: bars_top + (bar_h + bar_gap) * 2, right: content_right, bottom: bars_top + (bar_h + bar_gap) * 2 + bar_h };

    let pill_h = 28;
    let add_w = 78;
    let pill_gap = 6;
    let pills_y = bar_night.bottom + 12;
    let pills_avail = (content_w - add_w - pill_gap).max(120);
    let each_w = ((pills_avail - pill_gap * (MAX_PROFILE_PILLS as i32 - 1)) / MAX_PROFILE_PILLS as i32).max(40);

    let mut profile_rects = [RECT::default(); MAX_PROFILE_PILLS];
    for (i, rect) in profile_rects.iter_mut().enumerate() {
        let l = content_left + (i as i32) * (each_w + pill_gap);
        *rect = RECT { left: l, top: pills_y, right: (l + each_w).min(content_right - add_w - pill_gap), bottom: pills_y + pill_h };
    }
    let btn_profile_add = RECT { left: content_right - add_w, top: pills_y, right: content_right, bottom: pills_y + pill_h };

    let editor_y = pills_y + pill_h + 12;
    let editor_h = 32;
    let action_w = 68;
    let action_gap = 6;
    let name_w = (content_w - (action_w + action_gap) * 3).max(110);
    let edit_name_rect = RECT { left: content_left, top: editor_y, right: content_left + name_w, bottom: editor_y + editor_h };
    let btn_save = RECT { left: edit_name_rect.right + action_gap, top: editor_y, right: edit_name_rect.right + action_gap + action_w, bottom: editor_y + editor_h };
    let btn_edit = RECT { left: btn_save.right + action_gap, top: editor_y, right: btn_save.right + action_gap + action_w, bottom: editor_y + editor_h };
    let btn_del = RECT { left: btn_edit.right + action_gap, top: editor_y, right: content_right, bottom: editor_y + editor_h };

    let night_btn_h = 44;
    let night_btn_top = (editor_y + editor_h + 10).min(h - 10 - night_btn_h);
    let btn_night = RECT { left: content_left, top: night_btn_top, right: content_right, bottom: night_btn_top + night_btn_h };

    PopupLayout {
        content_left,
        content_right,
        divider_y,
        title_rect,
        btn_exit,
        btn_auto,
        btn_pin,
        bar_bright,
        bar_contrast,
        bar_night,
        profile_rects,
        btn_profile_add,
        edit_name_rect,
        btn_save,
        btn_edit,
        btn_del,
        btn_night }
}

struct AppUi {
    parent_hwnd: HWND,
    btn_pin: HWND,
    btn_auto: HWND,
    btn_exit: HWND,
    btn_night: HWND,
    btn_profile_add: HWND,
    edit_profile_name: HWND,
    btn_save: HWND,
    btn_edit: HWND,
    btn_del: HWND,
    profile_btns: [HWND; MAX_PROFILE_PILLS],
    profiles: Vec<DisplayProfile>,
    active_profile: Option<String>,
    monitors: Vec<MonitorSlot>,
    selected_monitor: Option<usize>,
    accent_idx: usize,
    bar_bright: HWND,
    bar_contrast: HWND,
    bar_night: HWND,
    brush_bg: HBRUSH,
    brush_card: HBRUSH,
    brush_accent: HBRUSH,
    brush_track: HBRUSH,
    pen_border: HPEN,
    font_title: HGDIOBJ,
    font_body: HGDIOBJ,
    font_pill: HGDIOBJ,
    brightness: i32,
    contrast: i32,
    night_on: bool,
    night_strength: i32,
    autostart_on: bool,
    pinned: bool,
    dragging_bar: Option<isize>,
    last_sun_pt: POINT,
    leave_ticks: u8,
    alpha: u8,
    fade_dir: i8,
    pending_vcp: Option<(u8, u16)> }

fn to_wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

fn draw_text_aligned(hdc: HDC, text: &str, rc: RECT, color: u32, align: i32) {
    unsafe {
        let mut wide: Vec<u16> = OsStr::new(text).encode_wide().collect();
        if wide.is_empty() { return; }
        let mut r = rc;
        let fmt = if align < 0 { DT_LEFT } else if align > 0 { DT_RIGHT } else { DT_CENTER }
            | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
        SetBkMode(hdc, TRANSPARENT);
        SetTextColor(hdc, COLORREF(color));
        let _ = DrawTextW(hdc, &mut wide, &mut r, fmt);
    }
}

fn try_set_laptop_brightness_wmi(percent: u16) -> bool {
    let pct = percent.min(100);
    let cmd = format!(
        "$m = Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightnessMethods -ErrorAction SilentlyContinue; if ($m) {{ Invoke-CimMethod -InputObject $m -MethodName WmiSetBrightness -Arguments @{{ Brightness={}; Timeout=1 }} | Out-Null; exit 0 }} else {{ exit 1 }}",
        pct
    );
    let status = std::process::Command::new("powershell.exe")
        .args(["-NoProfile", "-NonInteractive", "-WindowStyle", "Hidden", "-Command", &cmd])
        .creation_flags(0x08000000) // CREATE_NO_WINDOW
        .status();
    status.map(|s| s.success()).unwrap_or(false)
}

static WMI_BRIGHT_SUPPORTED: std::sync::atomic::AtomicI8 = std::sync::atomic::AtomicI8::new(-1); // -1 unknown, 0 no, 1 yes

#[derive(Clone)]
struct MonitorSlot {
    index: usize,
    #[allow(dead_code)]
    label: String,
    ddc_ok: bool,
    brightness: i32,
    contrast: i32,
    night_on: bool,
    night_strength: i32 }

fn probe_monitors_v2() -> Vec<MonitorSlot> {
    let displays = std::panic::catch_unwind(|| Display::enumerate()).unwrap_or_default();
    if displays.is_empty() {
        DDC_LAST_OK.store(false, Ordering::Release);
        return vec![MonitorSlot {
            index: 0,
            label: "Pantalla 1 (LUT)".into(),
            ddc_ok: false,
            brightness: 75,
            contrast: 75,
            night_on: false,
            night_strength: 45 }];
    }
    let mut slots = Vec::with_capacity(displays.len());
    let mut any_ddc = false;
    for (i, mut d) in displays.into_iter().enumerate() {
        let ddc_ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            d.handle.get_vcp_feature(0x10).is_ok()
        })).unwrap_or(false);
        if ddc_ok { any_ddc = true; }
        slots.push(MonitorSlot {
            index: i,
            label: if ddc_ok { format!("Pantalla {} · DDC", i + 1) } else { format!("Pantalla {} · LUT", i + 1) },
            ddc_ok,
            brightness: 75,
            contrast: 75,
            night_on: false,
            night_strength: 45 });
    }
    DDC_LAST_OK.store(any_ddc, Ordering::Release);
    slots
}

#[allow(dead_code)]
fn apply_vcp_target(target_idx: Option<usize>, code: u8, value: u16, any_ddc_hint: bool) -> bool {
    let displays = std::panic::catch_unwind(|| Display::enumerate()).unwrap_or_default();
    let mut ok = false;
    for (i, mut display) in displays.into_iter().enumerate() {
        if let Some(t) = target_idx {
            if i != t { continue; }
        }
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            display.handle.set_vcp_feature(code, value).is_ok()
        })).unwrap_or(false) {
            ok = true;
        }
    }
    if !ok && code == 0x10 && !any_ddc_hint {
        let wmi_state = WMI_BRIGHT_SUPPORTED.load(Ordering::Acquire);
        if wmi_state != 0 {
            let worked = try_set_laptop_brightness_wmi(value);
            WMI_BRIGHT_SUPPORTED.store(if worked { 1 } else { 0 }, Ordering::Release);
            ok = worked;
        }
    }
    ok
}

fn apply_vcp_once(code: u8, value: u16) {
    if let Ok(mut q) = DDC_QUEUE.lock() { *q = Some((code, value)); }
    if DDC_WORKER_ACTIVE.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok() {
        std::thread::spawn(|| loop {
            let next = DDC_QUEUE.lock().ok().and_then(|mut q| q.take());
            let Some((c, v)) = next else {
                DDC_WORKER_ACTIVE.store(false, Ordering::Release);
                if DDC_QUEUE.lock().ok().and_then(|q| *q).is_some()
                    && DDC_WORKER_ACTIVE.compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire).is_ok()
                {
                    continue;
                }
                break;
            };

            let displays = std::panic::catch_unwind(|| Display::enumerate()).unwrap_or_default();
            let mut any_ok = false;
            for mut display in displays {
                if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    display.handle.set_vcp_feature(c, v).is_ok()
                })).unwrap_or(false) {
                    any_ok = true;
                }
            }

            if !any_ok && c == 0x10 {
                any_ok = try_set_laptop_brightness_wmi(v);
            }
            DDC_LAST_OK.store(any_ok, Ordering::Release);
        });
    }
}

fn set_gamma(enabled: bool, strength_percent: i32) {
    let f = if enabled { (strength_percent as f32 / 100.0).clamp(0.0, 1.0) * 0.82 } else { 0.0 };
    let g_mult = (1.0 - 0.24 * f).clamp(0.74, 1.0);
    let b_mult = (1.0 - 0.56 * f).clamp(0.48, 1.0);
    let mut ramp = [[0u16; 256]; 3];
    for i in 0..256 {
        let base = (i * 257) as f32;
        ramp[0][i] = base.min(65535.0) as u16;
        ramp[1][i] = (base * g_mult).min(65535.0) as u16;
        ramp[2][i] = (base * b_mult).min(65535.0) as u16;
    }
    unsafe {
        let hdc = GetDC(None);
        let ok = SetDeviceGammaRamp(hdc, ramp.as_ptr() as *const c_void);
        if !ok.as_bool() && enabled {
            let mut fallback = [[0u16; 256]; 3];
            for i in 0..256 {
                let base = (i * 257) as f32;
                fallback[0][i] = base as u16;
                fallback[1][i] = (base * 0.86) as u16;
                fallback[2][i] = (base * 0.65) as u16;
            }
            let _ = SetDeviceGammaRamp(hdc, fallback.as_ptr() as *const c_void);
        }
        ReleaseDC(None, hdc);
    }
}

fn query_autostart() -> bool {
    let subkey = to_wide(RUN_SUBKEY);
    let name = to_wide(APP_RUN_NAME);
    let mut hkey = HKEY::default();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), 0, KEY_READ, &mut hkey).is_err() { return false; }
        let mut size = 0u32;
        let ok = RegQueryValueExW(hkey, PCWSTR(name.as_ptr()), None, None, None, Some(&mut size)).is_ok();
        let _ = RegCloseKey(hkey);
        ok && size > 0
    }
}

fn set_autostart(enable: bool) -> Result<(), String> {
    let subkey = to_wide(RUN_SUBKEY);
    let name = to_wide(APP_RUN_NAME);
    unsafe {
        if enable {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            let quoted = format!("\"{}\"", exe.display());
            let val = to_wide(&quoted);
            let mut hkey = HKEY::default();
            RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), 0, None, REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut hkey, None)
                .ok().map_err(|e| e.to_string())?;
            let bytes = std::slice::from_raw_parts(val.as_ptr() as *const u8, val.len() * 2);
            let res = RegSetValueExW(hkey, PCWSTR(name.as_ptr()), 0, REG_SZ, Some(bytes)).ok().map_err(|e| e.to_string());
            let _ = RegCloseKey(hkey);
            res?;
        } else {
            let mut hkey = HKEY::default();
            if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), 0, KEY_WRITE, &mut hkey).is_ok() {
                let _ = RegDeleteValueW(hkey, PCWSTR(name.as_ptr()));
                let _ = RegCloseKey(hkey);
            }
        }
    }
    Ok(())
}

fn save_state_reg(ui: &AppUi) {
    let subkey = to_wide(STATE_SUBKEY);
    unsafe {
        let mut hkey = HKEY::default();
        if RegCreateKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), 0, None, REG_OPTION_NON_VOLATILE, KEY_WRITE, None, &mut hkey, None).is_err() {
            return;
        }
        let write_str = |name: &str, val: &str| {
            let n = to_wide(name);
            let v = to_wide(val);
            let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
            let _ = RegSetValueExW(hkey, PCWSTR(n.as_ptr()), 0, REG_SZ, Some(bytes));
        };
        write_str("Brightness", &ui.brightness.to_string());
        write_str("Contrast", &ui.contrast.to_string());
        write_str("NightOn", if ui.night_on { "1" } else { "0" });
        write_str("NightStrength", &ui.night_strength.to_string());
        write_str("Pinned", if ui.pinned { "1" } else { "0" });
        let _ = RegCloseKey(hkey);
    }
}

fn load_state_reg() -> (i32, i32, bool, i32, bool) {
    let subkey = to_wide(STATE_SUBKEY);
    let (mut b, mut c, mut n_on, mut n_str, mut pin) = (75, 75, false, 45, false);
    unsafe {
        let mut hkey = HKEY::default();
        if RegOpenKeyExW(HKEY_CURRENT_USER, PCWSTR(subkey.as_ptr()), 0, KEY_READ, &mut hkey).is_err() {
            return (b, c, n_on, n_str, pin);
        }
        let read_str = |name: &str| -> Option<String> {
            let n = to_wide(name);
            let mut size = 0u32;
            if RegQueryValueExW(hkey, PCWSTR(n.as_ptr()), None, None, None, Some(&mut size)).is_err() || size < 2 { return None; }
            let mut buf = vec![0u16; (size as usize / 2) + 1];
            if RegQueryValueExW(hkey, PCWSTR(n.as_ptr()), None, None, Some(buf.as_mut_ptr() as *mut u8), Some(&mut size)).is_err() { return None; }
            let len = buf.iter().position(|&x| x == 0).unwrap_or(buf.len());
            Some(String::from_utf16_lossy(&buf[..len]))
        };
        if let Some(v) = read_str("Brightness").and_then(|s| s.parse::<i32>().ok()) { b = v.clamp(0, 100); }
        if let Some(v) = read_str("Contrast").and_then(|s| s.parse::<i32>().ok()) { c = v.clamp(0, 100); }
        if let Some(v) = read_str("NightOn") { n_on = v == "1"; }
        if let Some(v) = read_str("NightStrength").and_then(|s| s.parse::<i32>().ok()) { n_str = v.clamp(0, 100); }
        if let Some(v) = read_str("Pinned") { pin = v == "1"; }
        let _ = RegCloseKey(hkey);
    }
    (b, c, n_on, n_str, pin)
}

fn profiles_file_path() -> std::path::PathBuf {
    let base = std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("TrayDisplayControl").join("profiles.txt")
}

fn accent_path() -> std::path::PathBuf {
    let base = std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("TrayDisplayControl").join("accent.txt")
}

fn load_accent_idx() -> usize {
    std::fs::read_to_string(accent_path())
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .map(|i| i % 4)
        .unwrap_or(0)
}

fn save_accent_idx(idx: usize) {
    let path = accent_path();
    if let Some(p) = path.parent() { let _ = std::fs::create_dir_all(p); }
    let _ = std::fs::write(path, (idx % 4).to_string());
}

// COLORREF en BGR: 0x00BBGGRR
fn accent_palette(idx: usize) -> (&'static str, COLORREF, COLORREF) {
    match idx % 4 {
        1 => ("Cian",    COLORREF(0x00E5B838), COLORREF(0x00B88A1E)),
        2 => ("Ámbar",   COLORREF(0x0028A7F5), COLORREF(0x00167CC2)),
        3 => ("Violeta", COLORREF(0x00F07A9B), COLORREF(0x00C25274)),
        _ => ("Verde",   COLORREF(0x006BC474), COLORREF(0x004D9E57)),
    }
}

fn monitor_slots_path() -> std::path::PathBuf {
    let base = std::env::var_os("APPDATA").map(std::path::PathBuf::from).unwrap_or_else(|| std::path::PathBuf::from("."));
    base.join("TrayDisplayControl").join("displays_v2.txt")
}

#[allow(dead_code)]
fn save_monitor_slots_v2(slots: &[MonitorSlot]) {
    let path = monitor_slots_path();
    if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
    let mut out = String::new();
    for s in slots {
        out.push_str(&format!("{}|{}|{}|{}|{}\n", s.index, s.brightness.clamp(0, 100), s.contrast.clamp(0, 100), if s.night_on { 1 } else { 0 }, s.night_strength.clamp(0, 100)));
    }
    let _ = std::fs::write(path, out);
}

fn load_monitor_slots_v2() -> Vec<MonitorSlot> {
    let mut slots = probe_monitors_v2();
    let Ok(raw) = std::fs::read_to_string(monitor_slots_path()) else { return slots; };
    for line in raw.lines() {
        let parts: Vec<&str> = line.split('|').collect();
        if parts.len() != 5 { continue; }
        let Ok(idx) = parts[0].parse::<usize>() else { continue; };
        if let Some(s) = slots.iter_mut().find(|m| m.index == idx) {
            s.brightness = parts[1].parse::<i32>().unwrap_or(s.brightness).clamp(0, 100);
            s.contrast = parts[2].parse::<i32>().unwrap_or(s.contrast).clamp(0, 100);
            s.night_on = parts[3] == "1";
            s.night_strength = parts[4].parse::<i32>().unwrap_or(s.night_strength).clamp(0, 100);
        }
    }
    slots
}

fn load_profiles() -> Vec<DisplayProfile> {
    let Ok(raw) = std::fs::read_to_string(profiles_file_path()) else {
        return vec![
            DisplayProfile { name: "Trabajo".into(), brightness: 75, contrast: 75, night_on: false, night_strength: 45 },
            DisplayProfile { name: "Noche".into(),   brightness: 30, contrast: 65, night_on: true,  night_strength: 65 },
            DisplayProfile { name: "Juego".into(),   brightness: 100, contrast: 85, night_on: false, night_strength: 0 },
        ];
    };
    let mut out = Vec::new();
    for line in raw.lines() {
        let parts: Vec<&str> = line.split('|').collect();
        if parts.len() != 5 { continue; }
        let name = parts[0].trim();
        if name.is_empty() { continue; }
        out.push(DisplayProfile {
            name: name.to_string(),
            brightness: parts[1].parse::<i32>().unwrap_or(75).clamp(0, 100),
            contrast: parts[2].parse::<i32>().unwrap_or(75).clamp(0, 100),
            night_on: parts[3] == "1",
            night_strength: parts[4].parse::<i32>().unwrap_or(45).clamp(0, 100) });
    }
    out
}

fn save_profiles(profiles: &[DisplayProfile]) {
    let path = profiles_file_path();
    if let Some(parent) = path.parent() { let _ = std::fs::create_dir_all(parent); }
    let mut buf = String::new();
    for p in profiles {
        let clean = p.name.replace('|', " ").replace(['\r', '\n'], " ");
        let clean = clean.trim();
        if clean.is_empty() { continue; }
        buf.push_str(&format!("{}|{}|{}|{}|{}\n", clean, p.brightness.clamp(0, 100), p.contrast.clamp(0, 100), if p.night_on { 1 } else { 0 }, p.night_strength.clamp(0, 100)));
    }
    let _ = std::fs::write(path, buf);
}

fn upsert_profile(profiles: &mut Vec<DisplayProfile>, profile: DisplayProfile) {
    if let Some(existing) = profiles.iter_mut().find(|p| p.name.eq_ignore_ascii_case(&profile.name)) {
        *existing = profile;
    } else {
        profiles.push(profile);
    }
    save_profiles(profiles);
}

fn delete_profile_by_name(profiles: &mut Vec<DisplayProfile>, name: &str) {
    profiles.retain(|p| !p.name.eq_ignore_ascii_case(name));
    save_profiles(profiles);
}

fn sync_add_profile_button(ui: &AppUi) {
    unsafe {
        let _can_add = ui.profiles.len() < MAX_PROFILE_PILLS;
                let _ = InvalidateRect(ui.btn_profile_add, None, BOOL(0));
    }
}

fn refresh_profile_buttons(ui: &AppUi) {
    unsafe {
        for i in 0..MAX_PROFILE_PILLS {
            let btn = ui.profile_btns[i];
            if let Some(p) = ui.profiles.get(i) {
                let w_name = to_wide(&p.name);
                let _ = SetWindowTextW(btn, PCWSTR(w_name.as_ptr()));
                let _ = ShowWindow(btn, SW_SHOWNA);
                let _ = InvalidateRect(btn, None, BOOL(0));
            } else {
                let _ = ShowWindow(btn, SW_HIDE);
            }
        }
    }
    sync_add_profile_button(ui);
}
// synced via sync_add_profile_button

fn set_gamma_soft(night_on: bool, night_strength: i32, brightness: i32, contrast: i32) {
    let ddc_ok = DDC_LAST_OK.load(Ordering::Acquire);
    let b_factor = if ddc_ok {
        1.0_f32
    } else {
        // Rango seguro [0.45, 1.05] para no dejar la pantalla negra en laptops/sin DDC
        (0.45 + (brightness.clamp(0, 100) as f32 / 100.0) * 0.60).clamp(0.45, 1.05)
    };
    let c_factor = if ddc_ok {
        1.0_f32
    } else {
        (0.82 + (contrast.clamp(0, 100) as f32 / 100.0) * 0.26).clamp(0.82, 1.08)
    };

    let f = if night_on { (night_strength as f32 / 100.0).clamp(0.0, 1.0) * 0.82 } else { 0.0 };
    let g_mult = (1.0 - 0.24 * f).clamp(0.74, 1.0);
    let b_mult = (1.0 - 0.56 * f).clamp(0.48, 1.0);

    let mut ramp = [[0u16; 256]; 3];
    for i in 0..256 {
        let norm = i as f32 / 255.0;
        let contrasted = ((norm - 0.5) * c_factor + 0.5).clamp(0.0, 1.0);
        let base = (contrasted * b_factor * 65535.0).clamp(0.0, 65535.0);
        ramp[0][i] = base as u16;
        ramp[1][i] = (base * g_mult).min(65535.0) as u16;
        ramp[2][i] = (base * b_mult).min(65535.0) as u16;
    }

    unsafe {
        let hdc = GetDC(None);
        let ok = SetDeviceGammaRamp(hdc, ramp.as_ptr() as *const c_void);
        if !ok.as_bool() && (night_on || !ddc_ok) {
            set_gamma(night_on, night_strength);
        }
        ReleaseDC(None, hdc);
    }
}

fn apply_profile_to_ui(ui: &mut AppUi, p: &DisplayProfile) {
    ui.active_profile = Some(p.name.clone());
    ui.brightness = p.brightness.clamp(0, 100);
    ui.contrast = p.contrast.clamp(0, 100);
    ui.night_on = p.night_on;
    ui.night_strength = p.night_strength.clamp(0, 100);
    ui.pending_vcp = Some((0x10, ui.brightness as u16));
    unsafe { let _ = SetTimer(ui.parent_hwnd, TIMER_DDC_DEBOUNCE, 120, None); }
    apply_vcp_once(0x12, ui.contrast as u16);
    set_gamma_soft(ui.night_on, ui.night_strength, ui.brightness, ui.contrast);
    save_state_reg(ui);
    unsafe {
        let _ = InvalidateRect(ui.bar_bright, None, BOOL(0));
        let _ = InvalidateRect(ui.bar_contrast, None, BOOL(0));
        let _ = InvalidateRect(ui.bar_night, None, BOOL(0));
        let _ = InvalidateRect(ui.btn_night, None, BOOL(0));
    }
    refresh_profile_buttons(ui);
}

fn start_fade(hwnd: HWND, ui: &mut AppUi, dir: i8) {
    unsafe {
        ui.fade_dir = dir;
        if dir > 0 {
            if !IsWindowVisible(hwnd).as_bool() {
                ui.alpha = 24;
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), ui.alpha, LAYERED_WINDOW_ATTRIBUTES_FLAGS(LWA_ALPHA.0));
            }
            let _ = ShowWindow(hwnd, SW_SHOWNA);
            let alpha_start = {
            let ud = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const AppUi;
            if ud.is_null() { POPUP_ALPHA_TARGET } else { (*ud).alpha.max(24) }
        }; let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha_start, LWA_ALPHA); let _ = SetTimer(hwnd, TIMER_FADE, 16, None);
        }
        let _ = SetTimer(hwnd, TIMER_FADE, 16, None);
    }
}

fn show_docked_popup(hwnd: HWND, focus: bool, sun_pt: POINT) {
    unsafe {
        let dpi = GetDpiForWindow(hwnd);
        let scale = if dpi > 0 { dpi as f32 / 96.0 } else { 1.0 };
        let w = (POPUP_W as f32 * scale).round() as i32;
        let h = (POPUP_H as f32 * scale).round() as i32;
        let gap = (20.0 * scale).round() as i32;

        let hmon = MonitorFromPoint(sun_pt, MONITOR_DEFAULTTONEAREST);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..zeroed() };
        let (work, mon) = if GetMonitorInfoW(hmon, &mut mi).as_bool() { (mi.rcWork, mi.rcMonitor) } else {
            let r = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
            (r, r)
        };

        let (x, y) = if (mon.bottom - work.bottom) > 20 {
            ((sun_pt.x - w / 2).clamp(work.left + gap, (work.right - w - gap).max(work.left + gap)), (work.bottom - h - gap).max(work.top + gap))
        } else if (work.top - mon.top) > 20 {
            ((sun_pt.x - w / 2).clamp(work.left + gap, (work.right - w - gap).max(work.left + gap)), work.top + gap)
        } else if (work.left - mon.left) > 20 {
            (work.left + gap, (sun_pt.y - h / 2).clamp(work.top + gap, (work.bottom - h - gap).max(work.top + gap)))
        } else {
            ((work.right - w - gap).max(work.left + gap), (sun_pt.y - h / 2).clamp(work.top + gap, (work.bottom - h - gap).max(work.top + gap)))
        };

        let _ = SetWindowPos(hwnd, HWND_TOPMOST, x, y, w, h, SWP_NOACTIVATE);
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppUi;
        if !ptr.is_null() {
            let ui = &mut *ptr; ui.fade_dir = 1;
            if !IsWindowVisible(hwnd).as_bool() {
                ui.alpha = 24;
                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), ui.alpha, LAYERED_WINDOW_ATTRIBUTES_FLAGS(LWA_ALPHA.0));
            }
            let _ = SetTimer(hwnd, TIMER_FADE, 16, None);
        }
        let _ = ShowWindow(hwnd, SW_SHOWNA);
            let alpha_start = {
            let ud = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *const AppUi;
            if ud.is_null() { POPUP_ALPHA_TARGET } else { (*ud).alpha.max(24) }
        }; let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), alpha_start, LWA_ALPHA); let _ = SetTimer(hwnd, TIMER_FADE, 16, None);
        if focus { let _ = SetForegroundWindow(hwnd); }
        let _ = SetTimer(hwnd, TIMER_HOVER_LEAVE, 120, None);
    }
}

fn is_cursor_on_popup_or_sun(hwnd: HWND, sun_pt: POINT) -> bool {
    unsafe {
        let mut pt = POINT::default();
        let mut rc = RECT::default();
        if GetCursorPos(&mut pt).is_err() || GetWindowRect(hwnd, &mut rc).is_err() { return false; }
        let pad = 6;
        let on_popup = pt.x >= rc.left - pad && pt.x <= rc.right + pad && pt.y >= rc.top - pad && pt.y <= rc.bottom + pad;
        let on_sun = (pt.x - sun_pt.x).abs() <= 28 && (pt.y - sun_pt.y).abs() <= 28;
        on_popup || on_sun
    }
}

fn create_sun_hicon() -> HICON {
    unsafe {
        let size = 32usize;
        let mut bgra = vec![0u8; size * size * 4];
        let c = (size as f32 - 1.0) / 2.0;
        for y in 0..size {
            for x in 0..size {
                let dx = x as f32 - c;
                let dy = y as f32 - c;
                let dist = (dx * dx + dy * dy).sqrt();
                let angle = dy.atan2(dx);
                let idx = (y * size + x) * 4;
                if dist <= 6.8 || (dist >= 9.6 && dist <= 14.5 && (angle * 8.0).cos() > 0.35) {
                    bgra[idx] = 40; bgra[idx + 1] = 198; bgra[idx + 2] = 255; bgra[idx + 3] = 255;
                }
            }
        }
        let hdc = GetDC(None);
        let color_bmp = CreateBitmap(size as i32, size as i32, 1, 32, Some(bgra.as_ptr() as *const c_void));
        let mask_bmp = CreateBitmap(size as i32, size as i32, 1, 1, None);
        ReleaseDC(None, hdc);
        let mut ii = ICONINFO { fIcon: BOOL(1), xHotspot: 0, yHotspot: 0, hbmMask: mask_bmp, hbmColor: color_bmp };
        let hicon = CreateIconIndirect(&mut ii).unwrap_or_default();
        let _ = DeleteObject(color_bmp);
        let _ = DeleteObject(mask_bmp);
        hicon
    }
}

fn bar_metrics(w: i32) -> (RECT, i32, i32, RECT) {
    let label_w = 104;
    let pct_w = 56;
    let gap = 12;
    let label_rect = RECT { left: 0, top: 0, right: label_w, bottom: 0 };
    let track_left = label_w + gap;
    let track_right = (w - pct_w - gap).max(track_left + 40);
    let pct_rect = RECT { left: w - pct_w, top: 0, right: w, bottom: 0 };
    (label_rect, track_left, track_right, pct_rect)
}

fn update_bar_from_cursor(bar: HWND, bar_id: isize, ui: &mut AppUi) {
    unsafe {
        let mut pt = POINT::default();
        let mut rc = RECT::default();
        let mut client = RECT::default();
        if GetCursorPos(&mut pt).is_err() || GetWindowRect(bar, &mut rc).is_err() || GetClientRect(bar, &mut client).is_err() { return; }
        let w = (client.right - client.left).max(1);
        let (_, track_left, track_right, _) = bar_metrics(w);
        let pct = (((pt.x - rc.left - track_left) as f32 / (track_right - track_left).max(1) as f32) * 100.0).round().clamp(0.0, 100.0) as i32;

        ui.active_profile = None;
        if bar_id == ID_BAR_BRIGHT {
            ui.brightness = pct;
            ui.pending_vcp = Some((0x10, pct as u16));
            let _ = SetTimer(ui.parent_hwnd, TIMER_DDC_DEBOUNCE, 180, None);
        } else if bar_id == ID_BAR_CONTRAST {
            ui.contrast = pct;
            ui.pending_vcp = Some((0x12, pct as u16));
            let _ = SetTimer(ui.parent_hwnd, TIMER_DDC_DEBOUNCE, 180, None);
        } else {
            ui.night_strength = pct;
            if ui.night_on { set_gamma(true, pct); }
        }
        refresh_profile_buttons(ui);
        let _ = InvalidateRect(bar, None, BOOL(0));
    }
}

extern "system" fn bar_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppUi;
        let bar_id = if ptr.is_null() { 0 } else if hwnd == (*ptr).bar_bright { ID_BAR_BRIGHT } else if hwnd == (*ptr).bar_contrast { ID_BAR_CONTRAST } else { ID_BAR_NIGHT };

        match msg {
            0x0020 => {
                let _ = SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default());
                LRESULT(1)
            }
            WM_LBUTTONDOWN => {
                if !ptr.is_null() {
                    let ui = &mut *ptr; ui.dragging_bar = Some(bar_id);
                    let _ = SetCapture(hwnd);
                    update_bar_from_cursor(hwnd, bar_id, ui);
                }
                LRESULT(0)
            }
            WM_MOUSEMOVE => {
                if !ptr.is_null() {
                    let ui = &mut *ptr; if ui.dragging_bar == Some(bar_id) { update_bar_from_cursor(hwnd, bar_id, ui); }
                }
                LRESULT(0)
            }
            WM_LBUTTONUP => {
                if !ptr.is_null() {
                    let ui = &mut *ptr; if ui.dragging_bar == Some(bar_id) {
                        ui.dragging_bar = None;
                        let _ = ReleaseCapture();
                        save_state_reg(ui);
                    }
                }
                LRESULT(0)
            }
            WM_MOUSEWHEEL => {
                if !ptr.is_null() {
                    let ui = &mut *ptr; let step = if ((wparam.0 >> 16) as i16) >= 0 { 5 } else { -5 };
                    ui.active_profile = None;
                    if bar_id == ID_BAR_BRIGHT {
                        ui.brightness = (ui.brightness + step).clamp(0, 100);
                        ui.pending_vcp = Some((0x10, ui.brightness as u16));
                        let _ = SetTimer(ui.parent_hwnd, TIMER_DDC_DEBOUNCE, 140, None);
                    } else if bar_id == ID_BAR_CONTRAST {
                        ui.contrast = (ui.contrast + step).clamp(0, 100);
                        ui.pending_vcp = Some((0x12, ui.contrast as u16));
                        let _ = SetTimer(ui.parent_hwnd, TIMER_DDC_DEBOUNCE, 140, None);
                    } else {
                        ui.night_strength = (ui.night_strength + step).clamp(0, 100);
                        if ui.night_on { set_gamma(true, ui.night_strength); }
                    }
                    save_state_reg(ui);
                    refresh_profile_buttons(ui);
                    let _ = InvalidateRect(hwnd, None, BOOL(0));
                }
                LRESULT(0)
            }
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = zeroed();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut client = RECT::default();
                let _ = GetClientRect(hwnd, &mut client);
                let w = (client.right - client.left).max(1);
                let h = (client.bottom - client.top).max(1);

                if !ptr.is_null() {
                    let ui = &*ptr;
                    let mem_dc = CreateCompatibleDC(hdc);
                    let mem_bmp = CreateCompatibleBitmap(hdc, w, h);
                    let old_bmp = SelectObject(mem_dc, HGDIOBJ(mem_bmp.0));
                    let _ = FillRect(mem_dc, &client, ui.brush_bg);

                    let (label, val, active_accent) = if bar_id == ID_BAR_BRIGHT {
                        ("Brillo", ui.brightness, true)
                    } else if bar_id == ID_BAR_CONTRAST {
                        ("Contraste", ui.contrast, true)
                    } else {
                        ("Night Shift", ui.night_strength, ui.night_on)
                    };

                    let (mut lbl_rc, t_left, t_right, mut pct_rc) = bar_metrics(w);
                    lbl_rc.bottom = h;
                    pct_rc.bottom = h;

                    let old_font = SelectObject(mem_dc, ui.font_body);
                    draw_text_aligned(mem_dc, label, lbl_rc, COL_TEXT, -1);

                    let t_cy = h / 2;
                    let _ = SelectObject(mem_dc, HGDIOBJ(ui.pen_border.0));
                    let _ = SelectObject(mem_dc, HGDIOBJ(ui.brush_track.0));
                    let _ = RoundRect(mem_dc, t_left, t_cy - 3, t_right, t_cy + 3, 6, 6);

                    let knob_x = t_left + (((t_right - t_left) as f32) * (val.clamp(0, 100) as f32 / 100.0)).round() as i32;
                    let fill_brush = if active_accent { ui.brush_accent } else { ui.brush_track };
                    let _ = SelectObject(mem_dc, HGDIOBJ(fill_brush.0));
                    let _ = RoundRect(mem_dc, t_left, t_cy - 3, knob_x.max(t_left + 4), t_cy + 3, 6, 6);

                    let _ = SelectObject(mem_dc, HGDIOBJ(ui.pen_border.0));
                    let knob_brush = if active_accent { ui.brush_accent } else { ui.brush_card };
                    let _ = SelectObject(mem_dc, HGDIOBJ(knob_brush.0));
                    let _ = Ellipse(mem_dc, knob_x - 8, t_cy - 8, knob_x + 8, t_cy + 8);

                    let pct_txt = format!("{}%", val);
                    draw_text_aligned(mem_dc, &pct_txt, pct_rc, if active_accent { COL_TEXT } else { COL_MUTED }, 1);

                    let _ = BitBlt(hdc, 0, 0, w, h, mem_dc, 0, 0, SRCCOPY);
                    let _ = SelectObject(mem_dc, old_font);
                    let _ = SelectObject(mem_dc, old_bmp);
                    let _ = DeleteObject(HGDIOBJ(mem_bmp.0));
                    let _ = DeleteObject(HGDIOBJ(mem_dc.0));
                }
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

fn apply_layout_to_children(hwnd: HWND, ui: &AppUi) {
    unsafe {
        let mut client = RECT::default();
        if GetClientRect(hwnd, &mut client).is_err() { return; }
        let lay = compute_layout((client.right - client.left).max(1), (client.bottom - client.top).max(1));
        let place = |ctrl: HWND, r: RECT| {
            let _ = SetWindowPos(ctrl, HWND_TOPMOST, r.left, r.top, (r.right - r.left).max(1), (r.bottom - r.top).max(1), SWP_NOACTIVATE | SWP_NOZORDER);
        };
        place(ui.btn_pin, lay.btn_pin);
        place(ui.btn_auto, lay.btn_auto);
        place(ui.btn_exit, lay.btn_exit);
        place(ui.bar_bright, lay.bar_bright);
        place(ui.bar_contrast, lay.bar_contrast);
        place(ui.bar_night, lay.bar_night);
        for i in 0..MAX_PROFILE_PILLS { place(ui.profile_btns[i], lay.profile_rects[i]); }
        place(ui.btn_profile_add, lay.btn_profile_add);
        place(ui.edit_profile_name, lay.edit_name_rect);
        place(ui.btn_save, lay.btn_save);
        place(ui.btn_edit, lay.btn_edit);
        place(ui.btn_del, lay.btn_del);
        place(ui.btn_night, lay.btn_night);
    }
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_CREATE => {
                let cs = &*(lparam.0 as *const CREATESTRUCTW);
                let hinst: HMODULE = cs.hInstance.into();

                let brush_bg = CreateSolidBrush(COLORREF(COL_BG));
                let brush_card = CreateSolidBrush(COLORREF(COL_CARD));
                let brush_accent = CreateSolidBrush(COLORREF(COL_ACCENT));
                let brush_track = CreateSolidBrush(COLORREF(COL_TRACK));
                let pen_border = CreatePen(PS_SOLID, 1, COLORREF(COL_BORDER));
                let font_title = HGDIOBJ(CreateFontW(-18, 0, 0, 0, FW_BOLD.0 as i32, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI")).0);
                let font_body = HGDIOBJ(CreateFontW(-15, 0, 0, 0, FW_SEMIBOLD.0 as i32, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI")).0);
                let font_pill = HGDIOBJ(CreateFontW(-13, 0, 0, 0, FW_SEMIBOLD.0 as i32, 0, 0, 0, 1, 0, 0, 5, 0, w!("Segoe UI")).0);

                let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), 244, LAYERED_WINDOW_ATTRIBUTES_FLAGS(LWA_ALPHA.0));

                let vis: WINDOW_STYLE = WS_CHILD | WS_VISIBLE;
                let owner_style = WINDOW_STYLE(BS_OWNERDRAW_STYLE);
                let lay = compute_layout(POPUP_W, POPUP_H);

                let make_btn = |text: PCWSTR, id: isize, r: RECT| -> HWND {
                    CreateWindowExW(Default::default(), w!("BUTTON"), text, vis | owner_style, r.left, r.top, (r.right - r.left).max(1), (r.bottom - r.top).max(1), hwnd, HMENU(id as *mut c_void), hinst, None).unwrap_or_default()
                };

                let btn_pin = make_btn(w!("Pin"), ID_BTN_PIN, lay.btn_pin);
                let btn_auto = make_btn(w!("Auto"), ID_BTN_AUTO, lay.btn_auto);
                let btn_exit = make_btn(w!("Salir"), ID_BTN_EXIT, lay.btn_exit);

                let bar_cls = w!("TrayCleanBarWnd");
                let bar_wc = WNDCLASSW { lpfnWndProc: Some(bar_proc), hInstance: hinst.into(), hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: bar_cls, ..zeroed() };
                RegisterClassW(&bar_wc);

                let make_bar = |id: isize, r: RECT| -> HWND {
                    CreateWindowExW(Default::default(), bar_cls, w!(""), vis, r.left, r.top, (r.right - r.left).max(1), (r.bottom - r.top).max(1), hwnd, HMENU(id as *mut c_void), hinst, None).unwrap_or_default()
                };
                let bar_bright = make_bar(ID_BAR_BRIGHT, lay.bar_bright);
                let bar_contrast = make_bar(ID_BAR_CONTRAST, lay.bar_contrast);
                let bar_night = make_bar(ID_BAR_NIGHT, lay.bar_night);

                let profiles = load_profiles();
                let mut profile_btns = [HWND::default(); MAX_PROFILE_PILLS];
                for i in 0..MAX_PROFILE_PILLS {
                    let initial_txt = profiles.get(i).map(|p| p.name.as_str()).unwrap_or("");
                    let w_txt = to_wide(initial_txt);
                    let hbtn = CreateWindowExW(Default::default(), w!("BUTTON"), PCWSTR(w_txt.as_ptr()), WS_CHILD | owner_style, lay.profile_rects[i].left, lay.profile_rects[i].top, (lay.profile_rects[i].right - lay.profile_rects[i].left).max(1), (lay.profile_rects[i].bottom - lay.profile_rects[i].top).max(1), hwnd, HMENU((ID_PROFILE_BASE + i as isize) as *mut c_void), hinst, None).unwrap_or_default();
                    if profiles.get(i).is_some() { let _ = ShowWindow(hbtn, SW_SHOWNA); }
                    profile_btns[i] = hbtn;
                }
                let btn_profile_add = make_btn(w!("+ Nuevo"), ID_BTN_PROFILE_ADD, lay.btn_profile_add);

                let edit_profile_name = CreateWindowExW(
                    Default::default(),
                    w!("EDIT"),
                    w!(""),
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE(ES_AUTOHSCROLL_STYLE),
                    lay.edit_name_rect.left,
                    lay.edit_name_rect.top,
                    (lay.edit_name_rect.right - lay.edit_name_rect.left).max(1),
                    (lay.edit_name_rect.bottom - lay.edit_name_rect.top).max(1),
                    hwnd,
                    HMENU(ID_EDIT_PROFILE_NAME as *mut c_void),
                    hinst,
                    None,
                ).unwrap_or_default();
                let _ = SendMessageW(edit_profile_name, 0x0030, WPARAM(font_pill.0 as usize), LPARAM(1)); // WM_SETFONT

                let btn_save = make_btn(w!("Guardar"), ID_BTN_PROFILE_SAVE, lay.btn_save);
                let btn_edit = make_btn(w!("Editar"), ID_BTN_PROFILE_EDIT, lay.btn_edit);
                let btn_del = make_btn(w!("Borrar"), ID_BTN_PROFILE_DEL, lay.btn_del);
                let btn_night = make_btn(w!("Night Shift"), ID_BTN_NIGHT_TOGGLE, lay.btn_night);

                let (init_b, init_c, init_night_on, init_night_str, init_pin) = load_state_reg();
                if init_night_on { set_gamma(true, init_night_str); }

        let state = Box::new(AppUi {
                    parent_hwnd: hwnd, btn_pin, btn_auto, btn_exit, btn_night, btn_profile_add,
                    edit_profile_name, btn_save, btn_edit, btn_del, profile_btns, profiles, active_profile: None, monitors: load_monitor_slots_v2(), selected_monitor: None, accent_idx: load_accent_idx(),
                    bar_bright, bar_contrast, bar_night, brush_bg, brush_card, brush_accent, brush_track, pen_border,
                    font_title, font_body, font_pill,
                    brightness: init_b, contrast: init_c, night_on: init_night_on, night_strength: init_night_str,
                    autostart_on: query_autostart(), pinned: init_pin, dragging_bar: None,
                    last_sun_pt: POINT { x: 0, y: 0 }, leave_ticks: 0, alpha: POPUP_ALPHA_TARGET, fade_dir: 0, pending_vcp: None });
                let state_ptr = Box::into_raw(state);
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, state_ptr as isize);
                for b in [bar_bright, bar_contrast, bar_night] { let _ = SetWindowLongPtrW(b, GWLP_USERDATA, state_ptr as isize); }
                sync_add_profile_button(&*state_ptr);
                LRESULT(0)
            }
            0x0020 => {
                let _ = SetCursor(LoadCursorW(None, IDC_ARROW).unwrap_or_default());
                LRESULT(1)
            }
            WM_CTLCOLOREDIT => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppUi;
                if !ptr.is_null() {
                    let ui = &*ptr;
                    let hdc = HDC(wparam.0 as *mut c_void);
                    SetBkMode(hdc, TRANSPARENT);
                    SetTextColor(hdc, COLORREF(COL_TEXT));
                    return LRESULT(ui.brush_card.0 as isize);
                }
                DefWindowProcW(hwnd, msg, wparam, lparam)
            }
            WM_SIZE => {
                let mut client = RECT::default();
                if GetClientRect(hwnd, &mut client).is_ok() {
                    let rgn = CreateRoundRectRgn(0, 0, (client.right - client.left).max(1), (client.bottom - client.top).max(1), CORNER_R, CORNER_R);
                    let _ = SetWindowRgn(hwnd, rgn, BOOL(1));
                }
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppUi;
                if !ptr.is_null() { apply_layout_to_children(hwnd, &*ptr); }
                let _ = InvalidateRect(hwnd, None, BOOL(0));
                LRESULT(0)
            }
            WM_ERASEBKGND => { LRESULT(1) }
            WM_PAINT => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppUi;
                if ptr.is_null() { return DefWindowProcW(hwnd, msg, wparam, lparam); }
                let ui = &mut *ptr;
                let mut ps = PAINTSTRUCT::default();
                let hdc = BeginPaint(hwnd, &mut ps);
                let mut rc = RECT::default();
                let _ = GetClientRect(hwnd, &mut rc);
                let lay = compute_layout(rc.right - rc.left, rc.bottom - rc.top);
                let _ = FillRect(hdc, &rc, ui.brush_bg);
                let _ = SetBkMode(hdc, TRANSPARENT);
                let _ = SetTextColor(hdc, COLORREF(COL_TEXT));
                let old_font = SelectObject(hdc, HGDIOBJ(ui.font_title.0));
                let mut title_u16: Vec<u16> = "Display Control".encode_utf16().collect();
                let mut t_rect = lay.title_rect;
                if t_rect.right <= t_rect.left {
                    t_rect = RECT { left: 18, top: 12, right: (rc.right - 180).max(120), bottom: 38 };
                }
                let _ = DrawTextW(hdc, &mut title_u16, &mut t_rect, DT_LEFT | DT_VCENTER | DT_SINGLELINE);
                let _ = SelectObject(hdc, old_font);
                let _ = EndPaint(hwnd, &ps);
                LRESULT(0)
            }
            WM_DRAWITEM => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppUi;
                if !ptr.is_null() {
                    let ui = &mut *ptr; let dis = &*(lparam.0 as *const DRAWITEMSTRUCT);
                    let hdc = dis.hDC;
                    let rc = dis.rcItem;
                    let pressed = (dis.itemState.0 & ODS_SELECTED.0) != 0;
                    let id = dis.CtlID as isize;

                    let is_pill = (ID_PROFILE_BASE..(ID_PROFILE_BASE + MAX_PROFILE_PILLS as isize)).contains(&id);
                    let pill_idx = (id - ID_PROFILE_BASE) as usize;
                    let pill_active = is_pill && ui.profiles.get(pill_idx).and_then(|p| ui.active_profile.as_deref().map(|a| a.eq_ignore_ascii_case(&p.name))).unwrap_or(false);

                    let active = (id == ID_BTN_PIN && ui.pinned)
                        || (id == ID_BTN_AUTO && ui.autostart_on)
                        || (id == ID_BTN_NIGHT_TOGGLE && ui.night_on)
                        || pill_active;

                    let brush = if active { ui.brush_accent } else if pressed { ui.brush_track } else { ui.brush_card };
                    let radius = if id == ID_BTN_NIGHT_TOGGLE { 16 } else { 11 };

                    let _ = FillRect(hdc, &rc, ui.brush_bg);
                    let _ = SelectObject(hdc, ui.pen_border);
                    let _ = SelectObject(hdc, brush);
                    let _ = RoundRect(hdc, rc.left, rc.top, rc.right, rc.bottom, radius, radius);

                    let (txt, color, font) = if id == ID_BTN_PIN {
                        ("Pin", if active { COL_BG } else { COL_TEXT }, ui.font_body)
                    } else if id == ID_BTN_ACCENT {
                            ui.accent_idx = (ui.accent_idx + 1) % 4;
                            save_accent_idx(ui.accent_idx);
                            refresh_profile_buttons(ui);
                            let _ = InvalidateRect(hwnd, None, BOOL(0));
                            return LRESULT(0);
                        } else if id == ID_BTN_MON_MODE {
                            let count = ui.monitors.len();
                            ui.selected_monitor = match ui.selected_monitor {
                                None if count > 0 => Some(0),
                                Some(i) if i + 1 < count => Some(i + 1),
                                _ => None,
                            };
                            if let Some(idx) = ui.selected_monitor {
                                if let Some(m) = ui.monitors.get(idx) {
                                    ui.brightness = m.brightness;
                                    ui.contrast = m.contrast;
                                    ui.night_on = m.night_on;
                                    ui.night_strength = m.night_strength;
                                }
                            }
                            let _ = InvalidateRect(hwnd, None, BOOL(0));
                            return LRESULT(0);
                        } else if id == ID_BTN_AUTO {
                        ("Auto", if active { COL_BG } else { COL_MUTED }, ui.font_body)
                    } else if id == ID_BTN_EXIT {
                        ("Salir", COL_TEXT, ui.font_body)
                    } else if id == ID_BTN_PROFILE_ADD {
                        ("+ Nuevo", if ui.profiles.len() >= MAX_PROFILE_PILLS { COL_MUTED } else { COL_TEXT }, ui.font_pill)
                    } else if id == ID_BTN_PROFILE_SAVE {
                        ("Guardar", COL_TEXT, ui.font_pill)
                    } else if id == ID_BTN_PROFILE_EDIT {
                        ("Editar", COL_TEXT, ui.font_pill)
                    } else if id == ID_BTN_PROFILE_DEL {
                        ("Borrar", COL_MUTED, ui.font_pill)
                    } else if is_pill {
                        let name = ui.profiles.get(pill_idx).map(|p| p.name.as_str()).unwrap_or("");
                        (name, if active { COL_BG } else { COL_TEXT }, ui.font_pill)
                    } else {
                        (if ui.night_on { "Night Shift · ON" } else { "Night Shift · OFF" }, if active { COL_BG } else { COL_TEXT }, ui.font_body)
                    };

                    let old_f = SelectObject(hdc, font);
                    draw_text_aligned(hdc, txt, rc, color, 0);
                    let _ = SelectObject(hdc, old_f);
                    return LRESULT(1);
                }
                LRESULT(0)
            }
            WM_TIMER => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppUi;
                if wparam.0 == TIMER_DDC_DEBOUNCE {
                    let _ = KillTimer(hwnd, TIMER_DDC_DEBOUNCE);
                    if !ptr.is_null() {
                        if let Some((code, val)) = (*ptr).pending_vcp.take() {
                            let target = (*ptr).selected_monitor; let any_ddc = DDC_LAST_OK.load(Ordering::Acquire); std::thread::spawn(move || { let ok = apply_vcp_target(target, code, val, any_ddc); DDC_LAST_OK.store(ok, Ordering::Release); });
                            let ui = &*ptr;
                            set_gamma_soft(ui.night_on, ui.night_strength, ui.brightness, ui.contrast);
                        }
                    }
                } else if wparam.0 == TIMER_HOVER_LEAVE && !ptr.is_null() {
                    let ui = &mut *ptr; if !IsWindowVisible(hwnd).as_bool() || ui.pinned || ui.dragging_bar.is_some() { ui.leave_ticks = 0; return LRESULT(0); }
                    if is_cursor_on_popup_or_sun(hwnd, ui.last_sun_pt) {
                        ui.leave_ticks = 0;
                    } else {
                        ui.leave_ticks = ui.leave_ticks.saturating_add(1);
                        if ui.leave_ticks >= 1 {
                            ui.leave_ticks = 0;
                            let _ = KillTimer(hwnd, TIMER_HOVER_LEAVE);
                            start_fade(hwnd, ui, -1);
                        }
                    }
                } else if wparam.0 == TIMER_FADE && !ptr.is_null() {
                    let ui = &mut *ptr; if ui.fade_dir > 0 {
                        let next = (ui.alpha as i32 + 52).min(POPUP_ALPHA_TARGET as i32) as u8;
                        ui.alpha = next;
                        let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), ui.alpha, LAYERED_WINDOW_ATTRIBUTES_FLAGS(LWA_ALPHA.0));
                        if ui.alpha >= POPUP_ALPHA_TARGET {
                            ui.fade_dir = 0;
                            let _ = KillTimer(hwnd, TIMER_FADE);
                        }
                    } else if ui.fade_dir < 0 {
                        if ui.dragging_bar.is_some() || is_cursor_on_popup_or_sun(hwnd, ui.last_sun_pt) {
                            start_fade(hwnd, ui, 1);
                        } else {
                            let next = (ui.alpha as i32 - 48).max(0) as u8;
                            ui.alpha = next;
                            let _ = SetLayeredWindowAttributes(hwnd, COLORREF(0), ui.alpha, LAYERED_WINDOW_ATTRIBUTES_FLAGS(LWA_ALPHA.0));
                            if ui.alpha == 0 {
                                ui.fade_dir = 0;
                                let _ = KillTimer(hwnd, TIMER_FADE);
                                let _ = ShowWindow(hwnd, SW_HIDE);
                            }
                        }
                    } else {
                        let _ = KillTimer(hwnd, TIMER_FADE);
                    }
                }
                LRESULT(0)
            }
            WM_COMMAND => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppUi;
                let id = (wparam.0 & 0xFFFF) as isize;
                if id == ID_BTN_EXIT {
                    if !ptr.is_null() { save_state_reg(&*ptr); }
                    set_gamma(false, 0);
                    PostQuitMessage(0);
                    return LRESULT(0);
                }
                if !ptr.is_null() {
                    let ui = &mut *ptr; if id == ID_BTN_PIN {
                        ui.pinned = !ui.pinned;
                        save_state_reg(ui);
                        let _ = InvalidateRect(ui.btn_pin, None, BOOL(0));
                    } else if id == ID_BTN_ACCENT {
                            ui.accent_idx = (ui.accent_idx + 1) % 4;
                            save_accent_idx(ui.accent_idx);
                            refresh_profile_buttons(ui);
                            let _ = InvalidateRect(hwnd, None, BOOL(0));
                            return LRESULT(0);
                        } else if id == ID_BTN_MON_MODE {
                            let count = ui.monitors.len();
                            ui.selected_monitor = match ui.selected_monitor {
                                None if count > 0 => Some(0),
                                Some(i) if i + 1 < count => Some(i + 1),
                                _ => None,
                            };
                            if let Some(idx) = ui.selected_monitor {
                                if let Some(m) = ui.monitors.get(idx) {
                                    ui.brightness = m.brightness;
                                    ui.contrast = m.contrast;
                                    ui.night_on = m.night_on;
                                    ui.night_strength = m.night_strength;
                                }
                            }
                            let _ = InvalidateRect(hwnd, None, BOOL(0));
                            return LRESULT(0);
                        } else if id == ID_BTN_AUTO {
                        let next = !ui.autostart_on;
                        if set_autostart(next).is_ok() { ui.autostart_on = next; let _ = InvalidateRect(ui.btn_auto, None, BOOL(0)); }
                    } else if id == ID_BTN_NIGHT_TOGGLE {
                        ui.night_on = !ui.night_on;
                        ui.active_profile = None;
                        set_gamma_soft(ui.night_on, ui.night_strength, ui.brightness, ui.contrast);
                        save_state_reg(ui);
                        refresh_profile_buttons(ui);
                        let _ = InvalidateRect(ui.btn_night, None, BOOL(0));
                        let _ = InvalidateRect(ui.bar_night, None, BOOL(0));
                    } else if id == ID_BTN_PROFILE_ADD {
                        if ui.profiles.len() >= MAX_PROFILE_PILLS {
                            sync_add_profile_button(ui);
                            return LRESULT(0);
                        }
                        let w_empty = to_wide("");
                        let _ = SetWindowTextW(ui.edit_profile_name, PCWSTR(w_empty.as_ptr()));
                        ui.active_profile = None;
                        refresh_profile_buttons(ui);
                    } else if id == ID_BTN_PROFILE_SAVE {
                        let mut buf = [0u16; 96];
                        let n = GetWindowTextW(ui.edit_profile_name, &mut buf) as usize;
                        let name = String::from_utf16_lossy(&buf[..n.min(buf.len())]).trim().to_string();
                        if !name.is_empty() {
                            let exists = ui.profiles.iter().any(|p| p.name.eq_ignore_ascii_case(&name));
                            if !exists && ui.profiles.len() >= MAX_PROFILE_PILLS {
                                sync_add_profile_button(ui);
                            } else {
                                let prof = DisplayProfile {
                                    name,
                                    brightness: ui.brightness,
                                    contrast: ui.contrast,
                                    night_on: ui.night_on,
                                    night_strength: ui.night_strength };
                                upsert_profile(&mut ui.profiles, prof.clone());
                                apply_profile_to_ui(ui, &prof);
                            }
                        }
                    } else if id == ID_BTN_PROFILE_EDIT {
                        if let Some(active_name) = ui.active_profile.clone() {
                            let w_name = to_wide(&active_name);
                            let _ = SetWindowTextW(ui.edit_profile_name, PCWSTR(w_name.as_ptr()));
                        }
                    } else if id == ID_BTN_PROFILE_DEL {
                        let mut buf = [0u16; 96];
                        let n = GetWindowTextW(ui.edit_profile_name, &mut buf) as usize;
                        let typed = String::from_utf16_lossy(&buf[..n.min(buf.len())]).trim().to_string();
                        let target = if !typed.is_empty() { Some(typed) } else { ui.active_profile.clone() };
                        if let Some(name) = target {
                            delete_profile_by_name(&mut ui.profiles, &name);
                            if ui.active_profile.as_deref() == Some(name.as_str()) { ui.active_profile = None; }
                            let w_empty = to_wide("");
                            let _ = SetWindowTextW(ui.edit_profile_name, PCWSTR(w_empty.as_ptr()));
                            refresh_profile_buttons(ui);
                        }
                    } else if (ID_PROFILE_BASE..(ID_PROFILE_BASE + MAX_PROFILE_PILLS as isize)).contains(&id) {
                        let idx = (id - ID_PROFILE_BASE) as usize;
                        if let Some(p) = ui.profiles.get(idx).cloned() {
                            let w_name = to_wide(&p.name);
                            let _ = SetWindowTextW(ui.edit_profile_name, PCWSTR(w_name.as_ptr()));
                            apply_profile_to_ui(ui, &p);
                        }
                    }
                }
                LRESULT(0)
            }
            WM_TRAYICON => {
                let event = (lparam.0 & 0xFFFF) as u32;
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppUi;
                match event {
                    WM_MOUSEMOVE => {
                        if !ptr.is_null() {
                            let ui = &mut *ptr; let mut pt = POINT::default();
                            let _ = GetCursorPos(&mut pt);
                            ui.last_sun_pt = pt;
                            ui.leave_ticks = 0;
                            let _ = SetTimer(hwnd, TIMER_HOVER_LEAVE, 120, None);
                            if !IsWindowVisible(hwnd).as_bool() || ui.fade_dir < 0 {
                                show_docked_popup(hwnd, false, pt);
                            }
                        }
                    }
                    WM_LBUTTONUP => {
                        if !ptr.is_null() {
                            let ui = &mut *ptr; let mut pt = POINT::default();
                            let _ = GetCursorPos(&mut pt);
                            ui.last_sun_pt = pt;
                            if IsWindowVisible(hwnd).as_bool() && ui.pinned {
                                ui.pinned = false;
                                start_fade(hwnd, ui, -1);
                            } else {
                                ui.pinned = true;
                                show_docked_popup(hwnd, true, pt);
                            }
                            save_state_reg(ui);
                            let _ = InvalidateRect(ui.btn_pin, None, BOOL(0));
                        }
                    }
                    WM_RBUTTONUP => {
                        // Sin menú contextual por solicitud
                    }
                    _ => {}
                }
                LRESULT(0)
            }
            WM_CLOSE => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppUi;
                if !ptr.is_null() {
                    start_fade(hwnd, &mut *ptr, -1);
                } else {
                    let _ = ShowWindow(hwnd, SW_HIDE);
                }
                LRESULT(0)
            }
            WM_DESTROY => {
                let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut AppUi;
                if !ptr.is_null() { save_state_reg(&*ptr); }
                set_gamma(false, 0);
                let mut nid = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: TRAY_UID, uFlags: NIF_ICON | NIF_MESSAGE, uCallbackMessage: WM_TRAYICON, hIcon: HICON::default(), szTip: [0u16; 128], ..zeroed() };
                let _ = Shell_NotifyIconW(NIM_DELETE, &mut nid);
                if !ptr.is_null() {
                    let ui = &*ptr;
                    for b in [ui.brush_bg, ui.brush_card, ui.brush_accent, ui.brush_track] { let _ = DeleteObject(b); }
                    let _ = DeleteObject(ui.pen_border);
                    for f in [ui.font_title, ui.font_body, ui.font_pill] { let _ = DeleteObject(f); }
                    drop(Box::from_raw(ptr));
                }
                PostQuitMessage(0);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam) }
    }
}

fn main() {
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hmod: HMODULE = GetModuleHandleW(None).unwrap_or_default();
        let hinst: HINSTANCE = hmod.into();
        let cls_name = w!("TrayDisplayControlWnd");
        let wc = WNDCLASSW { lpfnWndProc: Some(wnd_proc), hInstance: hinst, hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(), lpszClassName: cls_name, ..zeroed() };
        RegisterClassW(&wc);

        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_LAYERED, cls_name, w!("Display Control"), WS_POPUP, CW_USEDEFAULT, CW_USEDEFAULT, POPUP_W, POPUP_H, None, None, hmod, Some(null_mut())).expect("CreateWindowExW");

        let hicon = create_sun_hicon();
        let mut nid = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: hwnd, uID: TRAY_UID, uFlags: NIF_ICON | NIF_MESSAGE, uCallbackMessage: WM_TRAYICON, hIcon: hicon, szTip: [0u16; 128], ..zeroed() };
        let _ = Shell_NotifyIconW(NIM_ADD, &mut nid);

        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).into() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        let _ = DestroyWindow(hwnd);
    }
}


