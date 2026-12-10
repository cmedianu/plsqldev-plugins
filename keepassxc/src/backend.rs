//! The KeePassXC secret store: lists entries whose URL is an `oracle://` URL (see url.rs) and
//! reads one entry's login and password on connect.
//!
//! Each call starts `keepassxc-proxy` for a short session. The first time (or for a database the
//! plug-in has not met), KeePassXC asks the user to approve and name the connection; the
//! association is kept in association.rs. Reading a password may make KeePassXC ask to allow
//! access to that entry (with a Remember option).

use crate::association;
use crate::protocol::{Association, ListedEntry, Session};
use crate::url;
use plsqldev_core::naming::parse_title;
use plsqldev_core::store::{Account, Password, Secret, Store};

pub struct KeePassXc {
    pub proxy: String,
}

/// An entry's account, if its URL describes an Oracle logon.
pub fn account_of(e: &ListedEntry) -> Option<Account> {
    let u = url::parse(&e.url)?;
    let schema = parse_title(&e.title).and_then(|t| t.schema);
    let title = if e.title.trim().is_empty() { format!("{} {}", u.db, u.user) } else { e.title.clone() };
    let mut a = Account::with_db(e.uuid.clone(), title, u.db, schema, u.user);
    a.proxies = u.proxies;
    Some(a)
}

/// Turn KeePassXC's error texts into advice.
fn explain(e: String) -> String {
    let l = e.to_lowercase();
    if l.contains("not opened") || l.contains("locked") {
        "KeePassXC's database is locked: unlock it in KeePassXC, then try again.".into()
    } else if l.contains("access to all entries is denied") {
        "KeePassXC does not allow listing entries: in KeePassXC, Tools > Settings > Browser Integration > Advanced, \
         tick 'Allow limited access to all entries in connected databases'."
            .into()
    } else if l.contains("proxy closed") || l.contains("could not start") || l.contains("no public key") {
        format!("Could not reach KeePassXC ({e}). Is it running, with browser integration enabled?")
    } else {
        e
    }
}

impl KeePassXc {
    /// A session with a working association, creating one (user approves in KeePassXC) if none
    /// of the stored ones is known to the open database.
    fn open(&self, progress: &mut dyn FnMut(String)) -> Result<(Session, Vec<Association>), String> {
        progress("Connecting to KeePassXC...".into());
        let mut s = Session::connect(&self.proxy).map_err(explain)?;
        let mut stored = association::load();
        let mut known = None;
        for (i, a) in stored.iter().enumerate() {
            match s.test_associate(a) {
                Ok(()) => {
                    known = Some(i);
                    break;
                }
                Err(e) if e.to_lowercase().contains("not opened") => return Err(explain(e)),
                Err(_) => {}
            }
        }
        if known.is_none() {
            progress("Approve the connection in KeePassXC and give it a name (e.g. plsqldev)...".into());
            let a = s.associate().map_err(explain)?;
            stored.push(a);
            association::save(&stored)?;
        }
        Ok((s, stored))
    }
}

impl Store for KeePassXc {
    fn name(&self) -> &str {
        "KeePassXC"
    }

    fn list(&self, db: Option<&str>, progress: &mut dyn FnMut(String)) -> Result<Vec<Account>, String> {
        let (mut s, _) = self.open(progress)?;
        progress("Listing entries...".into());
        let entries = s.database_entries().map_err(explain)?;
        Ok(entries
            .iter()
            .filter_map(account_of)
            .filter(|a| db.map_or(true, |d| a.parsed.db.eq_ignore_ascii_case(d)))
            .collect())
    }

    fn secret(&self, account: &Account) -> Result<Secret, String> {
        let (mut s, keys) = self.open(&mut |_| {})?;
        let (login, password) = s.login_by_uuid(&keys, &account.key).map_err(explain)?;
        let password = Password::new(password);
        let username = if login.is_empty() { account.username_hint.clone() } else { login };
        if username.is_empty() || password.is_empty() {
            return Err("the KeePassXC entry has no username or no password".into());
        }
        Ok(Secret { username, password })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(title: &str, url: &str) -> ListedEntry {
        ListedEntry { title: title.into(), uuid: "u1".into(), url: url.into() }
    }

    #[test]
    fn entries_to_accounts() {
        let a = account_of(&entry("SALES DB", "oracle://scott@SALES?proxies=APP_OWNER,APP_SEC")).unwrap();
        assert_eq!((a.key.as_str(), a.parsed.db.as_str(), a.username_hint.as_str()), ("u1", "SALES", "scott"));
        assert_eq!(a.parsed.schema, None);
        assert_eq!(a.proxies, ["APP_OWNER", "APP_SEC"]);
        let s = account_of(&entry("SALES DB SYS", "oracle://SYS@SALES")).unwrap();
        assert_eq!((s.parsed.schema.as_deref(), s.username_hint.as_str()), (Some("SYS"), "SYS"));
        let free = account_of(&entry("Reporting login", "oracle://rpt@DWH_HIGH")).unwrap();
        assert_eq!((free.title.as_str(), free.parsed.db.as_str()), ("Reporting login", "DWH_HIGH"));
        assert!(account_of(&entry("Webmail", "https://mail.example.com")).is_none());
    }

    #[test]
    fn advice() {
        assert!(explain("KeePassXC error 1: Database not opened".into()).contains("locked"));
        assert!(explain("KeePassXC error 22: Access to all entries is denied".into()).contains("Allow limited access"));
    }
}
