//! The URL a KeePassXC entry carries to describe its Oracle logon:
//!
//!   oracle://<user>@<DB>?proxies=<SCHEMA>,<SCHEMA>
//!
//! `<DB>` is the TNS alias; `proxies` (optional) lists the schemas the user proxies into,
//! comma-separated, spaces and empty entries ignored. Percent-escapes (`%40` for `@`) are
//! decoded in the user and the database.

use plsqldev_core::store::split_schemas;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OracleUrl {
    pub user: String,
    pub db: String,
    pub proxies: Vec<String>,
}

const SCHEME: &str = "oracle://";

pub fn parse(url: &str) -> Option<OracleUrl> {
    let url = url.trim();
    let rest = url.get(..SCHEME.len()).filter(|s| s.eq_ignore_ascii_case(SCHEME)).map(|_| &url[SCHEME.len()..])?;
    let (auth, query) = rest.split_once('?').unwrap_or((rest, ""));
    let (user, db) = auth.trim_end_matches('/').rsplit_once('@')?;
    let (user, db) = (decode(user), decode(db));
    if user.trim().is_empty() || db.trim().is_empty() {
        return None;
    }
    let proxies = query
        .split('&')
        .filter_map(|kv| kv.split_once('='))
        .filter(|(k, _)| k.eq_ignore_ascii_case("proxies"))
        .flat_map(|(_, v)| split_schemas(&decode(v)))
        .fold(Vec::new(), |mut acc, s| {
            if !acc.contains(&s) {
                acc.push(s);
            }
            acc
        });
    Some(OracleUrl { user: user.trim().to_string(), db: db.trim().to_string(), proxies })
}

/// Build the URL for an account (used by the importer).
pub fn format(user: &str, db: &str, proxies: &[String]) -> String {
    let mut url = format!("{SCHEME}{}@{}", encode(user), encode(db));
    if !proxies.is_empty() {
        url.push_str("?proxies=");
        url.push_str(&proxies.join(","));
    }
    url
}

fn decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            let hex = std::str::from_utf8(&b[i + 1..i + 3]).ok().and_then(|h| u8::from_str_radix(h, 16).ok());
            if let Some(v) = hex {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(if b[i] == b'+' { b' ' } else { b[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn encode(s: &str) -> String {
    s.bytes()
        .map(|c| match c {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'_' | b'-' | b'.' | b'$' | b'#' => (c as char).to_string(),
            _ => format!("%{c:02X}"),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses() {
        assert_eq!(
            parse("oracle://scott@SALES?proxies=APP_OWNER, app_sec,,ETL"),
            Some(OracleUrl { user: "scott".into(), db: "SALES".into(), proxies: vec!["APP_OWNER".into(), "APP_SEC".into(), "ETL".into()] })
        );
        assert_eq!(parse("ORACLE://sys@HR").unwrap().proxies, Vec::<String>::new());
        assert_eq!(parse("oracle://a%40b@my_db/").unwrap().user, "a@b");
        assert_eq!(parse("https://example.com"), None);
        assert_eq!(parse("oracle://SALES"), None);
        assert_eq!(parse("oracle://@SALES"), None);
    }

    #[test]
    fn round_trip() {
        let p = vec!["APP_OWNER".to_string(), "APP_SEC".to_string()];
        let url = format("scott", "SALES", &p);
        assert_eq!(url, "oracle://scott@SALES?proxies=APP_OWNER,APP_SEC");
        let back = parse(&url).unwrap();
        assert_eq!((back.user.as_str(), back.db.as_str(), back.proxies), ("scott", "SALES", p));
        assert_eq!(parse(&format("a@b c", "DB", &[])).unwrap().user, "a@b c");
    }
}
