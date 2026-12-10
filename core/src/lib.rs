//! Shared parts of the PL/SQL Developer plug-ins: the Connect dialog and its table, the
//! account cache, the title and proxy rules, the settings files, and the calls into PL/SQL
//! Developer.
//!
//! A logon plug-in crate supplies only a [`store::Store`] (where accounts and passwords come from) and
//! a few names, then generates its DLL exports with [`export_plugin!`]:
//!
//! ```ignore
//! static PLUGIN: plsqldev_core::Plugin = plsqldev_core::Plugin {
//!     name: "Vault", cache_file: "vault-accounts.json", window_class: "PlsqlDevVaultConnect",
//!     icon_svg: include_str!("../icon.svg"), icon_index: 3, per_database_refresh: false, make_store,
//! };
//! plsqldev_core::export_plugin!(PLUGIN, "Vault connections", "Log on with credentials from Vault.");
//! ```
//!
//! Every logon plug-in puts one button, labelled with its `name`, in the **Logon** group of the
//! Plug-Ins ribbon tab.
//!
//! A plug-in without a Connect dialog (the production banner) writes its own exports and uses
//! only [`ide`] and [`config`].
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
    /// Its ribbon button image: an SVG on a 37 x 37 raster; `#434A54` follows the IDE theme.
    pub icon_svg: &'static str,
    /// The image's number for the IDE (0..999), distinct per plug-in.
    pub icon_index: i32,
    /// Whether its dialog offers "Refresh database" next to "Refresh all". A store whose full
    /// listing is quick sets false and gets a single "Refresh" button.
    pub per_database_refresh: bool,
    /// Builds its secret store (reading its settings) each time the dialog opens.
    pub make_store: fn() -> Result<Arc<dyn Store>, String>,
}


/// The exported functions PL/SQL Developer looks for. `$plugin` names a `static Plugin`; the
/// literals are the description shown under Configure > Plug-Ins and the About text.
#[macro_export]
macro_rules! export_plugin {
    ($plugin:ident, $description:literal, $about:literal) => {
        #[cfg(windows)]
        mod __plsqldev_exports {
            use std::ffi::{c_char, c_int, c_void};

            const DESCRIPTION: &str = concat!($description, "\0");
            // Every plug-in's button goes in the same ribbon group.
            const MENU_GROUP: &str = "GROUP=Logon\0";
            const ABOUT: &str = concat!($about, "\0");
            const EMPTY: &str = "\0";
            const IX_GROUP: c_int = 10;
            const IX_CONNECT: c_int = 11;

            #[no_mangle]
            pub extern "C" fn IdentifyPlugIn(id: c_int) -> *const c_char {
                $crate::ide::set_plugin_id(id);
                DESCRIPTION.as_ptr().cast()
            }

            /// The button label: the plug-in's name, as a ribbon item.
            fn menu_connect() -> *const c_char {
                static ITEM: std::sync::OnceLock<std::ffi::CString> = std::sync::OnceLock::new();
                ITEM.get_or_init(|| {
                    std::ffi::CString::new(format!("LARGEITEM={}", super::$plugin.name)).unwrap_or_default()
                })
                .as_ptr()
            }

            /// Called once PL/SQL Developer is fully initialised: set the button image.
            #[no_mangle]
            pub extern "C" fn OnActivate() {
                let _ = std::panic::catch_unwind(|| {
                    $crate::ide::set_button_icon(
                        IX_CONNECT,
                        super::$plugin.name,
                        super::$plugin.icon_svg,
                        super::$plugin.icon_index,
                    )
                });
            }

            #[no_mangle]
            pub extern "C" fn RegisterCallback(index: c_int, addr: *mut c_void) {
                $crate::ide::register(index, addr);
            }

            #[no_mangle]
            pub extern "C" fn CreateMenuItem(index: c_int) -> *const c_char {
                match index {
                    IX_GROUP => MENU_GROUP.as_ptr().cast(),
                    IX_CONNECT => menu_connect(),
                    _ => EMPTY.as_ptr().cast(),
                }
            }

            #[no_mangle]
            pub extern "C" fn OnMenuClick(index: c_int) {
                if index == IX_CONNECT && std::panic::catch_unwind(|| $crate::dialog::show(&super::$plugin)).is_err() {
                    $crate::dialog::recover();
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
