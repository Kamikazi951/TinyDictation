//! The user's own words, from a text file: names to expect, and what to write in place of what is heard wrong.
use crate::{settings, words::t};
use std::{cmp::Reverse, fs};

const FILE: &str = "words.txt";

#[derive(Default)]
pub struct Own { /// To expect.
    pub words: Vec<String>, /// Heard, and right; the longest first.
    changes: Vec<(String, String)> }

/// Read at each dictation, so a change counts at once.
pub fn load() -> Own { settings::file(FILE).and_then(|f| fs::read(f).ok()).map_or_else(Own::default, |b| Own::read(&String::from_utf8_lossy(&b))) }
/// Opens the file, and makes it first if need be.
pub fn edit() -> Result<(), String> {
    let f = settings::file(FILE).ok_or("APPDATA")?;
    if !f.exists() { f.parent().map_or(Ok(()), fs::create_dir_all).and_then(|_| fs::write(&f, format!("# {}\r\n", t("words_help")))).map_err(|e| e.to_string())?; }
    std::process::Command::new("notepad.exe").arg(f).spawn().map(drop).map_err(|e| e.to_string())
}

impl Own {
    fn read(text: &str) -> Own {
        let mut own = Own::default();
        for l in text.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let right = match l.split_once('=') {
                Some((heard, right)) => {
                    let (heard, right) = (heard.split_whitespace().collect::<Vec<_>>().join(" "), right.trim());
                    if heard.is_empty() || right.is_empty() { continue; }
                    own.changes.push((heard, right.into()));
                    right
                }
                None => l,
            };
            own.words.push(right.into());
        }
        own.changes.sort_by_key(|c| Reverse(c.0.len()));
        own
    }
    /// Writes the right words in place of those heard, whole words only.
    pub fn correct(&self, text: &str) -> String {
        if self.changes.is_empty() { return text.into(); }
        let (mut out, mut rest, mut inside) = (String::new(), text, false);
        while let Some(c) = rest.chars().next() {
            if !inside && let Some((n, right)) = self.changes.iter().find_map(|(heard, right)| Some((says(rest, heard)?, right))) {
                out.push_str(right);
                rest = &rest[n..];
                continue;
            }
            inside = letter(c);
            out.push(c);
            rest = &rest[c.len_utf8()..];
        }
        out
    }
}
/// Whether a word goes on with it. Never in scripts without spaces between words: Thai, Lao, Burmese, Khmer, Japanese and Chinese. In the scripts of India the signs for vowels and joined letters count too, and in Persian the invisible joint.
fn letter(c: char) -> bool {
    !matches!(c, '\u{e00}'..='\u{eff}' | '\u{1000}'..='\u{109f}' | '\u{1780}'..='\u{17ff}' | '\u{3040}'..='\u{30ff}' | '\u{3400}'..='\u{9fff}')
        && (c.is_alphanumeric() || matches!(c, '\u{200c}' | '\u{900}'..='\u{963}' | '\u{966}'..='\u{dff}'))
}
/// How many bytes of the text say these words, if it begins with them and the last one ends there. Large and small letters are the same.
fn says(text: &str, heard: &str) -> Option<usize> {
    let mut t = text.chars();
    for h in heard.chars() { if !t.next()?.to_lowercase().eq(h.to_lowercase()) { return None; } }
    (!t.as_str().starts_with(letter)).then(|| text.len() - t.as_str().len())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn heard_words_are_corrected_and_others_left_alone() {
        let own = Own::read("\u{feff}# help: a = b\r\n\r\nObsidian\r\nكلود  كود = Claude Code\r\nكلود=Claude\r\ngit hub = GitHub\r\n= x\r\ny =\r\n");
        assert_eq!(own.words, ["Obsidian", "Claude Code", "Claude", "GitHub"]);
        assert_eq!(own.correct("حل كلود كود، و كلود. Git Hub, git hubs digit hub"), "حل Claude Code، و Claude. GitHub, git hubs digit hub");
        assert_eq!(own.correct("كلودكود كلود"), "كلودكود Claude");
        let own = Own::read("克劳德 = Claude\nगिट = Git\nخواهم = X");
        assert_eq!(own.correct("我用克劳德写代码 गिट्टी गिट। می\u{200c}خواهم"), "我用Claude写代码 गिट्टी Git। می\u{200c}خواهم");
        assert_eq!(Own::default().correct("same"), "same");
    }
}
