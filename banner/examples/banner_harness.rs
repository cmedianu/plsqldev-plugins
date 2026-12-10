//! Drives the built plug-in DLL without PL/SQL Developer: a plain window stands in for the IDE
//! and hands the DLL made-up connections, then the banner is checked while that window moves,
//! is minimised, restored and maximised. Windows only; it opens a window for a few seconds.
//!
//!   cargo xwin build --release -p banner_plsqldev --example banner_harness
//!   target/x86_64-pc-windows-msvc/release/examples/banner_harness.exe <path to banner_plsqldev.dll> [seconds to pause]
//!
//! It points APPDATA at a temporary folder holding its own banner.ini, so real settings are
//! neither read nor changed. Exit code 0: every check passed.

#[cfg(not(windows))]
fn main() {
    eprintln!("this example runs on Windows only");
}

#[cfg(windows)]
fn main() {
    std::process::exit(harness::run());
}

#[cfg(windows)]
mod harness {
    use std::ffi::{c_char, c_int, c_void};
    use std::ptr::{null, null_mut};
    use std::sync::atomic::{AtomicI32, AtomicIsize, Ordering};
    use windows_sys::Win32::Foundation::*;
    use windows_sys::Win32::Graphics::Gdi::*;
    use windows_sys::Win32::System::LibraryLoader::*;
    use windows_sys::Win32::UI::WindowsAndMessaging::*;

    static MAIN: AtomicIsize = AtomicIsize::new(0);
    /// Index of the active window's connection in CONNECTIONS; -1 = no window.
    static WINDOW: AtomicI32 = AtomicI32::new(0);
    /// Index of the main connection; -1 = logged off.
    static MAIN_CONNECTION: AtomicI32 = AtomicI32::new(0);

    /// user, database, connect as (zero-terminated).
    const CONNECTIONS: [[&str; 3]; 3] =
        [["scott\0", "SALES\0", "Normal\0"], ["hr\0", "SCRATCH\0", "Normal\0"], ["SYS\0", "sales\0", "SYSDBA\0"]];

    extern "C" fn ide_window_handle() -> c_int {
        MAIN.load(Ordering::Relaxed) as c_int
    }
    extern "C" fn ide_connected() -> i32 {
        (MAIN_CONNECTION.load(Ordering::Relaxed) >= 0) as i32
    }
    extern "C" fn ide_connection_info(user: *mut *const c_char, password: *mut *const c_char, db: *mut *const c_char) {
        let c = CONNECTIONS[MAIN_CONNECTION.load(Ordering::Relaxed).max(0) as usize];
        unsafe {
            *user = c[0].as_ptr().cast();
            *password = "\0".as_ptr().cast();
            *db = c[1].as_ptr().cast();
        }
    }
    extern "C" fn ide_connection_info_ex(
        ix: c_int,
        user: *mut *const c_char,
        password: *mut *const c_char,
        db: *mut *const c_char,
        connect_as: *mut *const c_char,
    ) -> i32 {
        let Some(c) = usize::try_from(ix).ok().and_then(|i| CONNECTIONS.get(i)) else { return 0 };
        unsafe {
            *user = c[0].as_ptr().cast();
            *password = "\0".as_ptr().cast();
            *db = c[1].as_ptr().cast();
            *connect_as = c[2].as_ptr().cast();
        }
        1
    }
    extern "C" fn ide_window_connection() -> c_int {
        WINDOW.load(Ordering::Relaxed)
    }

    fn w(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        DefWindowProcW(hwnd, msg, wp, lp)
    }

    /// Run the message loop for `ms` milliseconds (the plug-in's timer and hook need it).
    unsafe fn pump(ms: u32) {
        let end = GetTickCount64() + ms as u64;
        let mut msg: MSG = std::mem::zeroed();
        while GetTickCount64() < end {
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            MsgWaitForMultipleObjects(0, null(), 0, 20, QS_ALLINPUT);
        }
    }
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;

    unsafe fn banner() -> HWND {
        FindWindowW(w("PlsqlDevConnectionBanner").as_ptr(), null())
    }
    unsafe fn rect(hwnd: HWND) -> RECT {
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        GetWindowRect(hwnd, &mut r);
        r
    }
    unsafe fn shown() -> bool {
        let b = banner();
        !b.is_null() && IsWindowVisible(b) != 0
    }

    struct Checks(i32);
    impl Checks {
        fn check(&mut self, what: &str, ok: bool) {
            println!("{} {what}", if ok { "ok  " } else { "FAIL" });
            if !ok {
                self.0 += 1;
            }
        }
    }

    pub fn run() -> i32 {
        let args: Vec<String> = std::env::args().collect();
        let Some(dll) = args.get(1) else {
            eprintln!("usage: banner_harness <path to banner_plsqldev.dll> [seconds to pause while the banner shows]");
            return 2;
        };
        let pause: u32 = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(0);
        let appdata = std::env::temp_dir().join(format!("banner-harness-{}", std::process::id()));
        let settings = appdata.join("plsqldev-plugins");
        std::fs::create_dir_all(&settings).unwrap();
        std::fs::write(settings.join("banner.ini"), "production = Sales, HR\nunlisted = hide\n").unwrap();
        std::env::set_var("APPDATA", &appdata);

        let mut c = Checks(0);
        unsafe {
            let lib = LoadLibraryW(w(dll).as_ptr());
            if lib.is_null() {
                eprintln!("cannot load {dll}");
                return 2;
            }
            let proc = |name: &str| GetProcAddress(lib, format!("{name}\0").as_ptr()).expect(name);
            let call = |name: &str| {
                let f: extern "C" fn() = std::mem::transmute(proc(name));
                f()
            };
            let identify: extern "C" fn(c_int) -> *const c_char = std::mem::transmute(proc("IdentifyPlugIn"));
            let register: extern "C" fn(c_int, *mut c_void) = std::mem::transmute(proc("RegisterCallback"));

            let class = w("BannerHarness");
            let wc = WNDCLASSEXW {
                cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(wndproc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: GetModuleHandleW(null()),
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: GetStockObject(DKGRAY_BRUSH),
                lpszMenuName: null(),
                lpszClassName: class.as_ptr(),
                hIconSm: null_mut(),
            };
            RegisterClassExW(&wc);
            let main = CreateWindowExW(
                0,
                class.as_ptr(),
                w("Banner harness").as_ptr(),
                WS_OVERLAPPEDWINDOW,
                200,
                150,
                900,
                400,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            );
            MAIN.store(main as isize, Ordering::Relaxed);
            ShowWindow(main, SW_SHOWNORMAL);
            SetForegroundWindow(main);
            pump(200);

            identify(1);
            register(11, ide_connected as *mut c_void);
            register(12, ide_connection_info as *mut c_void);
            register(16, ide_window_handle as *mut c_void);
            register(240, ide_connection_info_ex as *mut c_void);
            register(245, ide_window_connection as *mut c_void);

            call("OnActivate");
            pump(200);
            c.check("banner shows for the window connection scott@SALES", shown());
            let (b, m) = (rect(banner()), rect(main));
            println!("     main {},{} {}x{}  banner {},{} {}x{}", m.left, m.top, m.right - m.left, m.bottom - m.top, b.left, b.top, b.right - b.left, b.bottom - b.top);
            c.check("banner sits on the top edge, inside the main window", b.top == m.top && b.left >= m.left && b.right <= m.right && b.bottom - b.top < 80);
            c.check("banner did not take the focus", GetForegroundWindow() != banner());
            let centre = POINT { x: (b.left + b.right) / 2, y: b.top + 1 };
            c.check("clicks go through the banner", WindowFromPoint(centre) != banner());
            println!("     pausing {pause} s");
            pump(pause * 1000);

            SetWindowPos(main, null_mut(), 320, 260, 700, 300, SWP_NOZORDER | SWP_NOACTIVATE);
            pump(300);
            let (b, m) = (rect(banner()), rect(main));
            c.check("banner follows a move and resize", shown() && b.top == m.top && b.left >= m.left && b.right <= m.right);

            WINDOW.store(1, Ordering::Relaxed);
            call("OnWindowChange");
            pump(100);
            c.check("hidden when the active window is on an unlisted database (unlisted=hide)", !shown());

            WINDOW.store(2, Ordering::Relaxed);
            call("OnWindowConnectionChange");
            pump(100);
            c.check("shows for SYS@sales as SYSDBA", shown());

            WINDOW.store(-1, Ordering::Relaxed);
            MAIN_CONNECTION.store(1, Ordering::Relaxed);
            call("OnWindowChange");
            pump(100);
            c.check("no window, main connection unlisted: hidden", !shown());
            MAIN_CONNECTION.store(0, Ordering::Relaxed);
            call("OnConnectionChange");
            pump(100);
            c.check("no window, main connection on SALES: shows", shown());
            MAIN_CONNECTION.store(-1, Ordering::Relaxed);
            pump(1300);
            c.check("logged off without an event: hidden within the poll interval", !shown());
            MAIN_CONNECTION.store(0, Ordering::Relaxed);
            call("OnConnectionChange");
            pump(100);

            ShowWindow(main, SW_MINIMIZE);
            pump(400);
            c.check("hidden while minimised", !shown());
            ShowWindow(main, SW_RESTORE);
            pump(400);
            c.check("back after restore", shown());
            ShowWindow(main, SW_MAXIMIZE);
            pump(400);
            let b = rect(banner());
            let mut mi: MONITORINFO = std::mem::zeroed();
            mi.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            GetMonitorInfoW(MonitorFromWindow(main, MONITOR_DEFAULTTONEAREST), &mut mi);
            println!("     maximised: banner {},{} {}x{}", b.left, b.top, b.right - b.left, b.bottom - b.top);
            c.check("maximised: banner on the monitor's top edge", shown() && b.top == mi.rcMonitor.top && b.left >= mi.rcMonitor.left && b.right <= mi.rcMonitor.right);
            ShowWindow(main, SW_RESTORE);
            pump(300);

            std::fs::write(settings.join("banner.ini"), "production = HR\nunlisted = hide\n").unwrap();
            pump(1300);
            c.check("settings change picked up: SALES no longer production", !shown());
            std::fs::write(settings.join("banner.ini"), "production = HR\n").unwrap();
            pump(1300);
            c.check("settings change picked up: unlisted databases get a banner by default", shown());
            WINDOW.store(1, Ordering::Relaxed);
            std::fs::write(settings.join("banner.ini"), "production = HR\ndevelopment = SCR*\n").unwrap();
            call("OnWindowChange");
            pump(1300);
            c.check("development window shows a banner", shown());
            println!("     pausing {pause} s");
            pump(pause * 1000);
            MAIN_CONNECTION.store(-1, Ordering::Relaxed);
            WINDOW.store(-1, Ordering::Relaxed);
            call("OnConnectionChange");
            pump(100);
            c.check("logged off, no window: hidden", !shown());
            MAIN_CONNECTION.store(0, Ordering::Relaxed);
            WINDOW.store(0, Ordering::Relaxed);
            call("OnConnectionChange");
            pump(100);

            call("OnDeactivate");
            pump(100);
            c.check("switched off: banner window gone", banner().is_null());
            call("OnActivate");
            pump(100);
            c.check("switched on again: banner back", shown());
            call("OnDestroy");
            pump(100);
            c.check("unload: banner window gone", banner().is_null());
            FreeLibrary(lib);
            DestroyWindow(main);
            pump(100);
        }
        let _ = std::fs::remove_dir_all(&appdata);
        println!("{}", if c.0 == 0 { "all checks passed".to_string() } else { format!("{} check(s) failed", c.0) });
        (c.0 != 0) as i32
    }
}
