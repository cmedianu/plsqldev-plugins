//! PL/SQL Developer callbacks. The IDE hands them over one by one through RegisterCallback;
//! the numbers are those in PlugInDoc\Interface\PlugInIntf.pas.

use std::ffi::{c_char, c_int, c_void, CStr, CString};
use std::sync::atomic::{AtomicI32, AtomicPtr, Ordering};
use std::sync::OnceLock;

const SLOTS: usize = 300;
static CALLBACKS: [AtomicPtr<c_void>; SLOTS] = [const { AtomicPtr::new(std::ptr::null_mut()) }; SLOTS];

/// The id PL/SQL Developer gave this plug-in in IdentifyPlugIn.
static PLUGIN_ID: AtomicI32 = AtomicI32::new(0);

const IDE_CONNECTED: usize = 11;
const IDE_GET_CONNECTION_INFO: usize = 12;
const IDE_GET_WINDOW_HANDLE: usize = 16;
const IDE_SET_STATUS_MESSAGE: usize = 35;
const IDE_SET_CONNECTION_AS: usize = 98;
const IDE_CREATE_TOOL_BUTTON: usize = 150;
const IDE_GET_CONNECTION_INFO_EX: usize = 240;
const IDE_GET_WINDOW_CONNECTION: usize = 245;
const IDE_REGISTER_SVG: usize = 270;

pub fn set_plugin_id(id: c_int) {
    PLUGIN_ID.store(id, Ordering::Release);
}

pub fn register(index: c_int, addr: *mut c_void) {
    if let Some(slot) = usize::try_from(index).ok().and_then(|i| CALLBACKS.get(i)) {
        slot.store(addr, Ordering::Release);
    }
}

fn slot(index: usize) -> Option<*mut c_void> {
    let p = CALLBACKS[index].load(Ordering::Acquire);
    (!p.is_null()).then_some(p)
}

/// Handle of the IDE's main window (0 if unknown).
pub fn main_window() -> isize {
    match slot(IDE_GET_WINDOW_HANDLE) {
        Some(p) => {
            let f: extern "C" fn() -> c_int = unsafe { std::mem::transmute(p) };
            f() as isize
        }
        None => 0,
    }
}

pub fn set_status(text: &str) {
    let Some(p) = slot(IDE_SET_STATUS_MESSAGE) else { return };
    let f: extern "C" fn(*const c_char) -> i32 = unsafe { std::mem::transmute(p) };
    if let Ok(t) = CString::new(text) {
        f(t.as_ptr());
    }
}

/// Give the ribbon item `menu_index` an SVG image (PL/SQL Developer 15 and later; older
/// versions keep the default image). `svg_index` (0..999) names the image for the IDE.
/// Returns false when the IDE lacks the calls.
pub fn set_button_icon(menu_index: c_int, name: &str, svg: &str, svg_index: c_int) -> bool {
    let (Some(reg), Some(btn)) = (slot(IDE_REGISTER_SVG), slot(IDE_CREATE_TOOL_BUTTON)) else {
        return false;
    };
    let reg: extern "C" fn(c_int, *const c_char, c_int) = unsafe { std::mem::transmute(reg) };
    // The last parameter is an HBITMAP; for a registered SVG the IDE takes its index there.
    let btn: extern "C" fn(c_int, c_int, *const c_char, *const c_char, isize) = unsafe { std::mem::transmute(btn) };
    // The IDE may keep the pointers, so the strings live for the life of the DLL.
    static STRINGS: OnceLock<(CString, CString)> = OnceLock::new();
    let (svg, name) = STRINGS.get_or_init(|| {
        (CString::new(svg).unwrap_or_default(), CString::new(name).unwrap_or_default())
    });
    let id = PLUGIN_ID.load(Ordering::Acquire);
    reg(id, svg.as_ptr(), svg_index);
    btn(id, menu_index, name.as_ptr(), std::ptr::null(), svg_index as isize);
    true
}

/// Reconnect the main session. `password` must be zero-terminated.
/// Returns false if the IDE refused or the logon failed.
pub fn set_connection_as(user: &str, password: *const u8, database: &str, connect_as: &str) -> Result<bool, String> {
    let p = slot(IDE_SET_CONNECTION_AS).ok_or("this PL/SQL Developer does not offer IDE_SetConnectionAs")?;
    let f: extern "C" fn(*const c_char, *const c_char, *const c_char, *const c_char) -> i32 =
        unsafe { std::mem::transmute(p) };
    let user = CString::new(user).map_err(|_| "username contains a zero byte")?;
    let db = CString::new(database).map_err(|_| "database contains a zero byte")?;
    let as_ = CString::new(connect_as).map_err(|_| "bad connect-as value")?;
    Ok(f(user.as_ptr(), password.cast(), db.as_ptr(), as_.as_ptr()) != 0)
}

/// A connection as PL/SQL Developer describes it. The password the IDE hands over with it is
/// never read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Connection {
    pub user: String,
    pub database: String,
    /// "SYSDBA", "SYSOPER", ...; empty or "Normal" for an ordinary logon, and empty when the
    /// IDE did not say.
    pub connect_as: String,
}

/// Copy a string the IDE owns (single-byte, zero-terminated; null reads as empty).
fn text(p: *const c_char) -> String {
    if p.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(p) }.to_string_lossy().into_owned()
}

/// Whether the main session is logged on.
pub fn connected() -> bool {
    match slot(IDE_CONNECTED) {
        Some(p) => {
            let f: extern "C" fn() -> i32 = unsafe { std::mem::transmute(p) };
            f() != 0
        }
        None => false,
    }
}

/// The main connection (the one the object browser uses), if logged on. `connect_as` is empty:
/// this call does not tell.
pub fn main_connection() -> Option<Connection> {
    if !connected() {
        return None;
    }
    let p = slot(IDE_GET_CONNECTION_INFO)?;
    let f: extern "C" fn(*mut *const c_char, *mut *const c_char, *mut *const c_char) =
        unsafe { std::mem::transmute(p) };
    let (mut user, mut password, mut database) = (std::ptr::null(), std::ptr::null(), std::ptr::null());
    f(&mut user, &mut password, &mut database);
    Some(Connection { user: text(user), database: text(database), connect_as: String::new() })
}

/// Entry `index` of the IDE's connection list (PL/SQL Developer 9 and later); None past its end.
/// The list also holds connections that are not logged on.
pub fn connection(index: c_int) -> Option<Connection> {
    let p = slot(IDE_GET_CONNECTION_INFO_EX)?;
    let f: extern "C" fn(
        c_int,
        *mut *const c_char,
        *mut *const c_char,
        *mut *const c_char,
        *mut *const c_char,
    ) -> i32 = unsafe { std::mem::transmute(p) };
    let (mut user, mut password, mut database, mut connect_as) =
        (std::ptr::null(), std::ptr::null(), std::ptr::null(), std::ptr::null());
    if index < 0 || f(index, &mut user, &mut password, &mut database, &mut connect_as) == 0 {
        return None;
    }
    Some(Connection { user: text(user), database: text(database), connect_as: text(connect_as) })
}

/// The connection of the active child window (PL/SQL Developer 9 and later); None when there
/// is no such window or it has no connection.
pub fn window_connection() -> Option<Connection> {
    let p = slot(IDE_GET_WINDOW_CONNECTION)?;
    let f: extern "C" fn() -> c_int = unsafe { std::mem::transmute(p) };
    connection(f())
}
