//! PL/SQL Developer plug-in: log on with credentials read from 1Password.
//!
//! The Connect button opens the shared dialog (plsqldev_core) listing the 1Password items named
//! `<DB> DB` and `<DB> DB <SCHEMA>`; picking one reconnects the main session, with `<DB>` as
//! the TNS alias. This crate holds only the 1Password backend and its settings.

pub mod onepassword;

use onepassword::OnePassword;
use plsqldev_core::config::read_ini;
use plsqldev_core::store::Store;
use plsqldev_core::Plugin;
use std::sync::Arc;

/// Items carry this tag unless 1password.ini says otherwise.
pub const DEFAULT_TAG: &str = "oracle";

/// 1password.ini (optional; defaults shown):
///   op=op.exe
///   vaults=            (empty: all vaults; else comma-separated names, e.g. Private,Work)
///   tag=oracle         (only items with this tag are listed; empty: list every item)
pub struct Settings {
    pub op: String,
    pub vaults: Vec<String>,
    /// Only items carrying this tag are listed (None: every item).
    pub tag: Option<String>,
}

impl Settings {
    pub fn load() -> Self {
        Self::from_pairs(read_ini("1password.ini"))
    }

    pub fn from_pairs(pairs: Vec<(String, String)>) -> Self {
        let mut s = Settings { op: "op.exe".into(), vaults: Vec::new(), tag: Some(DEFAULT_TAG.into()) };
        for (k, v) in pairs {
            match k.as_str() {
                "op" if !v.is_empty() => s.op = v,
                "vaults" => {
                    let vaults: Vec<String> =
                        v.split(',').map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect();
                    if !vaults.is_empty() {
                        s.vaults = vaults;
                    }
                }
                "tag" => s.tag = Some(v).filter(|t| !t.is_empty()),
                _ => {}
            }
        }
        s
    }
}

fn make_store() -> Result<Arc<dyn Store>, String> {
    let s = Settings::load();
    Ok(Arc::new(OnePassword { op: s.op, vaults: s.vaults, tag: s.tag }))
}

pub static PLUGIN: Plugin = Plugin {
    name: "1Password",
    cache_file: "1password-accounts.json",
    window_class: "PlsqlDev1PasswordConnect",
    icon_svg: include_str!("../icon.svg"),
    icon_index: 101,
    per_database_refresh: true,
    make_store,
};

plsqldev_core::export_plugin!(
    PLUGIN,
    "1Password connections",
    "Log on with credentials read from 1Password.\r\nItems: '<DB> DB' and '<DB> DB <SCHEMA>'; <DB> is the TNS alias."
);

#[cfg(test)]
mod tests {
    use super::*;
    use plsqldev_core::config::parse_ini;

    #[test]
    fn settings() {
        let s = Settings::from_pairs(parse_ini("op = C:\\bin\\op.exe\nvaults = Work, Other\n"));
        assert_eq!(s.op, "C:\\bin\\op.exe");
        assert_eq!(s.vaults, vec!["Work", "Other"]);
        assert_eq!(s.tag.as_deref(), Some("oracle"));
        assert_eq!(Settings::from_pairs(parse_ini("tag=")).tag, None);
        assert_eq!(Settings::from_pairs(parse_ini("tag = db")).tag.as_deref(), Some("db"));
        let d = Settings::from_pairs(Vec::new());
        assert_eq!((d.op.as_str(), d.vaults.len()), ("op.exe", 0));
    }
}
