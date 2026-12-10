//! PL/SQL Developer plug-in: log on with credentials read from KeePassXC.
//!
//! The Connect button opens the shared dialog (plsqldev_core) listing the KeePassXC entries
//! whose URL is `oracle://<user>@<DB>?proxies=...`. The plug-in talks to the running KeePassXC
//! through `keepassxc-proxy`, the same channel the browser extension uses.

pub mod association;
pub mod backend;
pub mod protocol;
pub mod url;

use backend::KeePassXc;
use plsqldev_core::config::read_ini;
use plsqldev_core::store::Store;
use plsqldev_core::Plugin;
use std::path::PathBuf;
use std::sync::Arc;

/// keepassxc.ini (optional):
///   proxy=C:\path\to\keepassxc-proxy.exe   (default: found next to a standard install, or on the PATH)
pub struct Settings {
    pub proxy: Option<String>,
}

impl Settings {
    pub fn load() -> Self {
        Self::from_pairs(read_ini("keepassxc.ini"))
    }

    pub fn from_pairs(pairs: Vec<(String, String)>) -> Self {
        let proxy = pairs.into_iter().rev().find(|(k, v)| k == "proxy" && !v.is_empty()).map(|(_, v)| v);
        Settings { proxy }
    }
}

/// Where keepassxc-proxy usually is: the installer's folder, then a scoop install, then the PATH.
fn find_proxy() -> String {
    let candidates = [
        std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join("KeePassXC").join("keepassxc-proxy.exe")),
        std::env::var_os("USERPROFILE")
            .map(|p| PathBuf::from(p).join("scoop").join("apps").join("keepassxc").join("current").join("keepassxc-proxy.exe")),
    ];
    candidates
        .into_iter()
        .flatten()
        .find(|p| p.is_file())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "keepassxc-proxy.exe".into())
}

fn make_store() -> Result<Arc<dyn Store>, String> {
    let proxy = Settings::load().proxy.unwrap_or_else(find_proxy);
    Ok(Arc::new(KeePassXc { proxy }))
}

pub static PLUGIN: Plugin = Plugin {
    name: "KeePassXC",
    cache_file: "keepassxc-accounts.json",
    window_class: "PlsqlDevKeePassXcConnect",
    icon_svg: include_str!("../icon.svg"),
    icon_index: 102,
    per_database_refresh: false,
    make_store,
};

plsqldev_core::export_plugin!(
    PLUGIN,
    "KeePassXC connections",
    "Log on with credentials read from KeePassXC.\r\nEntries with the URL oracle://<user>@<DB>?proxies=...; <DB> is the TNS alias."
);

#[cfg(test)]
mod tests {
    use super::*;
    use plsqldev_core::config::parse_ini;

    #[test]
    fn settings() {
        assert_eq!(Settings::from_pairs(parse_ini("proxy = D:\\kp\\keepassxc-proxy.exe")).proxy.as_deref(), Some("D:\\kp\\keepassxc-proxy.exe"));
        assert_eq!(Settings::from_pairs(parse_ini("proxy=")).proxy, None);
    }
}
