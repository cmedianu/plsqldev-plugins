//! PL/SQL Developer plug-in: a banner along the top of the main window naming the database and
//! the user of the connection in use, coloured by environment (production red, development
//! green, ...).
//!
//! Which connection: that of the active child window (SQL, Test, Command window, ...), since
//! that is where the next statement runs; with no such window, the main connection (the one
//! the object browser uses). Which database belongs to which environment comes from
//! `banner.ini`.
//!
//! This crate holds the settings, the matching and the text (tested on any platform); the
//! window is in [`window`] and exists on Windows only. It has no ribbon button and no dialog,
//! so it writes its own exports instead of using `plsqldev_core::export_plugin!`.

#[cfg(windows)]
mod window;

use plsqldev_core::config::read_ini;

pub const SETTINGS_FILE: &str = "banner.ini";

/// Where on the title bar the label sits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// A group of databases sharing a banner label and colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Environment {
    /// The key in banner.ini, lower-case.
    pub name: String,
    /// First word of the banner; may be empty.
    pub label: String,
    /// Upper-cased database names; `*` stands for any run of characters, `?` for one.
    pub databases: Vec<String>,
    /// 0xRRGGBB.
    pub color: u32,
    pub text_color: u32,
}

/// What to show for a connection.
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Banner {
    pub text: String,
    pub color: u32,
    pub text_color: u32,
}

/// banner.ini. Every key that is not one of the fixed ones names an environment:
///
///   production=SALES,HR          databases of the environment "production"
///   development=*DEV,SCRATCH     `*` and `?` are wildcards; names match in any case
///   production.label=LIVE        optional: label (default: the name in capitals),
///   production.color=#D32F2F     background and
///   production.textcolor=#FFFFFF text colour, #RRGGBB
///
/// Environments are tried in file order; the first that lists the database wins. Colours
/// default by name: production red, test (qa, uat, staging, ...) orange, development green,
/// any other name blue. Fixed keys:
///
///   unlisted=show                show or hide: a banner for databases in no environment
///   unlisted.label=              its label (default none), unlisted.color, unlisted.textcolor
///   align=center                 left, center or right
///   height=0                     label height in pixels at 100 % scaling; 0 = title bar height
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    pub environments: Vec<Environment>,
    /// The banner for databases in no environment; None: no banner for those.
    pub unlisted: Option<Environment>,
    pub align: Align,
    pub height: i32,
}

pub const RED: u32 = 0xD3_2F_2F;
pub const ORANGE: u32 = 0xE6_51_00;
pub const GREEN: u32 = 0x2E_7D_32;
pub const BLUE: u32 = 0x15_65_C0;
pub const SLATE: u32 = 0x45_5A_64;
pub const WHITE: u32 = 0xFF_FF_FF;

/// The colour an environment gets from its name alone.
pub fn default_color(name: &str) -> u32 {
    match name {
        "production" | "prod" | "live" => RED,
        "test" | "qa" | "uat" | "staging" | "stage" | "acceptance" | "preprod" | "preproduction" => ORANGE,
        "development" | "dev" | "sandbox" | "local" => GREEN,
        _ => BLUE,
    }
}

fn unlisted() -> Environment {
    Environment { name: "unlisted".into(), label: String::new(), databases: Vec::new(), color: SLATE, text_color: WHITE }
}

impl Default for Settings {
    fn default() -> Self {
        Settings { environments: Vec::new(), unlisted: Some(unlisted()), align: Align::Center, height: 0 }
    }
}

impl Settings {
    pub fn load() -> Self {
        Self::from_pairs(read_ini(SETTINGS_FILE))
    }

    /// Values that do not parse leave the default in place.
    pub fn from_pairs(pairs: Vec<(String, String)>) -> Self {
        let mut s = Settings::default();
        let mut other = unlisted();
        let mut show_other = true;
        // First the environments, in file order, so that `name.color` may come before `name`.
        for (k, v) in &pairs {
            if k.is_empty() || k.contains('.') || matches!(k.as_str(), "align" | "height" | "unlisted") {
                continue;
            }
            let databases: Vec<String> =
                v.split(',').map(|n| n.trim().to_uppercase()).filter(|n| !n.is_empty()).collect();
            match s.environments.iter_mut().find(|e| e.name == *k) {
                Some(e) => e.databases.extend(databases),
                None => s.environments.push(Environment {
                    name: k.clone(),
                    label: k.to_uppercase(),
                    databases,
                    color: default_color(k),
                    text_color: WHITE,
                }),
            }
        }
        for (k, v) in pairs {
            match k.as_str() {
                "align" => {
                    s.align = match v.to_ascii_lowercase().as_str() {
                        "left" => Align::Left,
                        "right" => Align::Right,
                        "center" | "centre" => Align::Center,
                        _ => s.align,
                    }
                }
                "height" => s.height = v.parse().ok().filter(|h| (0..=200).contains(h)).unwrap_or(s.height),
                "unlisted" => {
                    show_other = !matches!(v.to_ascii_lowercase().as_str(), "hide" | "no" | "off" | "false" | "0")
                }
                _ => {
                    let Some((name, property)) = k.split_once('.') else { continue };
                    let env = if name == "unlisted" {
                        &mut other
                    } else {
                        match s.environments.iter_mut().find(|e| e.name == name) {
                            Some(e) => e,
                            None => continue,
                        }
                    };
                    match property {
                        "label" => env.label = v,
                        "color" | "colour" => env.color = parse_color(&v).unwrap_or(env.color),
                        "textcolor" | "textcolour" => env.text_color = parse_color(&v).unwrap_or(env.text_color),
                        _ => {}
                    }
                }
            }
        }
        s.unlisted = show_other.then_some(other);
        s
    }

    /// The environment listing `database`, as the IDE names the connection.
    pub fn environment(&self, database: &str) -> Option<&Environment> {
        let db = database.trim().to_uppercase();
        if db.is_empty() {
            return None;
        }
        self.environments.iter().find(|e| e.databases.iter().any(|pattern| wildcard_match(pattern, &db)))
    }

    /// The banner for a connection; None when its database is in no environment and unlisted
    /// databases get none, or when there is no database name.
    /// `connect_as` is what the IDE reports: empty or "Normal" for an ordinary logon.
    pub fn banner(&self, user: &str, database: &str, connect_as: &str) -> Option<Banner> {
        let db = database.trim().to_uppercase();
        if db.is_empty() {
            return None;
        }
        let env = self.environment(&db).or(self.unlisted.as_ref())?;
        let mut parts: Vec<String> = Vec::new();
        if !env.label.trim().is_empty() {
            parts.push(env.label.trim().to_string());
        }
        parts.push(db);
        let mut who = user.trim().to_string();
        let role = connect_as.trim();
        if !role.is_empty() && !role.eq_ignore_ascii_case("normal") {
            if !who.is_empty() {
                who.push(' ');
            }
            who.push_str("as ");
            who.push_str(&role.to_uppercase());
        }
        if !who.is_empty() {
            parts.push(who);
        }
        Some(Banner { text: parts.join(" \u{b7} "), color: env.color, text_color: env.text_color })
    }
}

/// Whether `text` matches `pattern`, where `*` stands for any run of characters (also none)
/// and `?` for exactly one. Both are compared as given: upper-case them first.
pub fn wildcard_match(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.chars().collect(), text.chars().collect());
    let (mut pi, mut ti) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while ti < t.len() {
        if pi < p.len() && (p[pi] == '?' || p[pi] == t[ti]) {
            pi += 1;
            ti += 1;
        } else if pi < p.len() && p[pi] == '*' {
            star = Some((pi, ti));
            pi += 1;
        } else if let Some((sp, st)) = star {
            // Let the last `*` take one more character.
            pi = sp + 1;
            ti = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    p[pi..].iter().all(|&c| c == '*')
}

/// "#RRGGBB" or "RRGGBB" as 0xRRGGBB.
pub fn parse_color(text: &str) -> Option<u32> {
    let hex = text.trim().trim_start_matches('#');
    if hex.len() != 6 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    u32::from_str_radix(hex, 16).ok()
}

/// Horizontal place of the label on a title bar `width` wide: (left edge, width). The label is
/// as wide as its text plus `pad` on both sides, and never wider than the bar. `reserve_right`
/// is kept free at the right edge (the minimise, maximise and close buttons) when the label is
/// right-aligned.
pub fn label_span(width: i32, text_width: i32, pad: i32, align: Align, reserve_right: i32) -> (i32, i32) {
    let width = width.max(0);
    let w = (text_width + 2 * pad).clamp(0, width);
    let x = match align {
        Align::Left => 0,
        Align::Center => (width - w) / 2,
        Align::Right => (width - w - reserve_right).max(0),
    };
    (x, w)
}

#[cfg(windows)]
mod exports {
    use super::window;
    use plsqldev_core::ide;
    use std::ffi::{c_char, c_int, c_void};

    const DESCRIPTION: &str = "Connection banner\0";
    const ABOUT: &str =
        "Shows a banner along the top of the main window naming the database and user of the connection in use, coloured by environment.\0";

    #[no_mangle]
    pub extern "C" fn IdentifyPlugIn(id: c_int) -> *const c_char {
        ide::set_plugin_id(id);
        DESCRIPTION.as_ptr().cast()
    }

    #[no_mangle]
    pub extern "C" fn RegisterCallback(index: c_int, addr: *mut c_void) {
        ide::register(index, addr);
    }

    /// PL/SQL Developer is fully started, or the plug-in was switched on under Configure > Plug-Ins.
    #[no_mangle]
    pub extern "C" fn OnActivate() {
        window::guard(window::start);
    }

    /// The plug-in was switched off under Configure > Plug-Ins.
    #[no_mangle]
    pub extern "C" fn OnDeactivate() {
        window::guard(window::stop);
    }

    /// The DLL is about to be unloaded.
    #[no_mangle]
    pub extern "C" fn OnDestroy() {
        window::guard(window::stop);
    }

    /// The main session logged on, off, or to another database.
    #[no_mangle]
    pub extern "C" fn OnConnectionChange() {
        window::guard(window::connection_changed);
    }

    /// Another child window became the active one.
    #[no_mangle]
    pub extern "C" fn OnWindowChange() {
        window::guard(window::connection_changed);
    }

    /// A window got another connection (PL/SQL Developer 10 and later).
    #[no_mangle]
    pub extern "C" fn OnWindowConnectionChange() {
        window::guard(window::connection_changed);
    }

    #[no_mangle]
    pub extern "C" fn About() -> *const c_char {
        ABOUT.as_ptr().cast()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use plsqldev_core::config::parse_ini;

    fn settings(text: &str) -> Settings {
        Settings::from_pairs(parse_ini(text))
    }

    fn text(s: &Settings, user: &str, db: &str, role: &str) -> Option<String> {
        s.banner(user, db, role).map(|b| b.text)
    }

    #[test]
    fn no_settings_gives_a_plain_banner() {
        let s = settings("");
        assert_eq!(s, Settings::default());
        assert_eq!(s.environment("SALES"), None);
        let b = s.banner("scott", "sales", "").unwrap();
        assert_eq!((b.text.as_str(), b.color, b.text_color), ("SALES \u{b7} scott", SLATE, WHITE));
        assert_eq!(s.banner("scott", "", ""), None);
        assert_eq!(s.banner("scott", "  ", ""), None);
    }

    #[test]
    fn environments() {
        let s = settings("production = sales, HR ,,Fin\ndevelopment=*DEV,SCRATCH?\nqa=SALESQ\nstore=WH\n");
        let names: Vec<&str> = s.environments.iter().map(|e| e.name.as_str()).collect();
        assert_eq!(names, ["production", "development", "qa", "store"]);
        assert_eq!(s.environments[0].databases, ["SALES", "HR", "FIN"]);
        let env = |db: &str| s.environment(db).map(|e| e.name.as_str());
        assert_eq!(env("Sales"), Some("production"));
        assert_eq!(env(" hr "), Some("production"));
        // Exact names unless a wildcard says otherwise.
        assert_eq!(env("SALES2"), None);
        assert_eq!(env("SALES.WORLD"), None);
        assert_eq!(env("SALE"), None);
        assert_eq!(env(""), None);
        assert_eq!(env("salesdev"), Some("development"));
        assert_eq!(env("DEV"), Some("development"));
        assert_eq!(env("scratch1"), Some("development"));
        assert_eq!(env("SCRATCH"), None);
        assert_eq!(env("DEVX"), None);
        let colour = |db: &str| s.banner("", db, "").unwrap().color;
        assert_eq!(colour("HR"), RED);
        assert_eq!(colour("XDEV"), GREEN);
        assert_eq!(colour("SALESQ"), ORANGE);
        assert_eq!(colour("WH"), BLUE);
        assert_eq!(colour("ELSEWHERE"), SLATE);
    }

    #[test]
    fn first_environment_in_the_file_wins() {
        let s = settings("production=SALES\ndevelopment=S*\n");
        assert_eq!(s.environment("SALES").unwrap().name, "production");
        assert_eq!(s.environment("SHOP").unwrap().name, "development");
        let s = settings("development=S*\nproduction=SALES\n");
        assert_eq!(s.environment("SALES").unwrap().name, "development");
        // A name given twice is one environment.
        let s = settings("production=SALES\ndevelopment=D1\nproduction=HR\n");
        assert_eq!(s.environments.len(), 2);
        assert_eq!(s.environment("HR").unwrap().name, "production");
    }

    #[test]
    fn banner_text() {
        let s = settings("production=SALES,HR\ndevelopment=DEV");
        assert_eq!(text(&s, "scott", "sales", "").unwrap(), "PRODUCTION \u{b7} SALES \u{b7} scott");
        assert_eq!(text(&s, "scott", "SALES", "Normal").unwrap(), "PRODUCTION \u{b7} SALES \u{b7} scott");
        assert_eq!(
            text(&s, "scott[APP_OWNER]", "HR", "normal").unwrap(),
            "PRODUCTION \u{b7} HR \u{b7} scott[APP_OWNER]"
        );
        assert_eq!(text(&s, "SYS", "HR", "sysdba").unwrap(), "PRODUCTION \u{b7} HR \u{b7} SYS as SYSDBA");
        assert_eq!(text(&s, "", "HR", "").unwrap(), "PRODUCTION \u{b7} HR");
        assert_eq!(text(&s, "", "HR", "SYSDBA").unwrap(), "PRODUCTION \u{b7} HR \u{b7} as SYSDBA");
        assert_eq!(text(&s, "scott", "dev", "").unwrap(), "DEVELOPMENT \u{b7} DEV \u{b7} scott");
        assert_eq!(text(&s, "scott", "other", "SYSDBA").unwrap(), "OTHER \u{b7} scott as SYSDBA");
    }

    #[test]
    fn labels_colours_and_unlisted() {
        let s = settings(
            "production.colour=#102030\nproduction=SALES\nproduction.label=LIVE\nproduction.textcolor=000000\n\
             development=DEV\ndevelopment.label=\nunlisted.label=UNKNOWN\nunlisted.color=#000001\nnosuch.color=#FFFFFF\n",
        );
        let b = s.banner("scott", "SALES", "").unwrap();
        assert_eq!((b.text.as_str(), b.color, b.text_color), ("LIVE \u{b7} SALES \u{b7} scott", 0x102030, 0));
        assert_eq!(text(&s, "scott", "DEV", "").unwrap(), "DEV \u{b7} scott");
        let b = s.banner("scott", "X", "").unwrap();
        assert_eq!((b.text.as_str(), b.color), ("UNKNOWN \u{b7} X \u{b7} scott", 1));
        assert_eq!(s.environments.len(), 2);

        let s = settings("production=SALES\nunlisted=hide\n");
        assert!(s.unlisted.is_none());
        assert_eq!(s.banner("scott", "X", ""), None);
        assert!(s.banner("scott", "SALES", "").is_some());
        assert!(settings("unlisted=show").unlisted.is_some());
        // A colour that does not parse keeps the default.
        assert_eq!(settings("production=A\nproduction.color=red").banner("", "A", "").unwrap().color, RED);
    }

    #[test]
    fn wildcards() {
        assert!(wildcard_match("SALES", "SALES"));
        assert!(!wildcard_match("SALES", "SALESX"));
        assert!(wildcard_match("*", ""));
        assert!(wildcard_match("*", "ANY"));
        assert!(wildcard_match("???P", "SALP"));
        assert!(!wildcard_match("???P", "SALESP"));
        assert!(wildcard_match("*P", "SALESP"));
        assert!(!wildcard_match("*P", "SALESPX"));
        assert!(wildcard_match("S*S*", "SALES"));
        assert!(wildcard_match("*DEV*", "MYDEVBOX"));
        assert!(wildcard_match("A*B*C", "AXBXBXC"));
        assert!(!wildcard_match("A*B*C", "AXBXBX"));
        assert!(!wildcard_match("", "A"));
        assert!(wildcard_match("", ""));
    }

    #[test]
    fn colours_and_layout_settings() {
        assert_eq!(parse_color("#C62828"), Some(0xC62828));
        assert_eq!(parse_color(" 00ff7f "), Some(0x00FF7F));
        assert_eq!(parse_color("#FFF"), None);
        assert_eq!(parse_color("#GGGGGG"), None);
        assert_eq!(parse_color("+12345"), None);
        let s = settings("align=Right\nheight=24");
        assert_eq!((s.align, s.height), (Align::Right, 24));
        assert!(s.environments.is_empty());
        let s = settings("align=top\nheight=-3");
        assert_eq!(s, Settings::default());
    }

    #[test]
    fn label_placement() {
        assert_eq!(label_span(1000, 200, 10, Align::Center, 150), (390, 220));
        assert_eq!(label_span(1000, 200, 10, Align::Left, 150), (0, 220));
        assert_eq!(label_span(1000, 200, 10, Align::Right, 150), (630, 220));
        // A narrow window: the label shrinks to the bar and stays inside it.
        assert_eq!(label_span(100, 200, 10, Align::Center, 150), (0, 100));
        assert_eq!(label_span(100, 200, 10, Align::Right, 150), (0, 100));
        assert_eq!(label_span(-5, 200, 10, Align::Center, 0), (0, 0));
    }
}
