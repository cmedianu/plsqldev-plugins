//! PL/SQL Developer plug-in: a banner along the top of the main window while the connection in
//! use is a production database, naming the database and the user.
//!
//! Which connection: that of the active child window (SQL, Test, Command window, ...), since
//! that is where the next statement runs; with no such window, the main connection (the one
//! the object browser uses). Which databases are production comes from `banner.ini`.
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

/// banner.ini (defaults shown; without `production` the banner never shows):
///   production=            comma-separated database names, e.g. SALES,HR (exact, any case)
///   label=PRODUCTION       first word of the banner
///   color=#D32F2F          background, #RRGGBB
///   textcolor=#FFFFFF      text, #RRGGBB
///   align=center           left, center or right
///   height=0               label height in pixels at 100 % scaling; 0 = title bar height
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings {
    /// Upper-cased names.
    pub production: Vec<String>,
    pub label: String,
    /// 0xRRGGBB.
    pub color: u32,
    pub text_color: u32,
    pub align: Align,
    pub height: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            production: Vec::new(),
            label: "PRODUCTION".into(),
            color: 0xD3_2F_2F,
            text_color: 0xFF_FF_FF,
            align: Align::Center,
            height: 0,
        }
    }
}

impl Settings {
    pub fn load() -> Self {
        Self::from_pairs(read_ini(SETTINGS_FILE))
    }

    /// Unknown keys and values that do not parse leave the default in place.
    pub fn from_pairs(pairs: Vec<(String, String)>) -> Self {
        let mut s = Settings::default();
        for (k, v) in pairs {
            match k.as_str() {
                "production" => {
                    s.production =
                        v.split(',').map(|n| n.trim().to_uppercase()).filter(|n| !n.is_empty()).collect();
                }
                "label" if !v.is_empty() => s.label = v,
                "color" | "colour" => s.color = parse_color(&v).unwrap_or(s.color),
                "textcolor" | "textcolour" => s.text_color = parse_color(&v).unwrap_or(s.text_color),
                "align" => {
                    s.align = match v.to_ascii_lowercase().as_str() {
                        "left" => Align::Left,
                        "right" => Align::Right,
                        "center" | "centre" => Align::Center,
                        _ => s.align,
                    }
                }
                "height" => s.height = v.parse().ok().filter(|h| (0..=200).contains(h)).unwrap_or(s.height),
                _ => {}
            }
        }
        s
    }

    /// Whether `database`, as the IDE names the connection, is on the production list.
    pub fn is_production(&self, database: &str) -> bool {
        let db = database.trim().to_uppercase();
        !db.is_empty() && self.production.contains(&db)
    }

    /// The banner for a connection, or None when it is not a production one.
    /// `connect_as` is what the IDE reports: empty or "Normal" for an ordinary logon.
    pub fn banner(&self, user: &str, database: &str, connect_as: &str) -> Option<String> {
        if !self.is_production(database) {
            return None;
        }
        let mut text = format!("{} \u{b7} {}", self.label, database.trim().to_uppercase());
        let user = user.trim();
        if !user.is_empty() {
            text.push_str(" \u{b7} ");
            text.push_str(user);
        }
        let role = connect_as.trim();
        if !role.is_empty() && !role.eq_ignore_ascii_case("normal") {
            text.push_str(" as ");
            text.push_str(&role.to_uppercase());
        }
        Some(text)
    }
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

    const DESCRIPTION: &str = "Production banner\0";
    const ABOUT: &str =
        "Shows a banner along the top of the main window while the connection in use is a production database.\0";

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

    #[test]
    fn defaults_never_match() {
        let s = settings("");
        assert_eq!(s, Settings::default());
        assert!(!s.is_production("SALES"));
        assert!(!s.is_production(""));
        assert_eq!(s.banner("scott", "SALES", ""), None);
    }

    #[test]
    fn production_list() {
        let s = settings("production = sales, HR ,,Fin\n");
        assert_eq!(s.production, ["SALES", "HR", "FIN"]);
        assert!(s.is_production("Sales"));
        assert!(s.is_production(" hr "));
        // Exact names only: no prefixes, no domain suffixes.
        assert!(!s.is_production("SALES2"));
        assert!(!s.is_production("SALES.WORLD"));
        assert!(!s.is_production("SALE"));
        assert!(!s.is_production(""));
    }

    #[test]
    fn banner_text() {
        let s = settings("production=SALES,HR");
        assert_eq!(s.banner("scott", "sales", "").unwrap(), "PRODUCTION \u{b7} SALES \u{b7} scott");
        assert_eq!(s.banner("scott", "SALES", "Normal").unwrap(), "PRODUCTION \u{b7} SALES \u{b7} scott");
        assert_eq!(
            s.banner("scott[APP_OWNER]", "HR", "normal").unwrap(),
            "PRODUCTION \u{b7} HR \u{b7} scott[APP_OWNER]"
        );
        assert_eq!(s.banner("SYS", "HR", "sysdba").unwrap(), "PRODUCTION \u{b7} HR \u{b7} SYS as SYSDBA");
        assert_eq!(s.banner("", "HR", "").unwrap(), "PRODUCTION \u{b7} HR");
        assert_eq!(s.banner("scott", "DEV", "SYSDBA"), None);
        let s = settings("production=SALES\nlabel=LIVE");
        assert_eq!(s.banner("scott", "SALES", "").unwrap(), "LIVE \u{b7} SALES \u{b7} scott");
    }

    #[test]
    fn colours_and_layout_settings() {
        assert_eq!(parse_color("#C62828"), Some(0xC62828));
        assert_eq!(parse_color(" 00ff7f "), Some(0x00FF7F));
        assert_eq!(parse_color("#FFF"), None);
        assert_eq!(parse_color("#GGGGGG"), None);
        assert_eq!(parse_color("+12345"), None);
        let s = settings("colour=#102030\ntextcolor=000000\nalign=Right\nheight=24");
        assert_eq!((s.color, s.text_color, s.align, s.height), (0x102030, 0, Align::Right, 24));
        // Values that do not parse keep the defaults.
        let s = settings("color=red\nalign=top\nheight=-3\nlabel=");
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
