//! The Connect dialog: search box, a table with one row per logon (proxy logons marked in their
//! own column), connect-as, and Refresh (or Refresh database / Refresh all for a slow store).
//!
//! A plain Win32 window run modally over the IDE (owner disabled, own message loop).
//! The accounts come from the disk cache (config::Cache); a refresh re-reads the secret store on a
//! worker thread, posting progress lines and the result back as messages. Passwords are read
//! only on connect, also on a worker thread; the IDE call itself happens on this (the IDE's
//! main) thread.
//!
//! Click selects a row and sets Connect as (SYSDBA for SYS). Double-click connects right away
//! with that default; Enter and the Connect button use what Connect as shows.

use crate::config::{age, now, Cache};
use crate::ide;
use crate::naming::{default_connect_as, logon_user, matches, ConnectAs};
use crate::rows::{merge_db, rows_of, Row, COLUMNS};
use crate::store::{Account, Secret, Store};
use crate::Plugin;
use std::ptr::null_mut;
use std::sync::Arc;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::LibraryLoader::*;
use windows_sys::Win32::UI::Controls::*;
use windows_sys::Win32::UI::HiDpi::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;


/// Static control style (in windows-sys it sits behind an unrelated feature).
const SS_NOPREFIX: u32 = 0x80;

const ID_OK: u16 = 1;
const ID_CANCEL: u16 = 2;
const ID_SEARCH: u16 = 100;
const ID_LIST: u16 = 101;
const ID_AS: u16 = 103;
const ID_REFRESH_DB: u16 = 104;
const ID_REFRESH_ALL: u16 = 105;

const WM_LIST_LOADED: u32 = WM_APP + 1;
const WM_SECRET_READ: u32 = WM_APP + 2;
const WM_PROGRESS: u32 = WM_APP + 3;

/// Result of a refresh: the database it was limited to (None = all), and the accounts.
type Loaded = (Option<String>, Result<Vec<Account>, String>);

fn w(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// After a caught panic: make sure the IDE's main window takes input again (the dialog disables
/// it while open).
pub fn recover() {
    let owner = ide::main_window() as HWND;
    if !owner.is_null() {
        unsafe { EnableWindow(owner, 1) };
    }
}

pub fn message(caption: &str, text: &str) {
    let owner = ide::main_window() as HWND;
    unsafe { MessageBoxW(owner, w(text).as_ptr(), w(caption).as_ptr(), MB_OK | MB_ICONWARNING) };
}

struct Pending {
    account: Account,
    proxy: Option<String>,
    connect_as: ConnectAs,
}

struct State {
    plugin: &'static Plugin,
    hwnd: HWND,
    owner: HWND,
    search: HWND,
    list: HWND,
    as_combo: HWND,
    status: HWND,
    connect: HWND,
    refresh_db: HWND,
    refresh_all: HWND,
    font: HFONT,
    store: Arc<dyn Store>,
    accounts: Vec<Account>,
    rows: Vec<Row>,
    shown: Vec<usize>,
    saved: u64,
    busy: bool,
    filling: bool,
    cancel_pending: bool,
    pending: Option<Pending>,
    done: bool,
}

pub fn show(plugin: &'static Plugin) {
    match (plugin.make_store)() {
        Ok(store) => unsafe { run(plugin, store) },
        Err(e) => message(plugin.name, &e),
    }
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

unsafe fn run(plugin: &'static Plugin, store: Arc<dyn Store>) {
    let icc = INITCOMMONCONTROLSEX { dwSize: std::mem::size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES };
    InitCommonControlsEx(&icc);
    let inst = module();
    let class = w(plugin.window_class);
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        style: 0,
        lpfnWndProc: Some(wndproc),
        cbClsExtra: 0,
        cbWndExtra: 0,
        hInstance: inst,
        hIcon: null_mut(),
        hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        hbrBackground: (COLOR_BTNFACE + 1) as usize as HBRUSH,
        lpszMenuName: std::ptr::null(),
        lpszClassName: class.as_ptr(),
        hIconSm: null_mut(),
    };
    RegisterClassExW(&wc); // fails harmlessly when already registered

    let mut owner = ide::main_window() as HWND;
    if owner.is_null() {
        owner = GetActiveWindow();
    }
    let dpi = if owner.is_null() { GetDpiForSystem() } else { GetDpiForWindow(owner) }.max(96) as i32;
    let s = |v: i32| v * dpi / 96;

    let (cw, ch) = (s(660), s(520));
    let style = WS_POPUP | WS_CAPTION | WS_SYSMENU;
    let ex = WS_EX_DLGMODALFRAME | WS_EX_CONTROLPARENT;
    let mut r = RECT { left: 0, top: 0, right: cw, bottom: ch };
    AdjustWindowRectEx(&mut r, style, 0, ex);
    let (ww, wh) = (r.right - r.left, r.bottom - r.top);
    let mut or = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let (x, y) = if !owner.is_null() && GetWindowRect(owner, &mut or) != 0 {
        (or.left + ((or.right - or.left) - ww) / 2, or.top + ((or.bottom - or.top) - wh) / 3)
    } else {
        (CW_USEDEFAULT, CW_USEDEFAULT)
    };
    let hwnd = CreateWindowExW(ex, class.as_ptr(), w(&format!("Connect from {}", plugin.name)).as_ptr(), style, x, y, ww, wh, owner, null_mut(), inst, std::ptr::null());
    if hwnd.is_null() {
        message(plugin.name, "Could not open the dialog.");
        return;
    }

    let font = CreateFontW(-(9 * dpi / 72), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w("Segoe UI").as_ptr());
    let ctl = |class: &str, text: &str, style: u32, exs: u32, x: i32, y: i32, cw: i32, chh: i32, id: u16| {
        let h = CreateWindowExW(
            exs,
            w(class).as_ptr(),
            w(text).as_ptr(),
            WS_CHILD | WS_VISIBLE | style,
            s(x),
            s(y),
            s(cw),
            s(chh),
            hwnd,
            id as usize as HMENU,
            inst,
            std::ptr::null(),
        );
        SendMessageW(h, WM_SETFONT, font as usize, 1);
        h
    };

    ctl("STATIC", "&Search (every word must match, in any column):", 0, 0, 10, 10, 500, 18, 0);
    let search = ctl("EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL as u32, WS_EX_CLIENTEDGE, 10, 28, 640, 24, ID_SEARCH);
    let list = ctl(
        "SysListView32",
        "",
        WS_TABSTOP | LVS_REPORT | LVS_SINGLESEL | LVS_SHOWSELALWAYS,
        WS_EX_CLIENTEDGE,
        10,
        58,
        640,
        340,
        ID_LIST,
    );
    let lvex = LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_GRIDLINES;
    SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, lvex as usize, lvex as isize);
    for (i, (name, width)) in COLUMNS.iter().enumerate() {
        let text = w(name);
        let mut col: LVCOLUMNW = std::mem::zeroed();
        col.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_SUBITEM;
        col.cx = s(*width);
        col.pszText = text.as_ptr() as *mut u16;
        col.iSubItem = i as i32;
        SendMessageW(list, LVM_INSERTCOLUMNW, i, &col as *const _ as isize);
    }
    ctl("STATIC", "Connect &as:", 0, 0, 10, 412, 80, 18, 0);
    let as_combo = ctl("COMBOBOX", "", WS_TABSTOP | WS_VSCROLL | CBS_DROPDOWNLIST as u32, 0, 90, 408, 110, 120, ID_AS);
    for c in ConnectAs::ALL {
        SendMessageW(as_combo, CB_ADDSTRING, 0, w(c.label()).as_ptr() as isize);
    }
    let status = ctl("STATIC", "", SS_NOPREFIX, 0, 10, 440, 640, 36, 0);
    // A slow store gets a per-database refresh too; a quick one only "Refresh".
    let (refresh_db, refresh_all) = if plugin.per_database_refresh {
        (
            ctl("BUTTON", "Refresh &database", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, 10, 482, 120, 28, ID_REFRESH_DB),
            ctl("BUTTON", "Refresh a&ll", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, 140, 482, 100, 28, ID_REFRESH_ALL),
        )
    } else {
        (null_mut(), ctl("BUTTON", "&Refresh", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, 10, 482, 100, 28, ID_REFRESH_ALL))
    };
    let connect = ctl("BUTTON", "&Connect", WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, 460, 482, 90, 28, ID_OK);
    ctl("BUTTON", "Cancel", WS_TABSTOP | BS_PUSHBUTTON as u32, 0, 560, 482, 90, 28, ID_CANCEL);

    let state = Box::into_raw(Box::new(State {
        plugin,
        hwnd,
        owner,
        search,
        list,
        as_combo,
        status,
        connect,
        refresh_db,
        refresh_all,
        font,
        store,
        accounts: Vec::new(),
        rows: Vec::new(),
        shown: Vec::new(),
        saved: 0,
        busy: false,
        filling: false,
        cancel_pending: false,
        pending: None,
        done: false,
    }));
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, state as isize);

    match Cache::load(plugin.cache_file) {
        Some(cache) => (*state).set_accounts(cache.accounts, cache.saved),
        None => (*state).load(None), // first use: nothing cached yet
    }

    if !owner.is_null() {
        EnableWindow(owner, 0);
    }
    ShowWindow(hwnd, SW_SHOW);
    SetFocus(search);

    let mut msg: MSG = std::mem::zeroed();
    while !(*state).done {
        let got = GetMessageW(&mut msg, null_mut(), 0, 0);
        if got == 0 {
            PostQuitMessage(msg.wParam as i32);
            break;
        }
        if got == -1 {
            break;
        }
        if msg.message == WM_KEYDOWN && (*state).handle_key(&msg) {
            continue;
        }
        if IsDialogMessageW(hwnd, &msg) == 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }

    if !owner.is_null() {
        EnableWindow(owner, 1);
        SetForegroundWindow(owner);
    }
    SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
    DestroyWindow(hwnd);
    let state = Box::from_raw(state);
    DeleteObject(state.font);
}

/// Window procedure. A panic unwinding into Windows would end PL/SQL Developer, so one is caught
/// here: the dialog says so and closes, and the IDE keeps running.
unsafe extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| handle(hwnd, msg, wp, lp))) {
        Ok(r) => r,
        Err(_) => {
            let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
            if !state.is_null() {
                (*state).done = true;
                message((*state).plugin.name, "The plug-in hit an internal error and closed its dialog; PL/SQL Developer is not affected.");
            }
            0
        }
    }
}

unsafe fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let state = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut State;
    if state.is_null() {
        // Late results of a closed dialog: free them (a secret wipes itself on drop).
        match msg {
            WM_LIST_LOADED => drop(Box::from_raw(lp as *mut Loaded)),
            WM_SECRET_READ => drop(Box::from_raw(lp as *mut Result<Secret, String>)),
            WM_PROGRESS => drop(Box::from_raw(lp as *mut String)),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        return 0;
    }
    let st = &mut *state;
    match msg {
        WM_COMMAND => {
            let id = (wp & 0xffff) as u16;
            let code = ((wp >> 16) & 0xffff) as u32;
            match (id, code) {
                (ID_SEARCH, EN_CHANGE) => st.refilter(),
                (ID_OK, _) => st.connect(None),
                (ID_CANCEL, _) => st.cancel(),
                (ID_REFRESH_DB, _) => st.refresh_selected_db(),
                (ID_REFRESH_ALL, _) => st.load(None),
                _ => {}
            }
            0
        }
        WM_NOTIFY => {
            let hdr = &*(lp as *const NMHDR);
            if hdr.idFrom == ID_LIST as usize {
                match hdr.code {
                    LVN_ITEMCHANGED => {
                        let nm = &*(lp as *const NMLISTVIEW);
                        if !st.filling && nm.uNewState & LVIS_SELECTED != 0 && nm.uOldState & LVIS_SELECTED == 0 {
                            st.on_select();
                        }
                    }
                    NM_DBLCLK => {
                        let nm = &*(lp as *const NMITEMACTIVATE);
                        if nm.iItem >= 0 {
                            st.connect_default();
                        }
                    }
                    _ => {}
                }
            }
            0
        }
        WM_CLOSE => {
            st.cancel();
            0
        }
        WM_PROGRESS => {
            let line = Box::from_raw(lp as *mut String);
            if st.busy && !st.cancel_pending {
                st.set_status(&line);
            }
            0
        }
        WM_LIST_LOADED => {
            let loaded = Box::from_raw(lp as *mut Loaded);
            let (db, result) = *loaded;
            st.on_list(db, result);
            0
        }
        WM_SECRET_READ => {
            let result = Box::from_raw(lp as *mut Result<Secret, String>);
            st.on_secret(*result);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

/// Run store code on a worker thread, turning a panic into an error the dialog can show.
fn guarded<T>(work: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
        .unwrap_or_else(|_| Err("internal error in the plug-in; nothing was changed".into()))
}

/// Post a boxed value to `hwnd`; frees it here if the window is gone.
fn post<T>(target: isize, msg: u32, value: T) {
    let ptr = Box::into_raw(Box::new(value));
    if unsafe { PostMessageW(target as HWND, msg, 0, ptr as isize) } == 0 {
        drop(unsafe { Box::from_raw(ptr) });
    }
}

unsafe fn text_of(h: HWND) -> String {
    let len = GetWindowTextLengthW(h);
    let mut buf = vec![0u16; len as usize + 1];
    let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32);
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

impl State {
    unsafe fn set_status(&self, text: &str) {
        SetWindowTextW(self.status, w(text).as_ptr());
    }

    unsafe fn set_busy(&mut self, busy: bool) {
        self.busy = busy;
        for h in [self.connect, self.refresh_db, self.refresh_all].into_iter().filter(|h| !h.is_null()) {
            EnableWindow(h, (!busy) as i32);
        }
    }

    /// The name of the button that re-reads everything.
    fn refresh_label(&self) -> &'static str {
        if self.plugin.per_database_refresh { "Refresh all" } else { "Refresh" }
    }

    unsafe fn ready_status(&self) {
        self.set_status(&if self.accounts.is_empty() {
            format!("No accounts found in {}. Check the plug-in's settings and items, then {}.", self.store.name(), self.refresh_label())
        } else {
            format!(
                "{} logons, read from {} {}. Double-click connects (SYS as SYSDBA); Enter uses Connect as.",
                self.rows.len(),
                self.store.name(),
                age(self.saved, now())
            )
        });
    }

    unsafe fn refresh_selected_db(&mut self) {
        match self.selected_row() {
            Some(r) => {
                let db = self.accounts[r.account].parsed.db.clone();
                self.load(Some(db));
            }
            None => self.set_status("Select a row of the database to refresh, or use Refresh all."),
        }
    }

    /// Re-read accounts and their proxies from the store: one database, or all (None).
    unsafe fn load(&mut self, db: Option<String>) {
        if self.busy {
            return;
        }
        self.set_busy(true);
        self.set_status(&match &db {
            Some(d) => format!("Refreshing {d} from {}...", self.store.name()),
            None => format!("Reading all accounts from {}...", self.store.name()),
        });
        let store = Arc::clone(&self.store);
        let target = self.hwnd as isize;
        std::thread::spawn(move || {
            let result = guarded(|| store.list(db.as_deref(), &mut |line| post(target, WM_PROGRESS, line)));
            post(target, WM_LIST_LOADED, (db, result));
        });
    }

    unsafe fn on_list(&mut self, db: Option<String>, result: Result<Vec<Account>, String>) {
        self.set_busy(false);
        let accounts = match result {
            Ok(fresh) => match &db {
                // A copy: the table's rows index into self.accounts until set_accounts replaces both.
                Some(d) => merge_db(self.accounts.clone(), d, fresh),
                None => fresh,
            },
            Err(e) => {
                if !self.cancel_pending {
                    self.set_status(&format!("Refresh failed, the list is unchanged: {e}"));
                }
                self.done |= self.cancel_pending;
                return;
            }
        };
        let cache = Cache { saved: if db.is_some() { self.saved.max(1) } else { now() }, accounts };
        let saved = cache.save(self.plugin.cache_file);
        if self.cancel_pending {
            self.done = true;
            return;
        }
        self.set_accounts(cache.accounts, cache.saved);
        if let Err(e) = saved {
            self.set_status(&format!("Loaded, but the cache was not saved: {e}"));
        } else if let Some(d) = db {
            let n = self.rows.iter().filter(|r| self.accounts[r.account].parsed.db.eq_ignore_ascii_case(&d)).count();
            self.set_status(&format!("{d} refreshed: {n} logons. Double-click connects (SYS as SYSDBA)."));
        }
    }

    unsafe fn set_accounts(&mut self, mut accounts: Vec<Account>, saved: u64) {
        let keep = self.selected_row().map(|r| r.key(&self.accounts));
        accounts.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        self.rows = rows_of(&accounts);
        self.accounts = accounts;
        self.saved = saved;
        self.fill(keep);
        self.ready_status();
    }

    fn selected_index(&self) -> Option<usize> {
        let i = unsafe { SendMessageW(self.list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize) };
        (i >= 0).then_some(i as usize)
    }

    fn selected_row(&self) -> Option<&Row> {
        self.selected_index().and_then(|i| self.shown.get(i)).map(|&r| &self.rows[r])
    }

    unsafe fn refilter(&mut self) {
        let keep = self.selected_row().map(|r| r.key(&self.accounts));
        self.fill(keep);
    }

    /// Rebuild the table from the rows matching the search box; keep `keep` selected if shown.
    unsafe fn fill(&mut self, keep: Option<String>) {
        let query = text_of(self.search);
        self.shown = (0..self.rows.len()).filter(|&i| matches(&query, &self.rows[i].search_text(&self.accounts))).collect();
        self.filling = true;
        SendMessageW(self.list, WM_SETREDRAW, 0, 0);
        SendMessageW(self.list, LVM_DELETEALLITEMS, 0, 0);
        for (n, &i) in self.shown.iter().enumerate() {
            let cells = self.rows[i].cells(&self.accounts);
            let first = w(&cells[0]);
            let mut item: LVITEMW = std::mem::zeroed();
            item.mask = LVIF_TEXT;
            item.iItem = n as i32;
            item.pszText = first.as_ptr() as *mut u16;
            SendMessageW(self.list, LVM_INSERTITEMW, 0, &item as *const _ as isize);
            for (col, text) in cells.iter().enumerate().skip(1) {
                let t = w(text);
                let mut sub: LVITEMW = std::mem::zeroed();
                sub.iSubItem = col as i32;
                sub.pszText = t.as_ptr() as *mut u16;
                SendMessageW(self.list, LVM_SETITEMTEXTW, n, &sub as *const _ as isize);
            }
        }
        SendMessageW(self.list, WM_SETREDRAW, 1, 0);
        self.filling = false;
        if !self.shown.is_empty() {
            let pos = keep
                .and_then(|k| self.shown.iter().position(|&i| self.rows[i].key(&self.accounts) == k))
                .unwrap_or(0);
            self.select(pos);
        }
    }

    unsafe fn select(&mut self, pos: usize) {
        let mut item: LVITEMW = std::mem::zeroed();
        item.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        item.state = LVIS_SELECTED | LVIS_FOCUSED;
        SendMessageW(self.list, LVM_SETITEMSTATE, pos, &item as *const _ as isize);
        SendMessageW(self.list, LVM_ENSUREVISIBLE, pos, 0);
        self.on_select();
    }

    /// A row was selected: Connect as follows the user (SYSDBA for SYS).
    unsafe fn on_select(&mut self) {
        let Some(row) = self.selected_row() else { return };
        let as_ = default_connect_as(&self.accounts[row.account].username_hint);
        let ix = ConnectAs::ALL.iter().position(|&c| c == as_).unwrap_or(0);
        SendMessageW(self.as_combo, CB_SETCURSEL, ix, 0);
    }

    unsafe fn handle_key(&mut self, msg: &MSG) -> bool {
        if SendMessageW(self.as_combo, CB_GETDROPPEDSTATE, 0, 0) != 0 {
            return false;
        }
        match msg.wParam as u16 {
            VK_RETURN => {
                self.connect(None);
                true
            }
            VK_ESCAPE => {
                self.cancel();
                true
            }
            VK_UP | VK_DOWN | VK_PRIOR | VK_NEXT if msg.hwnd == self.search => {
                SendMessageW(self.list, WM_KEYDOWN, msg.wParam, msg.lParam);
                true
            }
            _ => false,
        }
    }

    /// Double-click: connect with the user's default (SYSDBA for SYS, else Normal).
    unsafe fn connect_default(&mut self) {
        let Some(row) = self.selected_row() else { return };
        let as_ = default_connect_as(&self.accounts[row.account].username_hint);
        self.connect(Some(as_));
    }

    /// Connect with the selected row; `connect_as` None = what the Connect as box shows.
    unsafe fn connect(&mut self, connect_as: Option<ConnectAs>) {
        if self.busy {
            return;
        }
        let Some(row) = self.selected_row() else {
            self.set_status("Pick a logon first.");
            return;
        };
        let account = self.accounts[row.account].clone();
        let proxy = row.proxy.clone();
        let connect_as = connect_as.unwrap_or_else(|| {
            let ix = SendMessageW(self.as_combo, CB_GETCURSEL, 0, 0).max(0) as usize;
            ConnectAs::ALL.get(ix).copied().unwrap_or(ConnectAs::Normal)
        });
        self.set_busy(true);
        self.set_status(&format!("Reading {} from {}...", account.title, self.store.name()));
        let store = Arc::clone(&self.store);
        let a = account.clone();
        let target = self.hwnd as isize;
        self.pending = Some(Pending { account, proxy, connect_as });
        std::thread::spawn(move || post(target, WM_SECRET_READ, guarded(|| store.secret(&a))));
    }

    unsafe fn on_secret(&mut self, result: Result<Secret, String>) {
        self.set_busy(false);
        let pending = self.pending.take();
        if self.cancel_pending {
            self.done = true; // the secret is dropped (and wiped) here
            return;
        }
        let Some(p) = pending else { return };
        let secret = match result {
            Ok(s) => s,
            Err(e) => {
                self.set_status(&e);
                return;
            }
        };
        let user = logon_user(&secret.username, p.proxy.as_deref());
        let password = secret.password.to_cstr();
        drop(secret);

        // Let the IDE own the screen while it logs on: it may show its own error dialogs.
        ShowWindow(self.hwnd, SW_HIDE);
        if !self.owner.is_null() {
            EnableWindow(self.owner, 1);
        }
        let ok = ide::set_connection_as(&user, password.as_ptr(), &p.account.parsed.db, p.connect_as.ide_value());
        drop(password);
        let as_note = if p.connect_as == ConnectAs::Normal { String::new() } else { format!(" as {}", p.connect_as.label()) };
        match ok {
            Ok(true) => {
                ide::set_status(&format!("Connected to {} as {user}{as_note} ({})", p.account.parsed.db, self.store.name()));
                self.done = true;
            }
            Ok(false) | Err(_) => {
                if !self.owner.is_null() {
                    EnableWindow(self.owner, 0);
                }
                ShowWindow(self.hwnd, SW_SHOW);
                SetForegroundWindow(self.hwnd);
                self.set_status(&match ok {
                    Err(e) => e,
                    _ => format!(
                        "Logon to {} as {user}{as_note} failed. Check the password, that '{}' is in tnsnames.ora, and that no query is running.",
                        p.account.parsed.db, p.account.parsed.db
                    ),
                });
            }
        }
    }

    unsafe fn cancel(&mut self) {
        if self.busy {
            // A secret-store call is still running: hide now, finish when its result arrives.
            self.cancel_pending = true;
            ShowWindow(self.hwnd, SW_HIDE);
            if !self.owner.is_null() {
                EnableWindow(self.owner, 1);
            }
            return;
        }
        self.done = true;
    }
}
