//! Settings and the account cache, kept in %APPDATA%\plsqldev-plugins\. Neither holds a secret.
//!
//! 1password.ini (optional; defaults shown):
//!   op=op.exe
//!   vaults=            (empty: all vaults; else comma-separated names, e.g. Private,Work)
//!   tag=oracle         (only items with this tag are listed; empty: list every item)
//!
//! 1password-accounts.json: the account list with proxies, as of the last Refresh.

use crate::store::Account;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("plsqldev-plugins")
}

pub struct Settings {
    pub op: String,
    pub vaults: Vec<String>,
    /// Only items carrying this tag are listed (None: every item).
    pub tag: Option<String>,
}

pub const DEFAULT_TAG: &str = "oracle";

impl Settings {
    pub fn load() -> Self {
        Self::parse(&std::fs::read_to_string(dir().join("1password.ini")).unwrap_or_default())
    }

    pub fn parse(text: &str) -> Self {
        let mut s = Settings { op: "op.exe".into(), vaults: Vec::new(), tag: Some(DEFAULT_TAG.into()) };
        for line in text.lines().map(str::trim) {
            if line.starts_with('#') || line.starts_with(';') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            let v = v.trim();
            match k.trim().to_ascii_lowercase().as_str() {
                "op" if !v.is_empty() => s.op = v.to_string(),
                "vaults" => {
                    let vaults: Vec<String> =
                        v.split(',').map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect();
                    if !vaults.is_empty() {
                        s.vaults = vaults;
                    }
                }
                "tag" => s.tag = Some(v.to_string()).filter(|t| !t.is_empty()),
                _ => {}
            }
        }
        s
    }
}

/// The account list as of the last Refresh.
#[derive(Serialize, Deserialize)]
pub struct Cache {
    /// Seconds since 1970 when the list was read from the secret store.
    pub saved: u64,
    pub accounts: Vec<Account>,
}

fn cache_path() -> PathBuf {
    dir().join("1password-accounts.json")
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Cache {
    pub fn load() -> Option<Cache> {
        serde_json::from_slice(&std::fs::read(cache_path()).ok()?).ok()
    }

    pub fn save(&self) -> Result<(), String> {
        let path = cache_path();
        std::fs::create_dir_all(dir()).map_err(|e| format!("cannot create {}: {e}", dir().display()))?;
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self).map_err(|e| e.to_string())?)
            .map_err(|e| format!("cannot write {}: {e}", tmp.display()))?;
        std::fs::rename(&tmp, &path).map_err(|e| format!("cannot replace {}: {e}", path.display()))
    }
}

/// "just now", "5 min ago", "3 h ago", "2 days ago".
pub fn age(saved: u64, now: u64) -> String {
    let s = now.saturating_sub(saved);
    match s {
        0..=59 => "just now".into(),
        60..=3599 => format!("{} min ago", s / 60),
        3600..=172_799 => format!("{} h ago", s / 3600),
        _ => format!("{} days ago", s / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings() {
        let s = Settings::parse("# comment\nop = C:\\bin\\op.exe\nvaults = Work, Other\n");
        assert_eq!(s.op, "C:\\bin\\op.exe");
        assert_eq!(s.vaults, vec!["Work", "Other"]);
        assert_eq!(s.tag.as_deref(), Some("oracle"));
        assert_eq!(Settings::parse("tag=").tag, None);
        assert_eq!(Settings::parse("tag = db").tag.as_deref(), Some("db"));
        let d = Settings::parse("");
        assert_eq!((d.op.as_str(), d.vaults.len()), ("op.exe", 0));
    }

    #[test]
    fn cache_roundtrip_and_age() {
        let mut a = Account::new("v1/a1".into(), "SALES DB".into(), "scott".into()).unwrap();
        a.proxies = vec!["APP_OWNER".into()];
        let json = serde_json::to_vec(&Cache { saved: 1, accounts: vec![a] }).unwrap();
        let back: Cache = serde_json::from_slice(&json).unwrap();
        assert_eq!(back.accounts[0].proxies, ["APP_OWNER"]);
        assert_eq!(back.accounts[0].parsed.db, "SALES");
        assert_eq!(age(100, 130), "just now");
        assert_eq!(age(0, 7200), "2 h ago");
        assert_eq!(age(0, 3 * 86_400), "3 days ago");
    }
}
