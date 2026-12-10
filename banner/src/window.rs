//! The banner window: a click-through popup owned by PL/SQL Developer's main window, shaped as
//! a thin line along the window's top edge with a label on the title bar, in the colour of the
//! connection's environment.
//!
//! - Owned, not a child: the IDE's own layout never sees it, it stays just above the main
//!   window in the Z order (so other applications cover both), and Windows hides it with the
//!   main window when that is minimised.
//! - `WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE`: every click goes to what is under
//!   it, and it never takes the focus.
//! - It follows the main window through a WinEvent hook on this thread (move, resize, show,
//!   hide); a one-second timer re-reads the connection and the settings file, and repairs
//!   anything an event missed (for instance the IDE re-creating its main window).
//!
//! Everything runs on the IDE's main thread: the plug-in calls, the hook and the timer.
//! All entry points go through [`guard`], so a panic never unwinds into PL/SQL Developer.

use crate::{label_span, Banner, Settings, SETTINGS_FILE};
use plsqldev_core::{config, ide};
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::time::SystemTime;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Dwm::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::System::Threading::*;
use windows_sys::Win32::UI::Accessibility::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const CLASS: &str = "PlsqlDevConnectionBanner";
const WM_REFRESH: u32 = WM_APP + 1;
const POLL_MS: u32 = 1000;
/// The connection list is walked at most this far when looking up the main connection.
const MAX_CONNECTIONS: i32 = 500;

// WinEvent numbers and ids (plain numbers, to stay clear of integer-type differences).
const EVENT_SHOW: u32 = 0x8002;
const EVENT_HIDE: u32 = 0x8003;
const EVENT_LOCATION: u32 = 0x800B;
const OBJECT_WINDOW: i32 = 0;

/// Position and shape of the banner on screen.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct Geometry {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    line: i32,
    label_x: i32,
    label_width: i32,
}

struct State {
    active: bool,
    hwnd: HWND,
    /// The IDE main window the banner is owned by.
    owner: HWND,
    hook: HWINEVENTHOOK,
    timer: usize,
    font: HFONT,
    font_dpi: i32,
    settings: Settings,
    settings_stamp: Option<SystemTime>,
    settings_read: bool,
    /// What to show; its text is empty when there is no connection, or none to show a banner for.
    banner: Banner,
    /// Width of the banner text in `font`, and what it was measured for.
    text_width: i32,
    measured: (String, i32),
    geometry: Geometry,
    shown: bool,
}

thread_local! {
    static STATE: RefCell<State> = RefCell::new(State {
        active: false,
        hwnd: null_mut(),
        owner: null_mut(),
        hook: null_mut(),
        timer: 0,
        font: null_mut(),
        font_dpi: 0,
        settings: Settings::default(),
        settings_stamp: None,
        settings_read: false,
        banner: Banner { text: String::new(), color: 0, text_color: 0 },
        text_width: 0,
        measured: (String::new(), 0),
        geometry: Geometry::default(),
        shown: false,
    });
}

/// Run `f`, swallowing a panic: one unwinding into PL/SQL Developer would end it.
pub fn guard(f: fn()) {
    let _ = std::panic::catch_unwind(f);
}

/// Run `f` on the state unless it is in use further up the stack (a window message arriving
/// in the middle of an update); the next timer tick makes up for a skipped call.
fn with_state(f: impl FnOnce(&mut State)) {
    let _ = STATE.try_with(|cell| {
        if let Ok(mut st) = cell.try_borrow_mut() {
            f(&mut st);
        }
    });
}

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// 0xRRGGBB as a GDI colour.
fn colorref(rgb: u32) -> COLORREF {
    ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF)
}

unsafe fn module() -> HINSTANCE {
    let mut h: HMODULE = null_mut();
    GetModuleHandleExW(
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        wndproc as *const u16,
        &mut h,
    );
    h
}

/// Start watching: called when the IDE is ready, and when the plug-in is switched on.
pub fn start() {
    with_state(|st| unsafe {
        if !st.active {
            st.active = true;
            st.timer = SetTimer(null_mut(), 0, POLL_MS, Some(timer_proc));
            st.hook = SetWinEventHook(
                EVENT_SHOW,
                EVENT_LOCATION,
                null_mut(),
                Some(event_proc),
                GetCurrentProcessId(),
                GetCurrentThreadId(),
                WINEVENT_OUTOFCONTEXT,
            );
        }
        refresh(st);
    });
}

/// Stop and remove everything: called when the plug-in is switched off or unloaded. After this
/// nothing of the DLL is left registered with Windows.
pub fn stop() {
    with_state(|st| unsafe {
        st.active = false;
        if st.timer != 0 {
            KillTimer(null_mut(), st.timer);
            st.timer = 0;
        }
        if !st.hook.is_null() {
            UnhookWinEvent(st.hook);
            st.hook = null_mut();
        }
        destroy_window(st);
        if !st.font.is_null() {
            DeleteObject(st.font);
            st.font = null_mut();
            st.font_dpi = 0;
        }
        UnregisterClassW(w(CLASS).as_ptr(), module());
        st.banner = Banner::default();
    });
}

/// The IDE said a connection or the active window changed. The banner is brought up to date
/// now, and once more when the IDE is back in its message loop, in case it told us early.
pub fn connection_changed() {
    with_state(|st| unsafe {
        if !st.active {
            return;
        }
        refresh(st);
        if !st.hwnd.is_null() {
            PostMessageW(st.hwnd, WM_REFRESH, 0, 0);
        }
    });
}

unsafe fn destroy_window(st: &mut State) {
    if !st.hwnd.is_null() {
        let hwnd = st.hwnd;
        st.hwnd = null_mut();
        if IsWindow(hwnd) != 0 {
            DestroyWindow(hwnd);
        }
    }
    st.owner = null_mut();
    st.shown = false;
    st.geometry = Geometry::default();
}

/// Make sure the banner window exists and is owned by the IDE's current main window.
unsafe fn ensure_window(st: &mut State) -> bool {
    let main = ide::main_window() as HWND;
    if main.is_null() || IsWindow(main) == 0 {
        destroy_window(st);
        return false;
    }
    if !st.hwnd.is_null() && IsWindow(st.hwnd) != 0 && st.owner == main {
        return true;
    }
    // None yet, or Windows destroyed it along with a main window the IDE replaced.
    destroy_window(st);
    let inst = module();
    let class = w(CLASS);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: inst,
        hIcon: null_mut(),
        hCursor: null_mut(),
        hbrBackground: null_mut(),
        lpszMenuName: null(),
        lpszClassName: class.as_ptr(),
        hIconSm: null_mut(),
    };
    RegisterClassExW(&wc); // fails harmlessly when already registered
    let hwnd = CreateWindowExW(
        WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW,
        class.as_ptr(),
        null(),
        WS_POPUP,
        0,
        0,
        0,
        0,
        main,
        null_mut(),
        inst,
        null(),
    );
    if hwnd.is_null() {
        return false;
    }
    SetLayeredWindowAttributes(hwnd, 0, 255, LWA_ALPHA);
    st.hwnd = hwnd;
    st.owner = main;
    true
}

/// Re-read the settings file when it changed (or appeared, or went away).
fn load_settings(st: &mut State) {
    let stamp = std::fs::metadata(config::dir().join(SETTINGS_FILE)).and_then(|m| m.modified()).ok();
    if !st.settings_read || stamp != st.settings_stamp {
        st.settings = Settings::load();
        st.settings_stamp = stamp;
        st.settings_read = true;
        st.geometry = Geometry::default(); // colours or placement may differ: lay out and paint again
    }
}

/// The connection the next statement would use: the active window's, else the main one.
fn connection_in_use() -> Option<ide::Connection> {
    if let Some(c) = ide::window_connection() {
        return Some(c);
    }
    let mut main = ide::main_connection()?;
    // The main-connection call does not say SYSDBA or not; the connection list does.
    for ix in 0..MAX_CONNECTIONS {
        match ide::connection(ix) {
            Some(c) if c.user.eq_ignore_ascii_case(&main.user) && c.database.eq_ignore_ascii_case(&main.database) => {
                main.connect_as = c.connect_as;
                break;
            }
            Some(_) => {}
            None => break,
        }
    }
    Some(main)
}

/// Bring text, visibility and position up to date.
unsafe fn refresh(st: &mut State) {
    if !st.active {
        return;
    }
    load_settings(st);
    let banner = connection_in_use()
        .and_then(|c| st.settings.banner(&c.user, &c.database, &c.connect_as))
        .unwrap_or_default();
    if banner != st.banner {
        st.banner = banner;
        st.geometry = Geometry::default();
    }
    place(st);
}

unsafe fn hide(st: &mut State) {
    if st.shown && !st.hwnd.is_null() {
        ShowWindow(st.hwnd, SW_HIDE);
    }
    st.shown = false;
}

/// The part of the main window that is visible on screen: without the invisible resize
/// borders, and without what a maximised window pushes off its monitor.
unsafe fn visible_bounds(main: HWND) -> Option<RECT> {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if GetWindowRect(main, &mut r) == 0 {
        return None;
    }
    let mut frame = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let ok = DwmGetWindowAttribute(
        main,
        DWMWA_EXTENDED_FRAME_BOUNDS as u32,
        (&mut frame as *mut RECT).cast(),
        std::mem::size_of::<RECT>() as u32,
    ) == 0;
    // Only trusted when it lies inside the window rectangle; in a process that Windows scales,
    // the two are in different units.
    if ok
        && frame.right > frame.left
        && frame.bottom > frame.top
        && frame.left >= r.left
        && frame.top >= r.top
        && frame.right <= r.right
        && frame.bottom <= r.bottom
    {
        r = frame;
    }
    if IsZoomed(main) != 0 {
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
            r.left = r.left.max(mi.rcMonitor.left);
            r.top = r.top.max(mi.rcMonitor.top);
            r.right = r.right.min(mi.rcMonitor.right);
            r.bottom = r.bottom.min(mi.rcMonitor.bottom);
        }
    }
    (r.right > r.left && r.bottom > r.top).then_some(r)
}

unsafe fn ensure_font(st: &mut State, dpi: i32) {
    if !st.font.is_null() && st.font_dpi == dpi {
        return;
    }
    if !st.font.is_null() {
        DeleteObject(st.font);
    }
    st.font = CreateFontW(
        -(13 * dpi / 96),
        0,
        0,
        0,
        FW_BOLD as i32,
        0,
        0,
        0,
        DEFAULT_CHARSET as u32,
        0,
        0,
        CLEARTYPE_QUALITY as u32,
        0,
        w("Segoe UI").as_ptr(),
    );
    st.font_dpi = dpi;
    st.measured = (String::new(), 0);
}

unsafe fn measure(st: &mut State, dpi: i32) {
    if st.measured.0 == st.banner.text && st.measured.1 == dpi {
        return;
    }
    let text: Vec<u16> = st.banner.text.encode_utf16().collect();
    let dc = GetDC(null_mut());
    let old = SelectObject(dc, st.font);
    let mut size = SIZE { cx: 0, cy: 0 };
    GetTextExtentPoint32W(dc, text.as_ptr(), text.len() as i32, &mut size);
    SelectObject(dc, old);
    ReleaseDC(null_mut(), dc);
    st.text_width = size.cx;
    st.measured = (st.banner.text.clone(), dpi);
}

/// Show the banner over the main window's title bar, or hide it when there is nothing to say
/// or no visible main window.
unsafe fn place(st: &mut State) {
    if !st.active {
        return;
    }
    if !ensure_window(st) {
        return;
    }
    let main = st.owner;
    if st.banner.text.is_empty() || IsWindowVisible(main) == 0 || IsIconic(main) != 0 {
        hide(st);
        return;
    }
    let Some(bounds) = visible_bounds(main) else {
        hide(st);
        return;
    };
    let dpi = (GetDpiForWindow(main) as i32).max(96);
    let scale = |v: i32| v * dpi / 96;
    ensure_font(st, dpi);
    measure(st, dpi);
    let width = bounds.right - bounds.left;
    let title_bar = GetSystemMetricsForDpi(SM_CYCAPTION, dpi as u32)
        + GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi as u32)
        + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi as u32);
    let height = if st.settings.height > 0 { scale(st.settings.height) } else { title_bar }
        .clamp(scale(14), (bounds.bottom - bounds.top).max(scale(14)));
    // Three caption buttons stay clear of a right-aligned label.
    let reserve = 3 * GetSystemMetricsForDpi(SM_CXSIZE, dpi as u32) + scale(24);
    let (label_x, label_width) = label_span(width, st.text_width, scale(14), st.settings.align, reserve);
    let geometry =
        Geometry { x: bounds.left, y: bounds.top, width, height, line: scale(3).max(2), label_x, label_width };
    if st.shown && geometry == st.geometry {
        return;
    }
    let hwnd = st.hwnd;
    // The shape: the line across, plus the label.
    let region = CreateRectRgn(0, 0, geometry.width, geometry.line);
    let label = CreateRectRgn(label_x, 0, label_x + label_width, height);
    CombineRgn(region, region, label, RGN_OR);
    DeleteObject(label);
    SetWindowRgn(hwnd, region, 0); // the window owns the region from here
    SetWindowPos(
        hwnd,
        null_mut(),
        geometry.x,
        geometry.y,
        geometry.width,
        geometry.height,
        SWP_NOACTIVATE | SWP_NOZORDER | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
    );
    InvalidateRect(hwnd, null(), 0);
    st.geometry = geometry;
    st.shown = true;
}

unsafe fn paint(hwnd: HWND, st: &State) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(hwnd, &mut ps);
    let mut client = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    GetClientRect(hwnd, &mut client);
    let brush = CreateSolidBrush(colorref(st.banner.color));
    FillRect(dc, &client, brush);
    DeleteObject(brush);
    if !st.font.is_null() && !st.banner.text.is_empty() {
        let old = SelectObject(dc, st.font);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, colorref(st.banner.text_color));
        let mut label = RECT {
            left: st.geometry.label_x,
            top: 0,
            right: st.geometry.label_x + st.geometry.label_width,
            bottom: client.bottom,
        };
        let text: Vec<u16> = st.banner.text.encode_utf16().collect();
        DrawTextW(
            dc,
            text.as_ptr(),
            text.len() as i32,
            &mut label,
            DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
        SelectObject(dc, old);
    }
    EndPaint(hwnd, &ps);
}

unsafe fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut painted = false;
            let _ = STATE.try_with(|cell| {
                if let Ok(st) = cell.try_borrow() {
                    paint(hwnd, &st);
                    painted = true;
                }
            });
            if !painted {
                ValidateRect(hwnd, null());
            }
            0
        }
        WM_ERASEBKGND => 1,
        WM_NCHITTEST => HTTRANSPARENT as LRESULT,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_REFRESH => {
            with_state(|st| refresh(st));
            0
        }
        WM_DESTROY => {
            // Our own DestroyWindow has cleared the handle already; this is Windows destroying
            // the banner with its owner.
            with_state(|st| {
                if st.hwnd == hwnd {
                    st.hwnd = null_mut();
                    st.owner = null_mut();
                    st.shown = false;
                }
            });
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    std::panic::catch_unwind(|| handle(hwnd, msg, wp, lp)).unwrap_or(0)
}

/// Once a second: the connection, the settings file, and the position.
unsafe extern "system" fn timer_proc(_hwnd: HWND, _msg: u32, _id: usize, _time: u32) {
    let _ = std::panic::catch_unwind(|| with_state(|st| refresh(st)));
}

/// The main window moved, changed size, or was shown or hidden.
unsafe extern "system" fn event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    object: i32,
    _child: i32,
    _thread: u32,
    _time: u32,
) {
    if object != OBJECT_WINDOW || !matches!(event, EVENT_SHOW | EVENT_HIDE | EVENT_LOCATION) {
        return;
    }
    let _ = std::panic::catch_unwind(|| {
        with_state(|st| {
            if !hwnd.is_null() && hwnd == st.owner {
                place(st);
            }
        })
    });
}
