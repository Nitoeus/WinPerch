//! Interface text. Each language is a flat `"key": "text"` file in `locales/`, built into the program.
//!
//! The language chosen in settings wins; otherwise the Windows display language if supported, otherwise English.

use crate::options::{self, Opt};
use std::collections::HashMap;
use std::fmt::Display;
use std::sync::OnceLock;
use windows::Win32::Globalization::GetUserDefaultUILanguage;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Lang {
    En,
    Tr,
}

const EN: &str = include_str!("../../../locales/en.json");
const TR: &str = include_str!("../../../locales/tr.json");

/// States of `Opt::Language`; 0 follows Windows.
pub const ENGLISH: u32 = 1;
pub const TURKISH: u32 = 2;

pub fn lang() -> Lang {
    match options::get(Opt::Language) {
        ENGLISH => Lang::En,
        TURKISH => Lang::Tr,
        _ => system(),
    }
}

pub fn turkish() -> bool {
    lang() == Lang::Tr
}

fn system() -> Lang {
    // For images in English on a Turkish Windows.
    #[cfg(test)]
    if std::env::var("WINPERCH_TEST_LANG").is_ok_and(|l| l == "en") {
        return Lang::En;
    }
    static FOUND: OnceLock<Lang> = OnceLock::new();
    // 0x1f: the primary language id of Turkish.
    *FOUND.get_or_init(|| if unsafe { GetUserDefaultUILanguage() } & 0x3ff == 0x1f { Lang::Tr } else { Lang::En })
}

/// Text of `key` in the current language; English if that language lacks it, the key itself if both do.
pub fn t(key: &'static str) -> &'static str {
    table(lang()).get(key).or_else(|| table(Lang::En).get(key)).copied().unwrap_or(key)
}

/// `t` with its `{name}` holes filled.
pub fn tf(key: &'static str, values: &[(&str, &dyn Display)]) -> String {
    values.iter().fold(t(key).to_string(), |text, (name, v)| text.replace(&format!("{{{name}}}"), &v.to_string()))
}

fn table(l: Lang) -> &'static HashMap<String, &'static str> {
    static EN_TABLE: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    static TR_TABLE: OnceLock<HashMap<String, &'static str>> = OnceLock::new();
    match l {
        Lang::En => EN_TABLE.get_or_init(|| parse(EN)),
        Lang::Tr => TR_TABLE.get_or_init(|| parse(TR)),
    }
}

/// Reads a flat JSON object of strings. The tables live as long as the program, so their texts are kept forever.
fn parse(src: &str) -> HashMap<String, &'static str> {
    let mut chars = src.chars();
    let mut all = HashMap::new();
    while let (Some(key), Some(text)) = (string(&mut chars), string(&mut chars)) {
        all.insert(key, &*Box::leak(text.into_boxed_str()));
    }
    all
}

/// The next JSON string, unescaped.
fn string(c: &mut std::str::Chars) -> Option<String> {
    c.by_ref().find(|ch| *ch == '"')?;
    let mut s = String::new();
    loop {
        match c.next()? {
            '"' => return Some(s),
            '\\' => match c.next()? {
                'n' => s.push('\n'),
                't' => s.push('\t'),
                'r' => s.push('\r'),
                'u' => {
                    let hex: String = c.by_ref().take(4).collect();
                    s.push(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32).unwrap_or('\u{FFFD}'));
                }
                other => s.push(other),
            },
            ch => s.push(ch),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_escapes() {
        let m = parse("{\n  \"a\": \"x \\\"y\\\" \\u00e7\\n\",\n  \"b\": \"ğ\"\n}");
        assert_eq!((m["a"], m["b"], m.len()), ("x \"y\" ç\n", "ğ", 2));
    }

    #[test]
    fn both_languages_have_the_same_keys() {
        let (en, tr) = (parse(EN), parse(TR));
        let missing: Vec<_> = en.keys().filter(|k| !tr.contains_key(*k)).chain(tr.keys().filter(|k| !en.contains_key(*k))).collect();
        assert!(missing.is_empty(), "{missing:?}");
    }

    /// Every `t` and `tf` call in the source names a key that exists.
    #[test]
    fn every_used_key_exists() {
        let en = parse(EN);
        let mut missing = Vec::new();
        let mut dirs = vec![std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src")];
        while let Some(dir) = dirs.pop() {
            for e in std::fs::read_dir(dir).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                    continue;
                }
                let text = std::fs::read_to_string(&p).unwrap();
                for start in ["i18n::t(\"", "i18n::tf(\""] {
                    for (at, _) in text.match_indices(start) {
                        let rest = &text[at + start.len()..];
                        let key = &rest[..rest.find('"').unwrap()];
                        if !en.contains_key(key) {
                            missing.push(format!("{}: {key}", p.display()));
                        }
                    }
                }
            }
        }
        assert!(missing.is_empty(), "{missing:#?}");
    }
}
