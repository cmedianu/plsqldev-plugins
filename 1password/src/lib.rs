//! PL/SQL Developer plug-in: log on with credentials read from 1Password.
//!
//! The Connect button opens a dialog listing the 1Password items named `<DB> DB` and
//! `<DB> DB <SCHEMA>`; picking one reconnects the main session through IDE_SetConnectionAs,
//! with `<DB>` as the TNS alias. See naming.rs for the title convention.
//!
//! Interface notes (PlugInDoc\plugindoc.pdf in the PL/SQL Developer install folder):
//! - The DLL exports plain C functions; only `IdentifyPlugIn` is required.
//! - Strings are single-byte and owned by the plug-in; they must stay valid after return.
//! - Since version 12 menu items are `GROUP=...` / `ITEM=...` lines for the ribbon.

pub mod config;
pub mod naming;
pub mod onepassword;
pub mod rows;
pub mod store;

#[cfg(windows)]
mod dialog;
#[cfg(windows)]
mod ide;

#[cfg(windows)]
mod exports {
    use super::{dialog, ide};
    use std::ffi::{c_char, c_int, c_void};
    use std::panic::catch_unwind;

    const DESCRIPTION: &[u8] = b"1Password connections\0";
    const MENU_GROUP: &[u8] = b"GROUP=1Password\0";
    const MENU_CONNECT: &[u8] = b"LARGEITEM=Connect...\0";
    const EMPTY: &[u8] = b"\0";
    const IX_GROUP: c_int = 10;
    const IX_CONNECT: c_int = 11;

    fn cstr(b: &'static [u8]) -> *const c_char {
        b.as_ptr().cast()
    }

    #[no_mangle]
    pub extern "C" fn IdentifyPlugIn(_id: c_int) -> *const c_char {
        cstr(DESCRIPTION)
    }

    #[no_mangle]
    pub extern "C" fn RegisterCallback(index: c_int, addr: *mut c_void) {
        ide::register(index, addr);
    }

    #[no_mangle]
    pub extern "C" fn CreateMenuItem(index: c_int) -> *const c_char {
        match index {
            IX_GROUP => cstr(MENU_GROUP),
            IX_CONNECT => cstr(MENU_CONNECT),
            _ => cstr(EMPTY),
        }
    }

    #[no_mangle]
    pub extern "C" fn OnMenuClick(index: c_int) {
        if index == IX_CONNECT && catch_unwind(dialog::show).is_err() {
            dialog::message("The 1Password plug-in hit an internal error; nothing was changed.");
        }
    }

    #[no_mangle]
    pub extern "C" fn About() -> *const c_char {
        cstr(b"Log on with credentials read from 1Password.\r\nItems: '<DB> DB' and '<DB> DB <SCHEMA>'; <DB> is the TNS alias.\0")
    }
}
