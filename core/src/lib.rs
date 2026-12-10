//! Shared parts of the PL/SQL Developer logon plug-ins: the Connect dialog and its table, the
//! account cache, the title and proxy rules, and the calls into PL/SQL Developer.
//!
//! A plug-in crate supplies only a [`store::Store`] (where accounts and passwords come from) and
//! a few names, then generates its DLL exports with [`export_plugin!`]:
//!
//! ```ignore
//! static PLUGIN: plsqldev_core::Plugin = plsqldev_core::Plugin {
//!     name: "Vault", cache_file: "vault-accounts.json", window_class: "PlsqlDevVaultConnect",
//!     make_store,
//! };
//! plsqldev_core::export_plugin!(PLUGIN, "Vault connections", "Vault", "Log on with credentials from Vault.");
//! ```
//!
//! Interface notes (PlugInDoc\plugindoc.pdf in the PL/SQL Developer install folder):
//! - The DLL exports plain C functions; only `IdentifyPlugIn` is required.
//! - Strings are single-byte and owned by the plug-in; they must stay valid after return.
//! - Since version 12 menu items are `GROUP=...` / `ITEM=...` lines for the ribbon.

pub mod config;
pub mod naming;
pub mod rows;
pub mod store;

#[cfg(windows)]
pub mod dialog;
#[cfg(windows)]
pub mod ide;

use std::sync::Arc;
use store::Store;

/// What a plug-in tells the shared code about itself.
pub struct Plugin {
    /// Shown in the dialog title and message boxes, e.g. "1Password".
    pub name: &'static str,
    /// Its account cache in config::dir(), e.g. "1password-accounts.json".
    pub cache_file: &'static str,
    /// Win32 window class of its dialog; unique per plug-in, as two can be loaded at once.
    pub window_class: &'static str,
    /// Builds its secret store (reading its settings) each time the dialog opens.
    pub make_store: fn() -> Result<Arc<dyn Store>, String>,
}

/// The exported functions PL/SQL Developer looks for. `$plugin` names a `static Plugin`; the
/// literals are the description shown under Configure > Plug-Ins, the ribbon group name, and
/// the About text.
#[macro_export]
macro_rules! export_plugin {
    ($plugin:ident, $description:literal, $group:literal, $about:literal) => {
        #[cfg(windows)]
        mod __plsqldev_exports {
            use std::ffi::{c_char, c_int, c_void};

            const DESCRIPTION: &str = concat!($description, "\0");
            const MENU_GROUP: &str = concat!("GROUP=", $group, "\0");
            const MENU_CONNECT: &str = "LARGEITEM=Connect...\0";
            const ABOUT: &str = concat!($about, "\0");
            const EMPTY: &str = "\0";
            const IX_GROUP: c_int = 10;
            const IX_CONNECT: c_int = 11;

            #[no_mangle]
            pub extern "C" fn IdentifyPlugIn(_id: c_int) -> *const c_char {
                DESCRIPTION.as_ptr().cast()
            }

            #[no_mangle]
            pub extern "C" fn RegisterCallback(index: c_int, addr: *mut c_void) {
                $crate::ide::register(index, addr);
            }

            #[no_mangle]
            pub extern "C" fn CreateMenuItem(index: c_int) -> *const c_char {
                match index {
                    IX_GROUP => MENU_GROUP.as_ptr().cast(),
                    IX_CONNECT => MENU_CONNECT.as_ptr().cast(),
                    _ => EMPTY.as_ptr().cast(),
                }
            }

            #[no_mangle]
            pub extern "C" fn OnMenuClick(index: c_int) {
                if index == IX_CONNECT && std::panic::catch_unwind(|| $crate::dialog::show(&super::$plugin)).is_err() {
                    $crate::dialog::message(
                        super::$plugin.name,
                        "The plug-in hit an internal error; nothing was changed.",
                    );
                }
            }

            #[no_mangle]
            pub extern "C" fn About() -> *const c_char {
                ABOUT.as_ptr().cast()
            }
        }
    };
}
