//! The logon table: one row per way to log on, sorted by database, user, proxy schema.

use crate::naming::logon_user;
use crate::store::Account;

pub const COLUMNS: [(&str, i32); 4] = [("Database", 120), ("User", 190), ("Proxy to", 110), ("1Password item", 190)];

/// One logon: an account directly, or proxied into `proxy`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub account: usize,
    pub proxy: Option<String>,
}

impl Row {
    /// Stable identity across refreshes, to keep the selection.
    pub fn key(&self, accounts: &[Account]) -> String {
        format!("{}|{}", accounts[self.account].key, self.proxy.as_deref().unwrap_or(""))
    }

    /// Cell texts, in COLUMNS order.
    pub fn cells(&self, accounts: &[Account]) -> [String; 4] {
        let a = &accounts[self.account];
        [
            a.parsed.db.clone(),
            logon_user(&a.username_hint, self.proxy.as_deref()),
            self.proxy.clone().unwrap_or_default(),
            a.title.clone(),
        ]
    }

    /// What the search box matches against.
    pub fn search_text(&self, accounts: &[Account]) -> String {
        self.cells(accounts).join(" ")
    }
}

/// Every logon the accounts offer, sorted by database, then user, then proxy (direct first).
pub fn rows_of(accounts: &[Account]) -> Vec<Row> {
    let mut rows = Vec::new();
    for (i, a) in accounts.iter().enumerate() {
        rows.push(Row { account: i, proxy: None });
        // An account proxies into whatever its `proxies` field lists; SYS never proxies.
        if !a.username_hint.eq_ignore_ascii_case("sys") {
            rows.extend(a.proxies.iter().map(|p| Row { account: i, proxy: Some(p.clone()) }));
        }
    }
    rows.sort_by_key(|r| {
        let a = &accounts[r.account];
        (
            a.parsed.db.to_lowercase(),
            a.username_hint.to_lowercase(),
            r.proxy.clone().unwrap_or_default().to_lowercase(),
            a.title.to_lowercase(),
        )
    });
    rows
}

/// Replace the accounts of database `db` with `fresh` (a one-database refresh).
pub fn merge_db(mut accounts: Vec<Account>, db: &str, fresh: Vec<Account>) -> Vec<Account> {
    accounts.retain(|a| !a.parsed.db.eq_ignore_ascii_case(db));
    accounts.extend(fresh);
    accounts
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acct(key: &str, title: &str, user: &str, proxies: &[&str]) -> Account {
        let mut a = Account::new(key.into(), title.into(), user.into()).unwrap();
        a.proxies = proxies.iter().map(|s| s.to_string()).collect();
        a
    }

    #[test]
    fn rows_sorted_and_marked() {
        let accounts = vec![
            acct("v/3", "SALES DB SYS", "sys", &[]),
            acct("v/1", "SALES DB", "scott", &["APP_SEC", "APP_OWNER"]),
            acct("v/2", "HR DB", "scott", &["HR_APP"]),
            acct("v/4", "SALES DB API_USER", "api_user", &[]),
            acct("v/5", "SALES DB SYS2", "SYS", &["NEVER"]),
        ];
        let rows = rows_of(&accounts);
        let users: Vec<String> = rows.iter().map(|r| format!("{} {}", r.cells(&accounts)[0], r.cells(&accounts)[1])).collect();
        assert_eq!(
            users,
            [
                "HR scott",
                "HR scott[HR_APP]",
                "SALES api_user",
                "SALES scott",
                "SALES scott[APP_OWNER]",
                "SALES scott[APP_SEC]",
                "SALES sys",
                "SALES SYS", // SYS never proxies, even with the field
            ]
        );
        assert_eq!(rows[4].cells(&accounts)[2], "APP_OWNER");
        assert_eq!(rows[3].cells(&accounts)[2], "");
        assert!(rows[4].search_text(&accounts).contains("SALES DB"));
    }

    #[test]
    fn refresh_one_database() {
        let accounts = vec![acct("v/1", "SALES DB", "scott", &[]), acct("v/2", "HR DB", "scott", &[])];
        let fresh = vec![acct("v/1", "SALES DB", "scott", &["APP_OWNER"]), acct("v/9", "SALES DB SYS", "sys", &[])];
        let merged = merge_db(accounts, "sales", fresh);
        assert_eq!(merged.len(), 3);
        assert!(merged.iter().any(|a| a.title == "HR DB"));
        assert_eq!(merged.iter().find(|a| a.key == "v/1").unwrap().proxies, ["APP_OWNER"]);
    }
}
