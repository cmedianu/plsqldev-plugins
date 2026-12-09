//! The 1Password backend: runs the Windows 1Password CLI (`op.exe`) without a console window.
//! Unlocking is left to the 1Password desktop app integration (Windows Hello).
//!
//! Two item shapes become accounts:
//! - Login or Database items titled `<DB> DB` / `<DB> DB <SCHEMA>` (see naming.rs): one account
//!   each, `<DB>` is the TNS alias. Listing them needs no extra call.
//! - Database items tagged `oracle` with any other title, e.g. "MYADB Oracle ADB": every
//!   section holding a username is an account, and so is the item's own username unless a
//!   section repeats it. The TNS alias is the item's `alias` field, else `server:port/database`
//!   (EZConnect). Each such item costs one `op item get` when the list loads.
//!
//! Account keys: `<vault id>/<item id>` or `<vault id>/<item id>#<section id>` (`#` alone =
//! the item's own username/password).

use crate::store::{split_schemas, Account, Password, Secret, Store};
use serde::Deserialize;
use std::process::{Command, Stdio};

pub struct OnePassword {
    pub op: String,
    pub vaults: Vec<String>,
    /// List only items with this tag (None: every item).
    pub tag: Option<String>,
}

#[derive(Deserialize)]
struct ListedItem {
    id: String,
    title: String,
    category: String,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    additional_information: String,
    vault: VaultRef,
}

#[derive(Deserialize)]
struct VaultRef {
    id: String,
}

#[derive(Deserialize)]
struct FullItem {
    #[serde(default)]
    title: String,
    #[serde(default)]
    sections: Vec<Section>,
    #[serde(default)]
    fields: Vec<Field>,
}

#[derive(Deserialize)]
struct Section {
    id: String,
    #[serde(default)]
    label: Option<String>,
}

#[derive(Deserialize)]
struct Field {
    #[serde(default)]
    id: String,
    #[serde(default)]
    label: String,
    #[serde(default)]
    purpose: String,
    #[serde(default)]
    section: Option<SectionRef>,
    #[serde(default)]
    value: Option<String>,
}

#[derive(Deserialize)]
struct SectionRef {
    id: String,
}

impl Field {
    fn section_id(&self) -> Option<&str> {
        self.section.as_ref().map(|s| s.id.as_str())
    }

    fn is(&self, name: &str, purpose: &str) -> bool {
        self.id == name || self.label == name || (!purpose.is_empty() && self.purpose == purpose)
    }

    fn text(&self) -> String {
        self.value.clone().unwrap_or_default()
    }
}

impl FullItem {
    /// Value of a field in `section` (None = outside any section).
    fn get(&self, section: Option<&str>, name: &str, purpose: &str) -> String {
        self.fields
            .iter()
            .find(|f| f.section_id() == section && f.is(name, purpose))
            .map(Field::text)
            .unwrap_or_default()
    }
}

impl OnePassword {
    /// `item list` arguments: optionally one vault, and the tag filter when one is set.
    fn list_args<'a>(&'a self, vault: Option<&'a str>) -> Vec<&'a str> {
        let mut args = vec!["item", "list", "--format", "json"];
        if let Some(v) = vault {
            args.extend(["--vault", v]);
        }
        if let Some(t) = &self.tag {
            args.extend(["--tags", t.as_str()]);
        }
        args
    }

    /// The tag that marks a multi-account Database item.
    fn expand_tag(&self) -> &str {
        self.tag.as_deref().unwrap_or(crate::config::DEFAULT_TAG)
    }

    fn run(&self, args: &[&str]) -> Result<Vec<u8>, String> {
        let mut cmd = Command::new(&self.op);
        cmd.args(args).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        #[cfg(windows)]
        {
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            cmd.creation_flags(CREATE_NO_WINDOW);
        }
        let out = cmd.output().map_err(|e| {
            format!("could not start {} ({e}). Is the 1Password CLI installed and on the PATH?", self.op)
        })?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let line = err.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("no error text");
            return Err(format!("op {} failed: {}", args.first().unwrap_or(&""), strip_op_prefix(line)));
        }
        Ok(out.stdout)
    }
}

/// op prefixes errors with "[ERROR] 2026/12/09 15:08:41 "; drop that for the message box.
fn strip_op_prefix(line: &str) -> &str {
    match line.strip_prefix("[ERROR] ") {
        Some(rest) => rest.splitn(3, ' ').nth(2).unwrap_or(rest),
        None => line,
    }
}

/// Accounts named by the title convention, plus (vault id, item id) of tagged Database items
/// to expand. Keys use the vault id, so items with the same title in two vaults stay apart.
/// Multi-account items must carry `tag`.
pub fn parse_list(json: &[u8], tag: &str) -> Result<(Vec<Account>, Vec<(String, String)>), String> {
    let items: Vec<ListedItem> =
        serde_json::from_slice(json).map_err(|e| format!("unexpected op item list output: {e}"))?;
    let mut accounts = Vec::new();
    let mut expand = Vec::new();
    for i in items {
        if !matches!(i.category.as_str(), "DATABASE" | "LOGIN") {
            continue;
        }
        let tagged = i.tags.iter().any(|t| t.eq_ignore_ascii_case(tag));
        let vault = i.vault.id;
        match Account::new(format!("{vault}/{}", i.id), i.title, i.additional_information) {
            Some(a) => accounts.push(a),
            None if i.category == "DATABASE" && tagged => expand.push((vault, i.id)),
            None => {}
        }
    }
    Ok((accounts, expand))
}

/// The accounts of one tagged Database item (see the module comment).
pub fn parse_sectioned(vault: &str, id: &str, json: &[u8]) -> Result<Vec<Account>, String> {
    let item: FullItem =
        serde_json::from_slice(json).map_err(|e| format!("unexpected op item get output: {e}"))?;
    let alias = item.get(None, "alias", "");
    let db = if !alias.is_empty() {
        alias
    } else {
        let (host, port, service) = (item.get(None, "hostname", ""), item.get(None, "port", ""), item.get(None, "database", ""));
        if host.is_empty() || service.is_empty() {
            return Ok(Vec::new()); // nothing to connect to
        }
        if port.is_empty() { format!("{host}/{service}") } else { format!("{host}:{port}/{service}") }
    };
    let mut accounts = Vec::new();
    let mut section_users = Vec::new();
    for s in &item.sections {
        let user = item.get(Some(&s.id), "username", "");
        if user.is_empty() {
            continue;
        }
        let label = s.label.clone().filter(|l| !l.is_empty()).unwrap_or_else(|| s.id.clone());
        section_users.push(user.to_lowercase());
        let mut a = Account::with_db(
            format!("{vault}/{id}#{}", s.id),
            format!("{} / {label}", item.title),
            db.clone(),
            Some(label),
            user,
        );
        a.proxies = split_schemas(&item.get(Some(&s.id), PROXY_FIELD, ""));
        accounts.push(a);
    }
    let own = item.get(None, "username", "USERNAME");
    if !own.is_empty() && !section_users.contains(&own.to_lowercase()) {
        let mut a = Account::with_db(format!("{vault}/{id}#"), item.title.clone(), db, None, own);
        a.proxies = split_schemas(&item.get(None, PROXY_FIELD, ""));
        accounts.push(a);
    }
    Ok(accounts)
}

/// Username and password of one account; `section` as in the account key.
pub fn parse_secret(json: &[u8], section: Option<&str>) -> Result<Secret, String> {
    let item: FullItem =
        serde_json::from_slice(json).map_err(|e| format!("unexpected op item get output: {e}"))?;
    let username = item.get(section, "username", "USERNAME");
    let password = Password::new(item.get(section, "password", "PASSWORD"));
    if username.is_empty() || password.is_empty() {
        return Err("the item has no username or no password".into());
    }
    Ok(Secret { username, password })
}

/// Username and `proxies` field of an own-login item (outside any section). `op item list`
/// gives a Database item no username, so this read supplies it.
pub fn parse_own(json: &[u8]) -> Result<(String, Vec<String>), String> {
    let item: FullItem =
        serde_json::from_slice(json).map_err(|e| format!("unexpected op item get output: {e}"))?;
    Ok((item.get(None, "username", "USERNAME"), split_schemas(&item.get(None, PROXY_FIELD, ""))))
}

/// Text field listing the schemas an account proxies into, comma-separated.
const PROXY_FIELD: &str = "proxies";

fn split_key(key: &str) -> Result<(&str, &str, Option<&str>), String> {
    let (vault, rest) = key.split_once('/').ok_or("bad account key")?;
    Ok(match rest.split_once('#') {
        Some((id, s)) => (vault, id, Some(s).filter(|s| !s.is_empty())),
        None => (vault, rest, None),
    })
}

impl Store for OnePassword {
    fn name(&self) -> &str {
        "1Password"
    }

    fn list(&self, db: Option<&str>, progress: &mut dyn FnMut(String)) -> Result<Vec<Account>, String> {
        let mut accounts = Vec::new();
        let mut expand = Vec::new();
        if self.vaults.is_empty() {
            progress("Listing all vaults...".into());
            let out = self.run(&self.list_args(None))?;
            let (a, e) = parse_list(&out, self.expand_tag())?;
            accounts.extend(a);
            expand.extend(e);
        }
        for vault in &self.vaults {
            progress(format!("Listing the {vault} vault..."));
            let out = self.run(&self.list_args(Some(vault)))?;
            let (a, e) = parse_list(&out, self.expand_tag())?;
            accounts.extend(a);
            expand.extend(e);
        }
        let wanted = |a: &Account| db.map_or(true, |d| a.parsed.db.eq_ignore_ascii_case(d));
        accounts.retain(|a| wanted(a));
        // Own logins ('<DB> DB'): one call each for the username and the `proxies` field. (Schema items
        // '<DB> DB <SCHEMA>' are not read, to keep a refresh to one call per database.)
        let own: Vec<usize> = (0..accounts.len()).filter(|&i| accounts[i].parsed.schema.is_none()).collect();
        for (n, &i) in own.iter().enumerate() {
            progress(format!("Reading proxies of {} ({}/{})...", accounts[i].title, n + 1, own.len()));
            let (vault, id, _) = split_key(&accounts[i].key)?;
            let out = self.run(&["item", "get", id, "--vault", vault, "--format", "json"])?;
            let (user, proxies) = parse_own(&out)?;
            if !user.is_empty() {
                accounts[i].username_hint = user;
            }
            accounts[i].proxies = proxies;
        }
        for (n, (vault, id)) in expand.iter().enumerate() {
            progress(format!("Reading multi-account item {}/{}...", n + 1, expand.len()));
            let out = self.run(&["item", "get", id, "--vault", vault, "--format", "json"])?;
            // The database of a multi-account item is known only once it is read.
            accounts.extend(parse_sectioned(vault, id, &out)?.into_iter().filter(|a| wanted(a)));
        }
        accounts.sort_by(|a, b| a.title.to_lowercase().cmp(&b.title.to_lowercase()));
        Ok(accounts)
    }

    fn secret(&self, account: &Account) -> Result<Secret, String> {
        let (vault, id, section) = split_key(&account.key)?;
        let out = self.run(&["item", "get", id, "--vault", vault, "--format", "json", "--reveal"])?;
        // The JSON holds the password; parse it, then wipe the buffer.
        let result = parse_secret(&out, section);
        drop(Password::from_bytes(out));
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_filters_and_parses() {
        let json = br#"[
          {"id":"a1","title":"SALES DB","category":"DATABASE","additional_information":"scott","vault":{"id":"v1"}},
          {"id":"a2","title":"SALES DB SYS","category":"LOGIN","additional_information":"sys","vault":{"id":"v1"}},
          {"id":"a3","title":"BUG TRACKER DB","category":"LOGIN","vault":{"id":"v1"}},
          {"id":"a4","title":"SALES DB Notes","category":"SECURE_NOTE","vault":{"id":"v1"}},
          {"id":"a5","title":"MYADB Oracle ADB","category":"DATABASE","tags":["oracle"],"vault":{"id":"v1"}},
          {"id":"a6","title":"Some Postgres","category":"DATABASE","vault":{"id":"v1"}}
        ]"#;
        let (accounts, expand) = parse_list(json, "oracle").unwrap();
        assert_eq!(accounts.len(), 2);
        assert_eq!(accounts[0].key, "v1/a1");
        assert_eq!(accounts[1].parsed.schema.as_deref(), Some("SYS"));
        assert_eq!(accounts[1].display(None), "SALES DB SYS\tsys");
        // a Database item lists no username: a schema item falls back to its schema
        let db = br#"[{"id":"b1","title":"SALES DB SYS","category":"DATABASE","tags":["oracle"],"vault":{"id":"v1"}}]"#;
        assert_eq!(parse_list(db, "oracle").unwrap().0[0].username_hint, "SYS");
        assert_eq!(accounts[0].display(Some("APP_OWNER")), "SALES DB \u{2192} APP_OWNER\tscott[APP_OWNER]");
        assert_eq!(expand, vec![("v1".to_string(), "a5".to_string())]);
    }

    const MYADB: &[u8] = br#"{
      "title": "MYADB Oracle ADB",
      "sections": [{"id":"admin","label":"admin"},{"id":"cm","label":"cm"},{"id":"connect","label":"connect"},
                   {"id":"sh","label":"sh"}],
      "fields": [
        {"id":"alias","label":"alias","value":"myadb_medium"},
        {"id":"username","label":"username","value":"cm"},
        {"id":"password","label":"password","value":"pw-cm"},
        {"id":"h1","label":"host","section":{"id":"connect"},"value":"adb.example"},
        {"id":"u1","label":"username","section":{"id":"admin"},"value":"admin"},
        {"id":"p1","label":"password","section":{"id":"admin"},"value":"pw-admin"},
        {"id":"u2","label":"username","section":{"id":"cm"},"value":"cm"},
        {"id":"p2","label":"password","section":{"id":"cm"},"value":"pw-cm"},
        {"id":"u3","label":"username","section":{"id":"sh"},"value":"sh"},
        {"id":"p3","label":"password","section":{"id":"sh"},"value":"pw-sh"}
      ]}"#;

    #[test]
    fn sectioned_item_accounts() {
        let a = parse_sectioned("v1", "x1", MYADB).unwrap();
        let titles: Vec<_> = a.iter().map(|a| a.title.as_str()).collect();
        // the item's own 'cm' login is not repeated: the cm section has it
        assert_eq!(titles, ["MYADB Oracle ADB / admin", "MYADB Oracle ADB / cm", "MYADB Oracle ADB / sh"]);
        assert!(a.iter().all(|a| a.parsed.db == "myadb_medium"));
        assert_eq!(a[2].key, "v1/x1#sh");
        assert_eq!(a[0].username_hint, "admin");
    }

    #[test]
    fn sectioned_secret_and_ezconnect() {
        let s = parse_secret(MYADB, Some("sh")).unwrap();
        assert_eq!(s.username, "sh");
        assert_eq!(parse_secret(MYADB, None).unwrap().username, "cm");
        let ez = br#"{"title":"X","fields":[{"id":"hostname","value":"h"},{"id":"port","value":"1522"},
                     {"id":"database","value":"svc"},{"id":"username","value":"u"}]}"#;
        let a = parse_sectioned("V", "i", ez).unwrap();
        assert_eq!((a.len(), a[0].parsed.db.as_str(), a[0].key.as_str()), (1, "h:1522/svc", "V/i#"));
    }

    #[test]
    fn secret_from_database_and_login_items() {
        let db = br#"{"fields":[{"id":"username","value":"scott"},{"id":"password","value":"pw1"}]}"#;
        let s = parse_secret(db, None).unwrap();
        assert_eq!(s.username, "scott");
        let login = br#"{"fields":[{"id":"x","purpose":"USERNAME","value":"sys"},{"id":"y","purpose":"PASSWORD","value":"pw2"}]}"#;
        assert_eq!(parse_secret(login, None).unwrap().username, "sys");
        assert!(parse_secret(br#"{"fields":[{"id":"username","value":"u"}]}"#, None).is_err());
    }

    #[test]
    fn proxies_field() {
        let own = br#"{"fields":[{"id":"abc","label":"proxies","value":"APP_OWNER, APP_SEC"}]}"#;
        assert_eq!(parse_own(own).unwrap().1, ["APP_OWNER", "APP_SEC"]);
        assert!(parse_own(br#"{"fields":[]}"#).unwrap().1.is_empty());
        let db = br#"{"fields":[{"id":"username","label":"username","value":"scott"},{"label":"proxies","value":"HR_APP"}]}"#;
        assert_eq!(parse_own(db).unwrap(), ("scott".to_string(), vec!["HR_APP".to_string()]));
        let sec = br#"{"title":"T","sections":[{"id":"cm","label":"cm"}],"fields":[{"id":"alias","value":"a"},
          {"label":"username","section":{"id":"cm"},"value":"cm"},{"label":"proxies","section":{"id":"cm"},"value":"SH"}]}"#;
        assert_eq!(parse_sectioned("V", "i", sec).unwrap()[0].proxies, ["SH"]);
    }

    #[test]
    fn op_error_prefix() {
        assert_eq!(
            strip_op_prefix("[ERROR] 2026/12/09 15:08:41 could not get item"),
            "could not get item"
        );
        assert_eq!(strip_op_prefix("plain"), "plain");
    }
}
