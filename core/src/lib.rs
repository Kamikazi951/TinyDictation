//! Microphone audio in, live text out. One thread owns the speech model and loads it only while it is needed.
use std::{collections::VecDeque, path::{Path, PathBuf}, sync::mpsc::{Receiver, RecvTimeoutError, Sender, TryRecvError, channel}, time::Duration};
use tinyasr::{Event, Models, Options, Session, Word};

pub const RATE: usize = tinyasr::SAMPLE_RATE as usize;
/// The model leaves memory after this long without dictation.
const KEEP: Duration = Duration::from_secs(60);
/// Silence put before the speech: the recognizer can miss a first word that starts at once.
const LEAD: usize = RATE * 3 / 10;
/// Audio that changes no words for this long starts a new session, or its memory would grow without limit (tinyasr issue 127).
const DEAF: usize = RATE * 20;
/// What the new session hears again, so a word that begins just then is kept.
const OVERLAP: usize = RATE;

pub struct Files { pub asr: PathBuf, pub vad: PathBuf }

/// What the engine says, in order. Every dictation ends in exactly one `Done` or `Failed`, unless it is cancelled or dropped by a new one.
#[derive(Debug, Clone, PartialEq)]
pub enum Update {
    /// The whole text so far; `unsure` follows `sure` and may still change.
    Live { sure: String, unsure: String },
    Done(String),
    Failed(String),
}

enum Command { Start { lang: String, after_last: bool }, Audio(Vec<f32>), Finish, Cancel }
/// Every command names its dictation, so a late one from the last dictation cannot touch the next.
type Mail = (u32, Command);

pub struct Engine { tx: Sender<Mail>, last: u32 }

impl Engine {
    /// `out` is called on the engine's thread, with the number of the dictation.
    pub fn new(files: Files, out: impl Fn(u32, Update) + Send + 'static) -> Engine {
        let (tx, rx) = channel();
        std::thread::spawn(move || run(&files, rx, &out));
        Engine { tx, last: 0 }
    }
    /// Starts a dictation. One that still runs is dropped, or with `after_last` gets to its end first.
    pub fn start(&mut self, lang: &str, after_last: bool) -> Voice {
        self.last += 1;
        let v = Voice { tx: self.tx.clone(), id: self.last };
        v.send(Command::Start { lang: lang.into(), after_last });
        v
    }
}

/// One dictation, for the thread that has the microphone.
#[derive(Clone)]
pub struct Voice { tx: Sender<Mail>, pub id: u32 }

impl Voice {
    /// Mono, 16 kHz, -1 to 1. Audio sent while the model still loads waits its turn; nothing is lost.
    pub fn audio(&self, samples: Vec<f32>) { self.send(Command::Audio(samples)); }
    pub fn finish(&self) { self.send(Command::Finish); }
    pub fn cancel(&self) { self.send(Command::Cancel); }
    fn send(&self, c: Command) { let _ = self.tx.send((self.id, c)); }
}

/// Commands in order, except that the dictation in work gets its own first.
struct Inbox { rx: Receiver<Mail>, later: VecDeque<Mail> }
enum Got { Mine(Command), Nothing, Over }

impl Inbox {
    fn next(&mut self, id: u32, wait: bool) -> Got {
        if let Some(i) = self.later.iter().position(|(of, _)| *of == id) { return Got::Mine(self.later.remove(i).unwrap().1); }
        loop {
            let mail = if wait { self.rx.recv().map_err(|_| TryRecvError::Disconnected) } else { self.rx.try_recv() };
            match mail {
                Ok((of, c)) if of == id => return Got::Mine(c),
                Ok(mail) => {
                    let drops_us = matches!(mail.1, Command::Start { after_last: false, .. });
                    if drops_us { self.later.clear(); }
                    self.later.push_back(mail);
                    if drops_us { return Got::Over; }
                }
                Err(TryRecvError::Empty) => return Got::Nothing,
                Err(TryRecvError::Disconnected) => return Got::Over, // the program is closing
            }
        }
    }
}

fn run(files: &Files, rx: Receiver<Mail>, out: &impl Fn(u32, Update)) {
    let (mut models, mut inbox) = (None, Inbox { rx, later: VecDeque::new() });
    loop {
        let mail = match inbox.later.pop_front() {
            Some(m) => Ok(m),
            None if models.is_some() => inbox.rx.recv_timeout(KEEP),
            None => inbox.rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match mail {
            Ok((id, Command::Start { lang, .. })) => {
                let loaded = match &models {
                    Some(m) => Ok(m),
                    None => load(files).map(|m| &*models.insert(m)),
                };
                if let Err(e) = loaded.and_then(|m| dictate(m, id, &lang, &mut inbox, &|u| out(id, u))) { out(id, Update::Failed(e)); }
            }
            Ok(_) => {} // the rest of a dictation that is over
            Err(RecvTimeoutError::Timeout) => models = None,
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

pub fn load(files: &Files) -> Result<Models, String> {
    let name = |p: &Path| p.file_name().unwrap_or_default().to_string_lossy().into_owned();
    for p in [&files.asr, &files.vad] { if !p.exists() { return Err(format!("Speech model not found: {}", name(p))); } }
    let mut m = Models::load_file(&files.asr, &files.vad).map_err(|e| format!("Speech model did not load: {e}"))?;
    // Half of the logical processors are real cores; more than four brings nothing.
    m.set_threads(std::thread::available_parallelism().map_or(1, |n| n.get() / 2).clamp(1, 4));
    Ok(m)
}

fn dictate(m: &Models, id: u32, lang: &str, inbox: &mut Inbox, out: &impl Fn(Update)) -> Result<(), String> {
    let mut d = Dictation::new(m, lang)?;
    loop {
        // Everything that waited goes in at once, or a slow start would show old words one after the other.
        let (mut got, mut heard) = (inbox.next(id, true), Vec::new());
        while let Got::Mine(Command::Audio(a)) = &got {
            heard.extend_from_slice(a);
            got = inbox.next(id, false);
        }
        if matches!(got, Got::Over | Got::Mine(Command::Cancel)) { return Ok(()); }
        if !heard.is_empty() && let Some(u) = d.push(&heard)? { out(u); }
        if matches!(got, Got::Mine(Command::Finish)) { out(Update::Done(d.finish())); return Ok(()); }
    }
}

/// `low_cpu` costs a third of the work and gives the last text twice as fast; on our recordings it also lost fewer words.
fn options() -> Options { Options { low_cpu: true, ..Options::default() } }

/// One dictation, from the first sound to the final text.
pub struct Dictation<'m> { m: &'m Models, lang: String, session: Session<'m>, text: Transcript, deaf: usize, recent: Vec<f32> }

impl<'m> Dictation<'m> {
    pub fn new(m: &'m Models, lang: &str) -> Result<Self, String> {
        let mut session = Session::new(m, lang, options())?;
        session.push(&[0.0; LEAD]);
        Ok(Dictation { m, lang: lang.into(), session, text: Transcript::default(), deaf: 0, recent: Vec::new() })
    }
    /// The new text, when it changed.
    pub fn push(&mut self, audio: &[f32]) -> Result<Option<Update>, String> {
        let events = self.session.push(audio);
        let before = self.text.last();
        let mut changed = !events.is_empty();
        self.text.take(events);
        self.deaf = if self.text.last() == before { self.deaf + audio.len() } else { 0 };
        self.recent.extend_from_slice(audio);
        self.recent.drain(..self.recent.len().saturating_sub(OVERLAP));
        if self.deaf > DEAF {
            let events = self.session.finish();
            self.text.end(events);
            changed = true;
            self.session = Session::new(self.m, &self.lang, options())?;
            self.session.push(&self.recent);
            self.deaf = 0;
        }
        Ok(changed.then(|| self.text.live()))
    }
    pub fn finish(mut self) -> String {
        let events = self.session.finish();
        self.text.end(events);
        self.text.last()
    }
}

/// Puts the recognizer's events together to one text.
#[derive(Default)]
struct Transcript { fixed: String, open: String, tail: String }

impl Transcript {
    fn take(&mut self, events: Vec<Event>) {
        for e in events {
            match e {
                Event::Commit(words) => { add(&mut self.fixed, &words); self.open.clear(); self.tail.clear(); }
                Event::Replace(words) => { self.fixed.clear(); add(&mut self.fixed, &words); }
                Event::Partial { open, tail } => {
                    // a space of its own before each part, as `add` puts it between words
                    (self.open, self.tail) = (after(&self.fixed, &open), String::new());
                    self.tail = after(if self.open.is_empty() { &self.fixed } else { &self.open }, &tail);
                }
                Event::Eou { .. } => {}
            }
        }
    }
    /// The last events of a session. When it has no final word on what is on the screen, that stays as it is.
    fn end(&mut self, events: Vec<Event>) {
        let seen = format!("{}{}", self.open, self.tail);
        let decided = events.iter().any(|e| matches!(e, Event::Commit(_) | Event::Replace(_)));
        self.take(events);
        if !decided { self.fixed.push_str(&seen); self.open.clear(); self.tail.clear(); }
    }
    fn live(&self) -> Update { Update::Live { sure: format!("{}{}", self.fixed, self.open), unsure: self.tail.clone() } }
    fn last(&self) -> String { format!("{}{}{}", self.fixed, self.open, self.tail) }
}

/// Line breaks and other control characters become spaces: in a chat, a typed line break would send the message.
fn add(text: &mut String, words: &[Word]) {
    for w in words {
        let word: String = w.text.split(|c: char| c.is_control()).filter(|s| !s.is_empty()).collect::<Vec<_>>().join(" ");
        if word.is_empty() { continue; }
        if !w.join && !text.is_empty() { text.push(' '); }
        text.push_str(&word);
    }
}
fn after(before: &str, words: &[Word]) -> String {
    let mut s = String::new();
    add(&mut s, words);
    if !s.is_empty() && !before.is_empty() && !words[0].join { s.insert(0, ' '); }
    s
}

/// Reads a 16 kHz, mono, 16-bit recording. For tests and measurements.
/// shortcut: takes the first chunk called "data", use a real WAV reader if users ever open files.
pub fn read_wav(path: &Path) -> Result<Vec<f32>, String> {
    let b = std::fs::read(path).map_err(|e| e.to_string())?;
    if b.len() < 44 || b[22..24] != [1, 0] || b[24..28] != (RATE as u32).to_le_bytes() || b[34..36] != [16, 0] { return Err("needs a 16 kHz mono 16-bit WAV file".into()); }
    let data = b.windows(4).position(|w| w == b"data").ok_or("no sound in the WAV file")? + 8;
    Ok(b.get(data..).unwrap_or_default().chunks_exact(2).map(|s| i16::from_le_bytes([s[0], s[1]]) as f32 / 32768.0).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn words(s: &str) -> Vec<Word> { s.split(' ').filter(|w| !w.is_empty()).map(|w| Word { text: w.into(), start: 0.0, end: 0.0, join: false }).collect() }
    fn partial(open: &str, tail: &str) -> Event { Event::Partial { open: words(open), tail: words(tail) } }

    #[test]
    fn live_text_is_replaced_and_committed_text_stays() {
        let mut t = Transcript::default();
        t.take(vec![partial("", "سلام")]);
        assert_eq!(t.live(), Update::Live { sure: "".into(), unsure: "سلام".into() });
        t.take(vec![partial("سلام", "كيداير")]);
        assert_eq!(t.live(), Update::Live { sure: "سلام".into(), unsure: " كيداير".into() });
        t.take(vec![Event::Commit(words("سلام كيداير؟")), partial("", "Claude")]);
        assert_eq!(t.live(), Update::Live { sure: "سلام كيداير؟".into(), unsure: " Claude".into() });
        t.take(vec![partial("Claude Code", "")]);
        assert_eq!(t.last(), "سلام كيداير؟ Claude Code");
    }
    #[test]
    fn words_on_the_screen_do_not_vanish_at_the_end() {
        let mut t = Transcript::default();
        t.take(vec![Event::Commit(words("سلام")), partial("Claude", "Code")]);
        t.end(vec![partial("", "")]);
        assert_eq!(t.last(), "سلام Claude Code");
        t.take(vec![partial("", "wrong")]);
        t.end(vec![Event::Commit(words("right")), partial("", "")]);
        assert_eq!(t.last(), "سلام Claude Code right");
    }
    #[test]
    fn no_line_break_ever_comes_out() {
        let mut t = Transcript::default();
        t.take(vec![Event::Commit(vec![Word { text: "a\r\nb".into(), start: 0.0, end: 0.0, join: false }, Word { text: "\n\n".into(), start: 0.0, end: 0.0, join: true }, Word { text: "c".into(), start: 0.0, end: 0.0, join: false }])]);
        assert_eq!(t.last(), "a b c");
    }
    #[test]
    fn a_missing_model_is_said_and_the_engine_goes_on() {
        let (tx, rx) = channel();
        let mut e = Engine::new(Files { asr: "none.tzf".into(), vad: "none.onnx".into() }, move |id, u| tx.send((id, u)).unwrap());
        for want in 1..=2 {
            let v = e.start("ar-MA", false);
            v.audio(vec![0.0; 100]);
            v.finish();
            let (id, u) = rx.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(id == want && matches!(&u, Update::Failed(s) if s.contains("none.tzf")), "{id} {u:?}");
        }
    }
    /// Needs the Arabic model in `models/`: cargo test --release -- --ignored
    #[test]
    #[ignore]
    fn a_late_cancel_does_not_touch_the_next_dictation() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../models");
        let (tx, rx) = channel();
        let mut e = Engine::new(Files { asr: root.join("ar.tzf"), vad: root.join("silero_vad.onnx") }, move |id, u| tx.send((id, u)).unwrap());
        let old = e.start("ar-MA", false);
        old.audio(vec![0.0; RATE]);
        let new = e.start("ar-MA", false);
        old.audio(vec![0.0; RATE]);
        old.cancel();
        new.audio(vec![0.0; RATE]);
        new.finish();
        let ends: Vec<_> = std::iter::from_fn(|| rx.recv_timeout(Duration::from_secs(3)).ok()).filter(|(_, u)| !matches!(u, Update::Live { .. })).collect();
        assert_eq!(ends, [(2, Update::Done(String::new()))]);
    }
    #[test]
    #[ignore]
    fn a_dictation_that_waits_loses_nothing_and_both_end() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../models");
        let (tx, rx) = channel();
        let mut e = Engine::new(Files { asr: root.join("ar.tzf"), vad: root.join("silero_vad.onnx") }, move |id, u| tx.send((id, u)).unwrap());
        let old = e.start("ar-MA", false);
        let new = e.start("ar-MA", true);
        new.audio(vec![0.0; RATE]);
        old.audio(vec![0.0; RATE]);
        new.finish();
        old.finish();
        let ends: Vec<_> = std::iter::from_fn(|| rx.recv_timeout(Duration::from_secs(3)).ok()).filter(|(_, u)| !matches!(u, Update::Live { .. })).collect();
        assert_eq!(ends, [(1, Update::Done(String::new())), (2, Update::Done(String::new()))]);
    }
}
