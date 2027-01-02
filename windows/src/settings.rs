//! What the user chose, kept in a small text file, and the names of keys.
use dictation_core::langs::{self, AUTO, LANGS, Lang};
use crate::{fetch, words::{self, fill, t}};
use std::{fs, io::Write, path::PathBuf};
use windows::{Win32::{Foundation::ERROR_SUCCESS, System::Registry::{HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_DWORD, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW}, UI::Input::KeyboardAndMouse::{GetKeyNameTextW, MAPVK_VK_TO_VSC_EX, MapVirtualKeyW}}, core::{PCWSTR, w}};

pub const ALT: u32 = 1;
pub const CTRL: u32 = 2;
pub const SHIFT: u32 = 4;
pub const WIN: u32 = 8;
/// Their names in the settings file, and the keys of their texts.
pub const THEMES: [(&str, &str); 3] = [("windows", "theme_windows"), ("dark", "theme_dark"), ("light", "theme_light")];

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    /// Alt 1, Ctrl 2, Shift 4, Win 8, as Windows counts them.
    pub mods: u32,
    pub key: u32,
    /// The microphone's Windows name for itself; empty for the default one.
    pub mic: String,
    pub mic_name: String,
    /// A code of `langs`, or `AUTO`.
    pub lang: String,
    /// The kind chosen last of each language that has several, for `AUTO`.
    pub kinds: Vec<String>,
    /// The language `AUTO` heard last, to begin the next dictation with.
    pub heard: String,
    pub live: bool,
    /// Every text also goes to the clipboard.
    pub copy: bool,
    pub theme: String,
    /// The language of the program's own texts, see `words`; empty for that of Windows.
    pub display: String,
    /// The newer version that the user has been told of.
    pub told: String,
}
impl Default for Settings { fn default() -> Self { Settings { mods: CTRL | SHIFT, key: 0x20, mic: String::new(), mic_name: String::new(), lang: AUTO.into(), kinds: Vec::new(), heard: String::new(), live: true, copy: false, theme: THEMES[0].0.into(), display: String::new(), told: String::new() } } }

/// Until 0.3.0 Levantine Arabic had a code that the model does not know.
fn now(text: &str) -> String { text.replace("ar-Levantine", "ar-Levant").replace("ar-Levant", "ar-Levantine") }
/// Where a file of the user's own choices is.
pub fn file(name: &str) -> Option<PathBuf> { Some(PathBuf::from(std::env::var_os("APPDATA")?).join("TinyDictation").join(name)) }

impl Settings {
    pub fn load() -> Settings { file("settings.txt").and_then(|f| fs::read_to_string(f).ok()).map_or_else(Settings::default, |t| Settings::read(&now(&t))) }
    /// Under its own name only once it is whole, so a PC that goes off just then loses nothing.
    pub fn save(&self) -> bool { file("settings.txt").is_some_and(|f| { let part = f.with_extension("part"); f.parent().is_some_and(|d| fs::create_dir_all(d).is_ok()) && fs::File::create(&part).and_then(|mut p| { p.write_all(self.write().as_bytes())?; p.sync_all() }).and_then(|_| fs::rename(part, f)).is_ok() }) }
    fn write(&self) -> String {
        let one = |s: &str| s.replace(['\r', '\n'], " ");
        format!("key={},{}\nmicrophone={}\nmicrophone name={}\nlanguage={}\nkinds={}\nheard={}\nlive text={}\nclipboard={}\ntheme={}\ndisplay language={}\ntold={}\n", self.mods, self.key, one(&self.mic), one(&self.mic_name), self.lang, self.kinds.join(","), self.heard, self.live, self.copy, self.theme, self.display, self.told)
    }
    /// Lines it does not understand keep their default, so a damaged file never stops the program.
    fn read(text: &str) -> Settings {
        let mut s = Settings::default();
        for (name, v) in text.lines().filter_map(|l| l.split_once('=')) {
            match name {
                "key" => if let Some((m, k)) = v.split_once(',').and_then(|(m, k)| Some((m.parse().ok()?, k.parse().ok()?))) && m < 16 && refused(m, k).is_none() { (s.mods, s.key) = (m, k); },
                "microphone" => s.mic = v.into(),
                "microphone name" => s.mic_name = v.into(),
                "language" => if v == AUTO || langs::find(v).is_some() { s.lang = v.into(); },
                "kinds" => s.kinds = v.split(',').filter(|c| langs::find(c).is_some()).map(Into::into).collect(),
                "heard" => if langs::find(v).is_some() { s.heard = v.into(); },
                "clipboard" => s.copy = v == "true",
                "theme" => if THEMES.iter().any(|t| t.0 == v) { s.theme = v.into(); },
                "display language" => if words::all().any(|w| w.0 == v) { s.display = v.into(); },
                "told" => s.told = v.into(),
                "live text" => s.live = v != "false",
                _ => {}
            }
        }
        s
    }
    pub fn language(&self) -> &'static str { langs::find(&self.lang).map_or_else(|| t("auto"), words::name_of) }
    pub fn display_name(&self) -> &'static str { words::all().find(|w| w.0 == self.display).map_or_else(|| t("theme_windows"), |w| w.1) }
    pub fn choose_language(&mut self, code: &str) { self.keep_kind(code); self.lang = code.into(); }
    /// Of a language with several kinds, this is the one to write.
    pub fn keep_kind(&mut self, code: &str) {
        if let Some(l) = langs::find(code) && !l.kind().is_empty() {
            self.kinds.retain(|c| langs::find(c).is_none_or(|o| o.language() != l.language()));
            self.kinds.push(code.into());
        }
    }
    /// One kind of each language: the one chosen before, or the first of its list. The language heard last comes first.
    pub fn candidates(&self) -> Vec<&'static Lang> {
        let mut all: Vec<&Lang> = Vec::new();
        for l in &LANGS { if all.last().is_none_or(|a| a.language() != l.language()) { all.push(self.kinds.iter().filter_map(|c| langs::find(c)).find(|c| c.language() == l.language()).unwrap_or(l)); } }
        let heard = langs::find(&self.heard).map(Lang::language);
        all.sort_by_key(|l| Some(l.language()) != heard);
        all
    }
    /// For the menu beside the clock: Auto and the languages that can be used at once, with their place in `LANGS` (Auto is behind the last), name, and whether it is the one in use.
    pub fn on_this_pc(&self) -> Vec<(usize, &'static str, bool)> {
        let now = langs::find(&self.lang).map(Lang::language);
        let mut all: Vec<_> = self.candidates().into_iter().filter(|l| fetch::missing(l.code).is_empty()).filter_map(|l| Some((LANGS.iter().position(|x| x.code == l.code)?, words::name_of(l), now == Some(l.language())))).collect();
        all.sort_by_key(|l| l.1.to_lowercase());
        if !all.is_empty() && fetch::missing(AUTO).is_empty() { all.insert(0, (LANGS.len(), t("auto"), self.lang == AUTO)); }
        all
    }
    pub fn theme_name(&self) -> &'static str { THEMES.iter().find(|t| t.0 == self.theme).map_or("", |n| t(n.1)) }
    pub fn light(&self) -> bool { match self.theme.as_str() { "light" => true, "dark" => false, _ => light_theme() } }
    /// One word for each key to press.
    pub fn keys(&self) -> Vec<String> { mod_names(self.mods).chain([key_name(self.key)]).collect() }
    pub fn hint(&self) -> String { fill("hold", &[("keys", &self.keys().join("+"))]) }
}

pub fn mod_names(mods: u32) -> impl Iterator<Item = String> { [(CTRL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift"), (WIN, "Win")].into_iter().filter(move |m| mods & m.0 != 0).map(|m| m.1.to_string()) }
fn key_name(key: u32) -> String {
    if key == 0x20 { return "Space".into(); } // Windows says it in its own language
    if matches!(key, 0x30..=0x39 | 0x41..=0x5a) { return (key as u8 as char).into(); }
    let mut b = [0; 40];
    // SAFETY: the buffer is given with its length.
    let n = unsafe { let c = MapVirtualKeyW(key, MAPVK_VK_TO_VSC_EX); GetKeyNameTextW((((c & 0xff) << 16) | (((c >> 8 & 0xff == 0xe0) as u32) << 24)) as i32, &mut b) };
    if n > 0 { String::from_utf16_lossy(&b[..n as usize]) } else { format!("Key {key}") }
}
/// Why this key cannot be used, if so, as a key of `words`. A letter alone could no longer be typed anywhere.
pub fn refused(mods: u32, key: u32) -> Option<&'static str> {
    if key == 0x7b { return Some("key_f12"); }
    if matches!(key, 0x08 | 0x1b) || mods & ALT != 0 && matches!(key, 0x09 | 0x73) { return Some("key_needed"); } // Backspace and Esc cancel; Alt+Tab, Alt+F4
    if key == 0x13 { return Some("key_pause"); } // Pause goes up at once
    let special = matches!(key, 0x2d | 0x60..=0x87 | 0x91 | 0xa6..=0xb7);
    (key == 0 || mods & !SHIFT == 0 && !special).then_some("key_alone")
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");
/// Where Task Manager notes that the user switched a program off there.
const APPROVED: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Explorer\\StartupApproved\\Run");
const NAME: PCWSTR = w!("TinyDictation");
/// What Windows runs when it starts.
fn startup_line() -> Option<Vec<u16>> { Some(format!("\"{}\" --hidden\0", std::env::current_exe().ok()?.display()).encode_utf16().collect()) }
/// This very program, and not switched off in Task Manager.
pub fn starts_with_windows() -> bool {
    let Some(line) = startup_line() else { return false };
    let (mut now, mut state) = (vec![0u16; line.len()], [0u8; 12]);
    let (mut len, mut n) = (line.len() as u32 * 2, state.len() as u32);
    // SAFETY: both buffers are given with their size in bytes; a longer value is an error, and then not ours.
    unsafe {
        let there = RegGetValueW(HKEY_CURRENT_USER, RUN, NAME, RRF_RT_REG_SZ, None, Some(now.as_mut_ptr().cast()), Some(&mut len)) == ERROR_SUCCESS;
        let off = RegGetValueW(HKEY_CURRENT_USER, APPROVED, NAME, RRF_RT_REG_BINARY, None, Some(state.as_mut_ptr().cast()), Some(&mut n)) == ERROR_SUCCESS && state[0] & 1 == 1;
        there && now == line && !off
    }
}
pub fn start_with_windows(on: bool) -> bool {
    let Some(line) = startup_line() else { return false };
    // SAFETY: `line` is null-terminated and its byte length is given.
    unsafe { let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, APPROVED, NAME); (if on { RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(line.as_ptr().cast()), line.len() as u32 * 2) } else { RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME) }) == ERROR_SUCCESS }
}
/// The language of Windows, as a code of `langs`: a first guess at what the user speaks.
pub fn spoken() -> &'static str { spoken_as(&words::windows_language()) }
fn spoken_as(locale: &str) -> &'static str {
    let first = |s: &str| s.split(['-', '_']).next().unwrap_or("").to_lowercase();
    let here = first(locale);
    match locale { "nb-NO" => return "no-Bokmål", "nn-NO" => return "no-Nynorsk", "zh-TW" | "zh-HK" | "zh-MO" => return "zh-Hant", _ => {} }
    langs::find(locale).or_else(|| langs::find(&here)).or_else(|| LANGS.iter().find(|l| first(l.code) == here)).map_or("en", |l| l.code)
}
fn light_theme() -> bool {
    let (mut v, mut len) = (0u32, 4u32);
    // SAFETY: a number of 4 bytes, and its size.
    unsafe { RegGetValueW(HKEY_CURRENT_USER, w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"), w!("AppsUseLightTheme"), RRF_RT_REG_DWORD, None, Some((&raw mut v).cast()), Some(&mut len)) == ERROR_SUCCESS && v == 1 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_come_back_and_damage_is_survived() {
        let old = Settings::read(&now("language=ar-Levant\nkinds=ar-Levant,en\nheard=ar-Levantine\n"));
        assert_eq!((old.lang.as_str(), old.kinds.join(",").as_str(), old.heard.as_str()), ("ar-Levantine", "ar-Levantine,en", "ar-Levantine"));
        let s = Settings { mods: ALT, key: 0x51, mic: "{0.0.1}.{ab=c}".into(), mic_name: "Mic = (USB)".into(), lang: "ar-EG".into(), kinds: vec!["ar-EG".into(), "sr_latn".into()], heard: "en".into(), live: false, copy: true, theme: "light".into(), display: "ar".into(), told: "0.5.0".into() };
        assert_eq!(Settings::read(&s.write()), s);
        for bad in ["", "key=", "key=0,65\nlanguage=xx", "key=99,32", "\u{0}\u{1}=="] { assert_eq!(Settings::read(bad), Settings::default(), "{bad:?}"); }
    }
    #[test]
    fn auto_hears_one_kind_of_each_language() {
        let mut s = Settings { heard: "fr".into(), ..Settings::default() };
        s.choose_language("ar-EG");
        s.choose_language("ar-DZ");
        s.choose_language("no-Bokmål");
        assert_eq!((s.kinds.as_slice(), langs::find(&s.lang).unwrap().name), (["ar-DZ".to_string(), "no-Bokmål".into()].as_slice(), "Norwegian (Bokmål)"));
        let c: Vec<_> = s.candidates().iter().map(|l| l.code).collect();
        assert!(c[0] == "fr" && c.contains(&"ar-DZ") && !c.contains(&"ar-MA") && c.contains(&"uz-Latn") && !c.contains(&"uz-Cyrl"));
        assert_eq!(s.candidates().len(), 73);
    }
    #[test]
    fn the_language_of_windows_is_a_language_we_have() {
        for (windows, ours) in [("ar-MA", "ar-MA"), ("en-US", "en"), ("fr-CA", "fr"), ("ar-SA", "ar"), ("zh-CN", "zh-Hans"), ("zh-TW", "zh-Hant"), ("nb-NO", "no-Bokmål"), ("uz-Latn-UZ", "uz-Latn"), ("", "en"), ("xx-XX", "en")] { assert_eq!(spoken_as(windows), ours); }
        assert!(langs::find(spoken()).is_some());
    }
    #[test]
    fn keys_that_people_and_windows_need_are_refused() {
        for (mods, key) in [(0, 0x4d), (4, 0x4d), (0, 0x7b), (2, 0x7b), (1, 0x73), (1, 0x09), (6, 0x08), (6, 0x1b), (0, 0x13)] { assert!(refused(mods, key).is_some(), "{mods} {key:x}"); }
        for (mods, key) in [(6, 0x20), (2, 0x4d), (1, 0x4d), (0, 0x77), (2, 0x73)] { assert!(refused(mods, key).is_none(), "{mods} {key:x}"); }
    }
}
