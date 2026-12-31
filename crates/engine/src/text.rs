//! Words for people, in both languages. The interface receives the same table.
use crate::model::{Busy, Kind, Level, Presence};
use std::{collections::HashMap, sync::OnceLock};

pub const STRINGS: &str = include_str!("strings.json");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lang {
    Pt,
    En,
}
impl Lang {
    pub fn parse(s: &str) -> Option<Self> {
        let s = s.to_ascii_lowercase();
        if s.starts_with("pt") {
            Some(Lang::Pt)
        } else if s.starts_with("en") {
            Some(Lang::En)
        } else {
            None
        }
    }
    pub fn code(self) -> &'static str {
        match self {
            Lang::Pt => "pt",
            Lang::En => "en",
        }
    }
    /// The language of the system. English unless it is Portuguese.
    pub fn detect() -> Self {
        locale().and_then(|l| Self::parse(&l)).unwrap_or(Lang::En)
    }
    pub fn t(self, key: &str) -> &'static str {
        static TABLE: OnceLock<HashMap<String, [String; 2]>> = OnceLock::new();
        let table = TABLE.get_or_init(|| serde_json::from_str(STRINGS).unwrap_or_default());
        table
            .get(key)
            .map_or("?", |v| v[if self == Lang::Pt { 0 } else { 1 }].as_str())
    }
    pub fn kind(self, k: Kind) -> &'static str {
        self.t(&format!("kind.{}", k.slug()))
    }
    /// What it is and what happens without it.
    pub fn about(self, k: Kind, orphan: bool) -> &'static str {
        if orphan {
            return self.t("about.orphan");
        }
        self.t(&format!("about.{}", k.slug()))
    }
    pub fn level(self, l: Level) -> &'static str {
        self.t(&format!("level.{}", l.slug()))
    }
    pub fn busy(self, b: Busy) -> &'static str {
        self.t(match b {
            Busy::Open => "busy.open",
            Busy::Live => "busy.live",
            Busy::Recent => "busy.recent",
        })
    }
    pub fn presence(self, p: Presence) -> Option<&'static str> {
        match p {
            Presence::Present => None,
            Presence::Missing => Some(self.t("presence.missing")),
            Presence::Unknown => Some(self.t("presence.unknown")),
        }
    }
    pub fn error(self, code: &str) -> &'static str {
        match self.t(&format!("error.{code}")) {
            "?" => self.t("error.internal"),
            t => t,
        }
    }
    pub fn size(self, bytes: u64) -> String {
        let mut v = bytes as f64;
        let mut unit = 0;
        while v >= 1000. && unit < 4 {
            v /= 1024.;
            unit += 1;
        }
        let digits = usize::from(unit > 0 && v < 100.);
        let s = format!("{v:.digits$} {}", ["B", "KB", "MB", "GB", "TB"][unit]);
        if self == Lang::Pt {
            s.replace('.', ",")
        } else {
            s
        }
    }
    pub fn count(self, n: u64) -> String {
        let s = n.to_string();
        let mut out = String::new();
        for (i, c) in s.chars().enumerate() {
            if i > 0 && (s.len() - i).is_multiple_of(3) {
                out.push(if self == Lang::Pt { '.' } else { ',' })
            }
            out.push(c)
        }
        out
    }
    pub fn age(self, days: i64) -> String {
        let (n, one, many) = match days {
            ..=0 => return self.t("age.today").into(),
            1..=59 => (days, "age.day", "age.days"),
            60..=729 => (days / 30, "age.month", "age.months"),
            _ => (days / 365, "age.year", "age.years"),
        };
        self.t(if n == 1 { one } else { many })
            .replace("{n}", &n.to_string())
    }
}
#[cfg(windows)]
fn locale() -> Option<String> {
    use windows_sys::Win32::Globalization::GetUserDefaultLocaleName;
    let mut buf = [0u16; 85];
    // SAFETY: the buffer has the documented maximum length.
    let n = unsafe { GetUserDefaultLocaleName(buf.as_mut_ptr(), buf.len() as i32) };
    (n > 1).then(|| String::from_utf16_lossy(&buf[..n as usize - 1]))
}
#[cfg(not(windows))]
fn locale() -> Option<String> {
    ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|k| std::env::var(k).ok().filter(|v| !v.is_empty()))
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_code_has_both_languages() {
        let table: HashMap<String, [String; 2]> = serde_json::from_str(STRINGS).unwrap();
        for (k, v) in &table {
            assert!(v.iter().all(|s| !s.trim().is_empty()), "{k}");
            assert!(v.iter().all(|s| !s.contains('\u{2014}')), "{k}");
        }
        for l in [Lang::Pt, Lang::En] {
            for k in Kind::ALL {
                assert_ne!(l.kind(k), "?");
                assert_ne!(l.about(k, false), "?");
                assert_ne!(l.level(k.level()), "?");
            }
        }
    }
    #[test]
    fn numbers_follow_the_language() {
        assert_eq!(Lang::Pt.size(1536 * 1024), "1,5 MB");
        assert_eq!(Lang::En.size(1536 * 1024), "1.5 MB");
        assert_eq!(Lang::En.size(999), "999 B");
        assert_eq!(Lang::Pt.count(1234567), "1.234.567");
        assert_eq!(Lang::Pt.age(1), "há 1 dia");
        assert_eq!(Lang::En.age(400), "13 months ago");
    }
}
