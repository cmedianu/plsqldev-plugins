//! Where account credentials come from. The dialog talks only to [`Store`]; a backend for
//! another secret manager (opb through WSL, say) implements the same two calls.

use crate::naming::{parse_title, Title};

/// One account as listed: enough to show and pick it, no secret. Cached to disk as JSON.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Account {
    /// Backend-specific key used to fetch the secret (for 1Password: vault and item id).
    pub key: String,
    pub title: String,
    pub parsed: Title,
    /// Username as the backend lists it, if it does; the secret's username is authoritative.
    pub username_hint: String,
    /// Schemas this account proxies into (stored with the account; empty for direct ones).
    #[serde(default)]
    pub proxies: Vec<String>,
}

impl Account {
    /// An account named by the title convention. Without a username from the store, a schema
    /// account ('<DB> DB <SCHEMA>') logs on as its schema, so that stands in.
    pub fn new(key: String, title: String, username_hint: String) -> Option<Self> {
        let parsed = parse_title(&title)?;
        let username_hint = if username_hint.trim().is_empty() {
            parsed.schema.clone().unwrap_or_default()
        } else {
            username_hint
        };
        Some(Account { key, title, parsed, username_hint, proxies: Vec::new() })
    }

    /// An account whose database does not come from the title (e.g. a section of an item).
    pub fn with_db(key: String, title: String, db: String, schema: Option<String>, username_hint: String) -> Self {
        Account { key, title, parsed: Title { db, schema }, username_hint, proxies: Vec::new() }
    }

    /// Text shown in the list and searched by the filter box, for a logon with `proxy` or without.
    pub fn display(&self, proxy: Option<&str>) -> String {
        let user = match proxy {
            Some(p) => format!("{}[{p}]", self.username_hint),
            None => self.username_hint.clone(),
        };
        let title = match proxy {
            Some(p) => format!("{} \u{2192} {p}", self.title),
            None => self.title.clone(),
        };
        if user.is_empty() { title } else { format!("{title}\t{user}") }
    }
}

/// A password that is overwritten with zeros when dropped.
pub struct Password(Vec<u8>);

impl Password {
    pub fn new(s: String) -> Self {
        Password(s.into_bytes())
    }

    /// Take ownership of a buffer that holds secret bytes, so it is wiped on drop.
    pub fn from_bytes(b: Vec<u8>) -> Self {
        Password(b)
    }

    /// The password as a zero-terminated byte string for the IDE call. The copy wipes itself too.
    pub fn to_cstr(&self) -> Password {
        let mut v = Vec::with_capacity(self.0.len() + 1);
        v.extend(self.0.iter().filter(|&&b| b != 0));
        v.push(0);
        Password(v)
    }

    pub fn as_ptr(&self) -> *const u8 {
        self.0.as_ptr()
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|&b| b == 0)
    }
}

impl Drop for Password {
    fn drop(&mut self) {
        for b in self.0.iter_mut() {
            // Volatile so the compiler cannot drop the wipe as a dead store.
            unsafe { std::ptr::write_volatile(b, 0) };
        }
    }
}

pub struct Secret {
    pub username: String,
    pub password: Password,
}

pub trait Store: Send + Sync {
    /// Short name for messages, e.g. "1Password".
    fn name(&self) -> &str;
    /// All accounts with their proxy lists, or only those of database `db` (matched without
    /// regard to case). Slow: `progress` receives a line per step.
    fn list(&self, db: Option<&str>, progress: &mut dyn FnMut(String)) -> Result<Vec<Account>, String>;
    /// Username and password of one account.
    fn secret(&self, account: &Account) -> Result<Secret, String>;
}

/// Split a comma-separated list of schemas (" APP_OWNER , app_sec") into upper-case names;
/// spaces are ignored.
pub fn split_schemas(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for s in text.split(',') {
        let s = s.chars().filter(|c| !c.is_whitespace()).collect::<String>().to_ascii_uppercase();
        if !s.is_empty() && !out.contains(&s) {
            out.push(s);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schemas() {
        assert_eq!(split_schemas(" APP_OWNER , app_sec,ETL,, APP_OWNER "), ["APP_OWNER", "APP_SEC", "ETL"]);
        assert!(split_schemas("").is_empty());
    }
}
