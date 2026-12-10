//! Files a plug-in keeps in %APPDATA%\plsqldev-plugins\: its settings (`<plug-in>.ini`, optional)
//! and its account cache (`<plug-in>-accounts.json`). Neither holds a secret.

use crate::store::Account;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("plsqldev-plugins")
}

/// `key=value` lines of a settings file in dir(); `#` and `;` start comments. Keys are lower-cased,
/// values trimmed. A missing file reads as empty.
pub fn read_ini(file: &str) -> Vec<(String, String)> {
    parse_ini(&std::fs::read_to_string(dir().join(file)).unwrap_or_default())
}

pub fn parse_ini(text: &str) -> Vec<(String, String)> {
    text.lines()
        .map(str::trim)
        .filter(|l| !l.starts_with('#') && !l.starts_with(';'))
        .filter_map(|l| l.split_once('='))
        .map(|(k, v)| (k.trim().to_ascii_lowercase(), v.trim().to_string()))
        .collect()
}

/// The account list as of the last refresh.
#[derive(Serialize, Deserialize)]
pub struct Cache {
    /// Seconds since 1970 when the list was read from the secret store.
    pub saved: u64,
    pub accounts: Vec<Account>,
}

pub fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

impl Cache {
    pub fn load(file: &str) -> Option<Cache> {
        serde_json::from_slice(&std::fs::read(dir().join(file)).ok()?).ok()
    }

    pub fn save(&self, file: &str) -> Result<(), String> {
        let path = dir().join(file);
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
    fn ini() {
        let kv = parse_ini("# comment\n Op = C:\\bin\\x.exe \n; other\nvaults = Work, Other\nnoequals\n");
        assert_eq!(kv, [("op".to_string(), "C:\\bin\\x.exe".to_string()), ("vaults".into(), "Work, Other".into())]);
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
