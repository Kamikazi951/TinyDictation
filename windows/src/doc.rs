//! The text of one dictation: what was said, piece by piece, and what the user changed by hand in between.
use std::ops::Range;

/// What one press of the key said. Until it is done its words still change, and then only they are replaced.
struct Part { id: u32, at: usize, len: usize, /// How much at its end is not sure yet.
    unsure: Range<usize>, /// How many changes could be taken back when it began.
    undo: usize }

/// All places are bytes into `text`, on a character's edge.
#[derive(Default)]
pub struct Doc { text: String, caret: usize, /// Where the selection began; the same as the caret when nothing is selected.
    anchor: usize, parts: Vec<Part>, undo: Vec<(String, usize)> }

impl Doc {
    pub fn text(&self) -> &str { &self.text }
    pub fn caret(&self) -> usize { self.caret }
    pub fn anchor(&self) -> usize { self.anchor }
    pub fn selection(&self) -> Range<usize> { self.caret.min(self.anchor)..self.caret.max(self.anchor) }
    /// The words that may still change, of the piece spoken last.
    pub fn unsure(&self) -> Range<usize> { self.parts.last().map_or(0..0, |p| p.at + p.unsure.start..p.at + p.unsure.end) }
    pub fn waits(&self) -> bool { !self.parts.is_empty() }
    pub fn has(&self, id: u32) -> bool { self.parts.iter().any(|p| p.id == id) }

    /// What `id` says goes to the caret, in place of what is selected. In the middle of words that still come, behind them, or they would be lost.
    pub fn begin(&mut self, id: u32) {
        let s = self.selection();
        if let Some(end) = self.parts.iter().filter(|p| s.start < p.at + p.len && s.end > p.at).map(|p| p.at + p.len).max() { self.go(end, false); }
        self.remember();
        let undo = self.undo.len();
        self.replace(self.selection(), "");
        self.parts.push(Part { id, at: self.caret, len: 0, unsure: 0..0, undo });
    }
    /// All that `id` said so far.
    pub fn say(&mut self, id: u32, sure: &str, unsure: &str) {
        let Some(i) = self.parts.iter().position(|p| p.id == id) else { return };
        let (from, to) = (self.parts[i].at, self.parts[i].at + self.parts[i].len);
        let (before, after) = (&self.text[..from], &self.text[to..]);
        let (all, sure) = (format!("{sure}{unsure}"), sure.len());
        let skip = all.len() - all.trim_start().len();
        let mut said = all.trim();
        // Between the words of a sentence, the full stop at the end of what was said has no place.
        let inside = !after.trim().is_empty() && before.trim_end().chars().last().is_some_and(|c| !".!?؟。।".contains(c));
        if inside { said = said.trim_end_matches(['.', '。']); }
        let lead = !said.is_empty() && before.chars().last().is_some_and(|c| !c.is_whitespace() && !"([{«\"'".contains(c));
        let trail = !said.is_empty() && after.chars().next().is_some_and(|c| !c.is_whitespace() && !".,!?:;)]}»،؛؟".contains(c));
        let new = format!("{}{said}{}", if lead { " " } else { "" }, if trail { " " } else { "" });
        let end = lead as usize + said.len();
        self.parts[i].unsure = (lead as usize + sure.saturating_sub(skip)).min(end)..end;
        self.parts[i].len = new.len();
        let shift = |p: usize| p - to + from + new.len();
        // Two pieces can wait at the same place: the later one stays behind the earlier.
        for (k, p) in self.parts.iter_mut().enumerate() { if k != i && (p.at > to || p.at == to && (k > i || p.len > 0)) { p.at = shift(p.at); } }
        // A caret inside stays behind the same words, if they are still the same.
        let old = &self.text[from..to];
        for p in [&mut self.caret, &mut self.anchor] { if *p >= to { *p = shift(*p); } else if *p > from && !new.starts_with(&old[..*p - from]) { *p = from + new.len(); } }
        self.text.replace_range(from..to, &new);
    }
    /// Nothing of `id` changes any more. Copies from while it was spoken lack its last words, so they cannot come back.
    pub fn done(&mut self, id: u32) {
        if let Some(p) = self.parts.iter().find(|p| p.id == id) { self.undo.truncate(p.undo); }
        for p in &mut self.parts { p.undo = p.undo.min(self.undo.len()); }
        self.parts.retain(|p| p.id != id);
    }
    /// From here on the user edits: what was said before cannot be taken back, or one key would empty the text.
    pub fn fresh(&mut self) { self.undo.clear(); for p in &mut self.parts { p.undo = 0; } }

    /// The user's own change. Speech that is touched by it stays as it is now.
    fn replace(&mut self, at: Range<usize>, new: &str) {
        self.parts.retain_mut(|p| {
            if at.start >= p.at + p.len { return true; }
            if at.end <= p.at { p.at = p.at - at.len() + new.len(); return true; }
            false
        });
        self.text.replace_range(at.clone(), new);
        self.caret = at.start + new.len();
        self.anchor = self.caret;
    }
    /// shortcut: every key press keeps a whole copy, fine for the few hundred words of a dictation.
    fn remember(&mut self) { if self.undo.len() == 200 { self.undo.remove(0); for p in &mut self.parts { p.undo = p.undo.saturating_sub(1); } } self.undo.push((self.text.clone(), self.caret)); }
    /// Writes over the selection, or at the caret. Line breaks become spaces: in a chat they would send the message.
    pub fn write(&mut self, s: &str) {
        let s: String = s.replace("\r\n", " ").chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        if s.is_empty() && self.selection().is_empty() { return; }
        self.remember();
        self.replace(self.selection(), &s);
    }
    pub fn go(&mut self, to: usize, select: bool) { self.caret = self.text.floor_char_boundary(to); if !select { self.anchor = self.caret; } }
    pub fn select(&mut self, r: Range<usize>) { (self.anchor, self.caret) = (r.start, r.end); }
    /// Takes back the last change. Not while speech still comes, whose words would be lost.
    pub fn undo(&mut self) { if self.parts.is_empty() && let Some((t, c)) = self.undo.pop() { (self.text, self.caret, self.anchor) = (t, c, c); } }

    /// The beginning of the word before `at`, and the end of the one after it.
    pub fn word_back(&self, at: usize) -> usize {
        let t = self.text[..at].trim_end();
        t.rfind(char::is_whitespace).map_or(0, |i| i + t[i..].chars().next().map_or(1, char::len_utf8))
    }
    pub fn word_on(&self, at: usize) -> usize {
        let rest = &self.text[at..];
        let skip = rest.len() - rest.trim_start().len();
        at + skip + rest[skip..].find(char::is_whitespace).unwrap_or(rest.len() - skip)
    }
    /// The word at `at`, without the spaces around it.
    pub fn word(&self, at: usize) -> Range<usize> {
        let from = self.text[..at].rfind(char::is_whitespace).map_or(0, |i| i + self.text[i..].chars().next().map_or(1, char::len_utf8));
        from..at + self.text[at..].find(char::is_whitespace).unwrap_or(self.text.len() - at)
    }
}

/// Windows counts text in UTF-16 units.
pub fn units(s: &str, at: usize) -> u32 { s[..s.floor_char_boundary(at)].encode_utf16().count() as u32 }
/// The byte of UTF-16 unit `at`, or of the character it is in the middle of.
pub fn byte(s: &str, at: u32) -> usize {
    let mut n = 0;
    s.char_indices().find(|(_, c)| { n += c.len_utf16() as u32; n > at }).map_or(s.len(), |(i, _)| i)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn said(d: &mut Doc, id: u32, s: &str) { d.begin(id); d.say(id, s, ""); d.done(id); }

    #[test]
    fn speech_goes_to_the_caret_with_the_right_spaces() {
        let mut d = Doc::default();
        said(&mut d, 1, "Open the request.");
        said(&mut d, 2, "Then ship it.");
        assert_eq!(d.text(), "Open the request. Then ship it.");
        d.go(9, false); // behind "the "
        said(&mut d, 3, "Pull.");
        assert_eq!(d.text(), "Open the Pull request. Then ship it.");
        d.go(22, false); // between the two sentences
        said(&mut d, 4, "Check the tests.");
        assert_eq!(d.text(), "Open the Pull request. Check the tests. Then ship it.");
        assert_eq!(d.caret(), 39);
        d.select(9..13);
        said(&mut d, 5, "merge");
        assert_eq!(d.text(), "Open the merge request. Check the tests. Then ship it.");
        d.go(0, false);
        said(&mut d, 6, "سلام،");
        assert_eq!(d.text(), "سلام، Open the merge request. Check the tests. Then ship it.");
    }
    #[test]
    fn live_words_replace_only_themselves() {
        let mut d = Doc::default();
        said(&mut d, 1, "one two");
        d.go(3, false);
        d.begin(2);
        d.say(2, "and", " a");
        assert_eq!((d.text(), &d.text()[d.unsure()]), ("one and a two", " a"));
        d.say(2, "", " or");
        assert_eq!((d.text(), &d.text()[d.unsure()], d.caret()), ("one or two", "or", 6));
        d.write("!"); // typed while the speech still waits
        d.say(2, "or a half", "");
        assert_eq!(d.text(), "one or a half! two");
        d.select(4..9); // changed by hand: the late result has no place any more
        d.write("x");
        d.say(2, "late", "");
        assert_eq!((d.text(), d.has(2)), ("one xhalf! two", false));
        d.undo();
        d.undo();
        assert_eq!(d.text(), "one or two");
    }
    #[test]
    fn undo_never_loses_words_that_came_late() {
        let mut d = Doc::default();
        d.begin(1);
        d.say(1, "one", "");
        d.fresh();
        d.write("!");
        d.undo(); // the end of the speech is still on its way
        d.say(1, "one two", "");
        d.done(1);
        d.undo();
        assert_eq!(d.text(), "one two!");
        d.select(4..7);
        d.begin(2);
        d.say(2, "three", "");
        d.done(2);
        assert_eq!(d.text(), "one three!");
        d.undo();
        assert_eq!(d.text(), "one two!");
        d.go(99, false);
        assert_eq!((d.caret(), units("سلام", 3)), (8, 1));
        // Speaking on in the middle of words that still come goes behind them; a copy made meanwhile is forgotten too.
        let mut d = Doc::default();
        d.begin(1);
        d.say(1, "one two", "");
        d.fresh();
        d.go(2, false);
        d.begin(2);
        d.say(2, "four", "");
        d.say(1, "one two three", "");
        d.done(1);
        d.write("!");
        d.say(2, "four five", "");
        d.done(2);
        d.undo();
        assert_eq!(d.text(), "one two three four five!");
    }
    #[test]
    fn two_pieces_that_wait_keep_their_order() {
        let mut d = Doc::default();
        d.begin(1);
        d.begin(2);
        d.say(2, "second", "");
        d.say(1, "first", "");
        d.say(2, "second one", "");
        assert_eq!(d.text(), "firstsecond one".replace("firsts", "first s"));
        d.done(1);
        d.say(2, "", "");
        assert_eq!((d.text(), d.waits()), ("first ", true));
    }
    #[test]
    fn words_and_units() {
        let mut d = Doc::default();
        d.write("سير a\r\nb 😀x");
        assert_eq!(d.text(), "سير a b 😀x");
        let n = d.text().len();
        assert_eq!((d.word_back(n), d.word_back(7), d.word_on(0), d.word(8)), (11, 0, 6, 7..8));
        assert_eq!((units(d.text(), 11), byte(d.text(), 8), byte(d.text(), 9), byte(d.text(), 10), byte(d.text(), 99)), (8, 11, 11, 15, n));
    }
}
