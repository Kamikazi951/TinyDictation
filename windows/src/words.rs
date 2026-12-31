//! The program's own texts in the user's language. They are written in `words/*.txt`; build.rs puts them into `ALL`.
use dictation_core::langs::{self, Lang};
use std::{collections::HashMap, sync::RwLock};
use windows::Win32::Globalization::{GetUserDefaultUILanguage, LCIDToLocaleName};

include!(concat!(env!("OUT_DIR"), "/words.rs"));

type Words = HashMap<&'static str, &'static str>;
/// The language in use, its texts, and the English ones for what it lacks.
static NOW: RwLock<Option<(&'static str, Words, Words)>> = RwLock::new(None);

fn read(code: &str) -> Words { ALL.iter().find(|w| w.0 == code).map_or("", |w| w.1).lines().filter_map(|l| l.split_once('=')).collect() }
/// `code` is one of `ALL`, or empty for the language of Windows.
pub fn choose(code: &str) {
    let code = ALL.iter().map(|w| w.0).find(|c| *c == code).unwrap_or_else(|| like(&windows_language()));
    *NOW.write().unwrap() = Some((code, read(code), read("en")));
}
fn with<R>(f: impl FnOnce(&'static str, &Words, &Words) -> R) -> R {
    if NOW.read().unwrap().is_none() { choose(""); }
    let now = NOW.read().unwrap();
    let (code, own, english) = now.as_ref().unwrap();
    f(code, own, english)
}
pub fn t(key: &str) -> &'static str { with(|_, own, english| own.get(key).or_else(|| english.get(key)).copied().unwrap_or_default()) }
/// The text with its {places} filled in.
pub fn fill(key: &str, places: &[(&str, &str)]) -> String { places.iter().fold(t(key).to_string(), |s, (name, v)| s.replace(&format!("{{{name}}}"), v)) }
/// The language in use and all its texts, to see which letters it needs.
pub fn letters() -> (&'static str, &'static str) { with(|c, _, _| (c, ALL.iter().find(|w| w.0 == c).map_or("", |w| w.1))) }
/// Written from right to left.
pub fn rtl() -> bool { with(|c, _, _| runs_left(c)) }
fn runs_left(code: &str) -> bool { matches!(code, "ar" | "fa" | "ur" | "he" | "ckb") }
/// The code and the own name of every language there are texts for.
pub fn all() -> impl Iterator<Item = (&'static str, &'static str)> { ALL.iter().map(|w| (w.0, w.1.lines().next().and_then(|l| l.strip_prefix("name=")).unwrap_or(w.0))) }
/// The English name of a language there are texts for, to search by.
pub fn english_name(code: &str) -> &'static str {
    let spoken = match code { "no" => "no-Bokmål", "nn" => "no-Nynorsk", "ku" => "ku-Kurmanji", "ckb" => "ku-Sorani", "uz" => "uz-Latn", "sr-Latn" => "sr_latn", c => c };
    langs::find(spoken).map_or("", |l| l.name)
}
/// A name in any script, kept apart from the text around it, or the numbers behind an Arabic name would jump before it.
pub fn apart(name: &str) -> String { format!("\u{2068}{name}\u{2069}") }
/// A spoken language as the user should read it: in English, or else as the language calls itself.
pub fn name_of(l: &Lang) -> &'static str { if english() { l.name } else { l.own } }
pub fn language_of(l: &Lang) -> &'static str { if english() { l.language() } else { l.own_language() } }
pub fn kind_of(l: &Lang) -> &'static str { if english() { l.kind() } else { l.own_kind() } }
pub fn english() -> bool { with(|c, _, _| c == "en") }

/// The language of Windows, such as "ar-MA".
pub fn windows_language() -> String {
    let mut b = [0; 85];
    // SAFETY: the buffer is given with its length.
    let n = unsafe { LCIDToLocaleName(GetUserDefaultUILanguage() as u32, Some(&mut b), 0) };
    String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
}
fn like(windows: &str) -> &'static str {
    let first = windows.split('-').next().unwrap_or("");
    let code = match windows {
        "zh-TW" | "zh-HK" | "zh-MO" => "zh-Hant",
        w if first == "zh" => if w.contains("Hant") { "zh-Hant" } else { "zh-Hans" },
        w if w.starts_with("ku-Arab") => "ckb",
        w if w.starts_with("sr-Latn") => "sr-Latn",
        w if w.starts_with("uz-Cyrl") => "uz-Cyrl",
        _ => if first == "nb" { "no" } else { first },
    };
    ALL.iter().map(|w| w.0).find(|c| *c == code).unwrap_or("en")
}

#[cfg(test)]
mod tests {
    use super::*;
    /// The {places} of a text, in order of the alphabet.
    fn places(s: &str) -> Vec<&str> { let mut all: Vec<_> = s.split('{').skip(1).filter_map(|p| p.split_once('}')).map(|p| p.0).collect(); all.sort(); all }
    #[test]
    fn every_language_has_every_text() {
        let english = read("en");
        assert!(ALL.len() > 60 && english.len() > 70);
        for (code, _) in ALL {
            assert!(!english_name(code).is_empty(), "{code}");
            let own = read(code);
            for (key, text) in &english { let Some(o) = own.get(key) else { panic!("{code} lacks {key}") }; assert!(!o.trim().is_empty() && places(o) == places(text), "{code} {key}: {o}"); }
            assert_eq!(own.len(), english.len(), "{code}");
        }
    }
    #[test]
    fn windows_languages_find_ours() {
        for (w, ours) in [("en-US", "en"), ("ar-MA", "ar"), ("zh-TW", "zh-Hant"), ("zh-CN", "zh-Hans"), ("nb-NO", "no"), ("sr-Latn-RS", "sr-Latn"), ("sr-Cyrl-RS", "sr"), ("ku-Arab-IQ", "ckb"), ("pt-PT", "pt"), ("", "en"), ("xx", "en")] { assert_eq!(like(w), ours, "{w}"); }
    }
}
