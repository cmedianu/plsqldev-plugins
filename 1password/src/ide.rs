//! PL/SQL Developer callbacks. The IDE hands them over one by one through RegisterCallback;
//! the numbers are those in PlugInDoc\Interface\PlugInIntf.pas.

use std::ffi::{c_char, c_int, c_void, CString};
use std::sync::atomic::{AtomicPtr, Ordering};

const SLOTS: usize = 300;
static CALLBACKS: [AtomicPtr<c_void>; SLOTS] = [const { AtomicPtr::new(std::ptr::null_mut()) }; SLOTS];

const IDE_GET_WINDOW_HANDLE: usize = 16;
const IDE_SET_STATUS_MESSAGE: usize = 35;
const IDE_SET_CONNECTION_AS: usize = 98;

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
