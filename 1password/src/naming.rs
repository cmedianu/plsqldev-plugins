//! How an account item's title maps to an Oracle logon.
//!
//! Titles follow this convention:
//! - `<DB> DB`          your own login on database `<DB>`; may proxy into a schema
//! - `<DB> DB <SCHEMA>` a schema with its own password; connects directly
//!
//! `<DB>` is also the TNS alias, resolved by tnsnames.ora.

/// The parts of an account title.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Title {
    pub db: String,
    pub schema: Option<String>,
}

pub fn parse_title(title: &str) -> Option<Title> {
    let (db, rest) = title.trim().split_once(' ')?;
    let rest = rest.trim();
    let schema = if rest == "DB" {
        None
    } else {
        let s = rest.strip_prefix("DB ")?.trim();
        if s.is_empty() {
            return None;
        }
        Some(s.to_string())
    };
    if db.is_empty() {
        return None;
    }
    Some(Title { db: db.to_string(), schema })
}

/// The default "connect as" for a username: SYS must log on as SYSDBA.
pub fn default_connect_as(username: &str) -> ConnectAs {
    if username.eq_ignore_ascii_case("sys") {
        ConnectAs::SysDba
    } else {
        ConnectAs::Normal
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ConnectAs {
    Normal,
    SysDba,
    SysOper,
}

impl ConnectAs {
    pub const ALL: [ConnectAs; 3] = [ConnectAs::Normal, ConnectAs::SysDba, ConnectAs::SysOper];

    /// The value IDE_SetConnectionAs expects; anything but SYSDBA/SYSOPER means normal.
    pub fn ide_value(self) -> &'static str {
        match self {
            ConnectAs::Normal => "NORMAL",
            ConnectAs::SysDba => "SYSDBA",
            ConnectAs::SysOper => "SYSOPER",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            ConnectAs::Normal => "Normal",
            ConnectAs::SysDba => "SYSDBA",
            ConnectAs::SysOper => "SYSOPER",
        }
    }
}

/// The username to log on with: `user[SCHEMA]` for a proxy logon.
pub fn logon_user(username: &str, proxy: Option<&str>) -> String {
    match proxy.map(str::trim).filter(|p| !p.is_empty()) {
        Some(p) => format!("{username}[{}]", p.to_ascii_uppercase()),
        None => username.to_string(),
    }
}

/// Case-insensitive match of every whitespace-separated word of `query` somewhere in `text`.
pub fn matches(query: &str, text: &str) -> bool {
    let text = text.to_lowercase();
    query.split_whitespace().all(|w| text.contains(&w.to_lowercase()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles() {
        assert_eq!(parse_title("SALES DB"), Some(Title { db: "SALES".into(), schema: None }));
        assert_eq!(
            parse_title("SALES DB API_USER"),
            Some(Title { db: "SALES".into(), schema: Some("API_USER".into()) })
        );
        assert_eq!(
            parse_title("HR DB APEX ADMIN"),
            Some(Title { db: "HR".into(), schema: Some("APEX ADMIN".into()) })
        );
        assert_eq!(
            parse_title("SALES DB APEX_220200 "),
            Some(Title { db: "SALES".into(), schema: Some("APEX_220200".into()) })
        );
        assert_eq!(parse_title("JIRA PROD DB"), None);
        assert_eq!(parse_title("MYADB Oracle ADB"), None);
        assert_eq!(parse_title("SALES"), None);
        assert_eq!(parse_title("SALES DBX"), None);
    }

    #[test]
    fn proxy_rules() {
        assert_eq!(logon_user("scott", Some(" app_owner ")), "scott[APP_OWNER]");
        assert_eq!(logon_user("scott", Some("")), "scott");
        assert_eq!(logon_user("sys", None), "sys");
        assert_eq!(default_connect_as("SYS"), ConnectAs::SysDba);
        assert_eq!(default_connect_as("sa_api"), ConnectAs::Normal);
    }

    #[test]
    fn search() {
        assert!(matches("sales sys", "SALES DB SYS  sys"));
        assert!(matches("", "anything"));
        assert!(!matches("hr", "SALES DB"));
    }
}
