#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Hold the key, speak, let go: the text is typed where the cursor is.
mod clipboard;
mod doc;
mod fetch;
mod gfx;
mod list;
mod mic;
mod overlay;
mod own;
mod panel;
mod settings;
mod target;
mod update;
mod words;
use dictation_core::{Engine, Job, Update, langs::{self, AUTO, LANGS, LID, VAD}};
use doc::Doc;
use list::{Kind, List};
use mic::Mic;
use overlay::{Ear, INPUT, Mode, Move, Overlay, Part, Scene};
use panel::{First, Panel, Row};
use settings::{ALT, CTRL, SHIFT, Settings, WIN};
use words::{fill, t};
use std::{cell::RefCell, ops::RangeInclusive, path::PathBuf, sync::{Mutex, atomic::{AtomicU32, Ordering::Relaxed}, mpsc::{Receiver, TryRecvError, channel}}, time::{Duration, Instant}};
use windows::{Win32::{Graphics::Gdi::ScreenToClient, Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WAIT_OBJECT_0, WPARAM}, System::{LibraryLoader::GetModuleHandleW, RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification}, Threading::{CreateMutexW, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject}}, UI::{HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext}, Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, UnregisterHotKey, VIRTUAL_KEY, VK_BACK, VK_ESCAPE, VK_F4, VK_LBUTTON, VK_RBUTTON, VK_RETURN}, Shell::{NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NIN_BALLOONUSERCLICK, NOTIFYICONDATAW, Shell_NotifyIconW}, WindowsAndMessaging::*}}, core::{HSTRING, PCWSTR, w}};

const TRAY: u32 = WM_APP + 1;
/// The engine said something: see `MAIL`.
const ENGINE: u32 = WM_APP + 2;
/// The microphone of this dictation gave no sound.
const NO_MIC: u32 = WM_APP + 3;
/// The cursor of this dictation is in a password field.
const PASSWORD: u32 = WM_APP + 4;
/// It is not, and the text may be typed.
const CLEAR: u32 = WM_APP + 5;
/// The microphone of this dictation went away in the middle.
const MIC_GONE: u32 = WM_APP + 6;
/// The program was started once more: show the settings.
const OPEN_NOW: u32 = WM_APP + 7;
/// A button of a deck asks or tells something, see `App::deck`. deck/src/main.rs knows this number.
const DECK: u32 = WM_APP + 8;
/// A language came, or did not: see `FETCHED`.
const GOT: u32 = WM_APP + 9;
/// The installer asks us to end, once no text is on its way.
const LEAVE: u32 = WM_APP + 10;
/// There is a newer version, or getting it failed: see `REFUSED`.
const NEWER: u32 = WM_APP + 11;
/// Asks whether no dictation runs: 1 if so.
const FREE: u32 = WM_APP + 12;
/// The text that was cancelled was not for a password field, and may be kept.
const KEEP_IT: u32 = WM_APP + 13;
/// It is known where the user writes: see `WRITES`.
const PLACE: u32 = WM_APP + 14;
const KEY: i32 = 1;
const CANCEL_KEY: i32 = 2;
/// Esc with Ctrl and Shift held belongs to Windows (Task Manager), so while the keys are down Backspace cancels.
const CANCEL_HELD: i32 = 3;
/// The key with some of its modifiers already up: it repeats while it is held, and must not reach the other program.
/// One number for each set of modifiers from here on.
const EAT: i32 = 10;
const TICK: usize = 1;
const TRAY_AGAIN: usize = 2;
const PANEL_TICK: usize = 3;
const COPY_LAST: usize = 1;
const QUIT: usize = 2;
const OPEN: usize = 3;
const WORDS: usize = 4;
const UPDATE: usize = 5;
/// One number for each of `LANGS` from here on, and one more for Auto.
const SPEECH: usize = 100;
/// A press shorter than this is a tap: listen until the next press.
const TAP: Duration = Duration::from_millis(300);
/// A dictation begun with a tap ends by itself after this long without new words.
const FORGOTTEN: Duration = Duration::from_secs(60);
/// Or after this long in all, when a television goes on talking.
const LONGEST: Duration = Duration::from_secs(20 * 60);
/// A microphone that is muted stays under this; the quietest room does not.
const MUTED: f32 = 0.0001;
/// After a press on Enter or a click, the window that gets the text needs a moment to have the keyboard again.
const BACK: Duration = Duration::from_millis(400);
/// How long the other program may take to say whether the cursor is in a password field.
const ANSWER: Duration = Duration::from_millis(1500);
/// How long to wait for what is in the clipboard, before the text is typed instead.
const LOOK: Duration = Duration::from_millis(300);
/// A program that has not read the pasted text by now does not paste with Ctrl+V, or is busy.
const UNREAD: Duration = Duration::from_millis(1500);
/// The drawing objects stay this long after the last use.
const KEEP: Duration = Duration::from_secs(60);
const FRAME: u32 = 15;
const PANEL_CLASS: PCWSTR = w!("TinyDictationSettings");

static MAIL: Mutex<Vec<(u32, Update)>> = Mutex::new(Vec::new());
static FETCHED: Mutex<Vec<(String, Result<(), String>)>> = Mutex::new(Vec::new());
/// Why the update that the user asked for did not happen.
static REFUSED: Mutex<Option<String>> = Mutex::new(None);
static WRITES: Mutex<Option<(u32, target::Place)>> = Mutex::new(None);
static TASKBAR: AtomicU32 = AtomicU32::new(0);
thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

enum Phase {
    Idle,
    Listening { mic: Mic, since: Instant, held: bool, news: Instant },
    /// The key is up; the last words are on their way.
    Finishing,
    /// The microphone is closed and the user edits the text.
    Paused,
    /// The text is ready, and waits until the user has let go of Ctrl and Shift and the field is known to be no password.
    /// `asked` once the window that gets it has the keyboard and was asked about that. `old` brings what the clipboard has.
    Typing { since: Instant, asked: bool, clear: bool, old: Option<Receiver<Option<clipboard::Old>>> },
    /// The other program was told to paste it, and has not read it yet.
    Pasting { since: Instant },
    /// The text could not be typed: a click copies it.
    Stuck { since: Instant },
    Notice { since: Instant },
}

/// `doc` is the text so far. The user can speak on while the last words of the piece before still come, and with `editing` also change it by hand.
struct App { window: HWND, engine: Engine, wav: Option<PathBuf>, overlay: Option<Overlay>, phase: Phase, id: u32, doc: Doc, editing: bool, /// It ended by itself, so the user may be doing something else now.
    forgotten: bool, /// The loudest sample of this dictation, once there was sound.
    loud: Option<f32>, /// The last thing the user did while editing.
    touched: Instant, /// Where the mouse button went down.
    pressed: Option<Part>, /// The first half of a character that comes in two.
    half: Option<u16>, ear: Ear, tock: Instant, eating: bool, target: HWND, scene: Scene, last: String, /// The pieces that `last` came from.
    whose: RangeInclusive<u32>, /// A cancelled text and its pieces, until its field is known to be no password.
    dropped: Option<(RangeInclusive<u32>, String)>, /// The first piece of this dictation.
    first: u32, /// The text of the dictation before, and its first piece, when it was still waiting to be copied.
    owed: (u32, String), /// The shortcut was pressed before the last text was where it belongs.
    again: Option<Instant>, /// What the clipboard had before we put a text into it, and when that was.
    held: Option<(Instant, clipboard::Old)>, own: own::Own, used: Instant, smooth: bool, settings: Settings, /// The language to use as soon as it has come.
    wish: Option<String>, panel: Option<Panel>, /// Why the shortcut does not work, if so.
    trouble: Option<&'static str>, beat: u32, /// The button of a deck is down; when we last heard so.
    deck: Option<Instant> }

impl App {
    /// Nothing is spoken, edited or typed, so the program may close.
    fn free(&mut self) -> bool { matches!(self.phase, Phase::Idle | Phase::Notice { .. }) && self.give_back() }
    fn key(&mut self) {
        if self.settings.mods & ALT != 0 || self.settings.mods & (CTRL | SHIFT) == CTRL | SHIFT { target::not_alone(); }
        match &self.phase {
            Phase::Listening { .. } => { self.listening_ends(); self.hold_keys(); if self.editing { self.no_escape(); } }
            Phase::Paused => self.start(true),
            // That text is for another window, or on its way already: `tick` begins the next one right after it, if the key is still down.
            Phase::Pasting { .. } => self.again = Some(Instant::now()),
            Phase::Finishing | Phase::Typing { .. } if unsafe { GetForegroundWindow() } != self.target => self.again = Some(Instant::now()),
            Phase::Finishing | Phase::Typing { .. } => self.start(true),
            Phase::Idle | Phase::Stuck { .. } | Phase::Notice { .. } => self.start(false),
        }
    }
    /// 1 when a deck's button goes down, 2 when it goes up; it works like the shortcut. The answer says what is going on: bit 16 always,
    /// then 0 idle, 1 listening with the loudness in bits 8 to 15, 2 working, 3 something to look at on the screen.
    fn deck(&mut self, what: usize) -> usize {
        match what {
            1 => { self.deck = Some(Instant::now()); self.key(); }
            2 => self.deck = None,
            _ => if let Some(d) = &mut self.deck { *d = Instant::now(); }, // the plugin is still there, so the button is still down
        }
        1 << 16 | match &self.phase {
            Phase::Listening { .. } => 1 | ((self.ear.voice * 255.0) as usize) << 8,
            Phase::Finishing | Phase::Typing { .. } | Phase::Pasting { .. } => 2,
            Phase::Stuck { .. } => 3,
            Phase::Notice { .. } if self.scene.warning => 3,
            Phase::Notice { .. } | Phase::Idle | Phase::Paused => 0,
        }
    }
    /// What to recognize with, from what is on this PC. None when the language has not been downloaded.
    fn job(&self) -> Option<Job> {
        let auto = self.settings.lang == AUTO;
        let some = if auto { self.settings.candidates() } else { langs::find(&self.settings.lang).into_iter().collect() };
        let choices: Vec<_> = some.into_iter().filter_map(|l| Some((l.code.to_string(), fetch::path(l.model)?))).collect();
        (!choices.is_empty()).then_some(())?;
        Some(Job { choices, vad: fetch::path(&VAD)?, lid: if auto { fetch::path(&LID) } else { None }, words: self.own.words.clone() })
    }
    /// `on` when it goes into the text that is there.
    fn start(&mut self, on: bool) {
        if !on {
            self.target = unsafe { GetForegroundWindow() };
            self.owed = if matches!(self.phase, Phase::Stuck { .. }) { (*self.whose.start(), self.last.clone()) } else { Default::default() };
            (self.scene, self.doc, self.editing, self.loud) = (Scene::default(), Doc::default(), false, None);
            self.capsule(self.target);
            // There we could neither type nor see that the key is up, and the microphone would stay open.
            if target::out_of_reach(self.target) { return self.notice(t("admin")); }
        }
        self.own = own::load();
        let Some(job) = self.job() else { if on { return say(self.window, t("get_language")); } return self.notice(t("get_language")); };
        self.forgotten = false;
        self.scene.mode = Mode::Opening;
        self.hold_keys();
        self.beat(FRAME);
        let voice = self.engine.start(job, on);
        self.id = voice.id;
        if !on { self.first = self.id; }
        self.doc.begin(self.id);
        let (none, gone) = (self.poster(NO_MIC), self.poster(MIC_GONE));
        let mic = Mic::start(voice, self.settings.mic.clone(), self.wav.clone(), move |heard| if heard { gone() } else { none() });
        if !self.editing {
            let (password, window, id, target) = (self.poster(PASSWORD), self.window.0 as isize, self.id, self.target.0 as isize);
            std::thread::spawn(move || {
                if target::in_password_field() { return password(); }
                // A browser knows its text fields only a moment after somebody has asked for the first time.
                for wait in [0, 200, 800] {
                    std::thread::sleep(Duration::from_millis(wait));
                    // Another window says nothing about this one, and our own can have the keyboard too.
                    if unsafe { GetForegroundWindow() }.0 as isize != target { break; }
                    let Some(at) = target::place(wait == 0) else { continue };
                    *WRITES.lock().unwrap() = Some((id, at));
                    post(window, PLACE, id);
                    if at.line.is_some() { break; } // so it does not move again later
                }
            });
        }
        self.phase = Phase::Listening { mic, since: Instant::now(), held: true, news: Instant::now() };
        self.sync();
        self.draw();
    }
    /// Shows the text as it is now.
    fn sync(&mut self) {
        let show = self.settings.live || self.editing;
        self.scene.text = if show { self.doc.text().into() } else { String::new() };
        self.scene.unsure = if show { self.doc.unsure() } else { 0..0 };
        self.scene.caret = self.editing.then(|| (self.doc.anchor(), self.doc.caret()));
    }
    fn mods(&self) -> HOT_KEY_MODIFIERS { HOT_KEY_MODIFIERS(self.settings.mods) }
    /// The shortcut itself. False when another program has it.
    fn bind(&self) -> bool { unsafe { RegisterHotKey(Some(self.window), KEY, self.mods() | MOD_NOREPEAT, self.settings.key).is_ok() } }
    fn unbind(&self) { unsafe { let _ = UnregisterHotKey(Some(self.window), KEY); } }
    /// The keys that are ours only during a dictation.
    fn hold_keys(&mut self) {
        // SAFETY: plain calls with our own window.
        unsafe {
            let _ = RegisterHotKey(Some(self.window), CANCEL_KEY, MOD_NOREPEAT, VK_ESCAPE.0 as u32);
            let _ = RegisterHotKey(Some(self.window), CANCEL_HELD, self.mods() | MOD_NOREPEAT, VK_BACK.0 as u32);
            for some in (0..self.settings.mods).filter(|m| m & self.settings.mods == *m) { let _ = RegisterHotKey(Some(self.window), EAT + some as i32, HOT_KEY_MODIFIERS(some), self.settings.key); }
        }
        self.eating = true;
    }
    fn beat(&mut self, ms: u32) { if self.beat != ms { self.beat = ms; unsafe { if ms == 0 { let _ = KillTimer(Some(self.window), TICK); } else { SetTimer(Some(self.window), TICK, ms, None); } } } }
    /// Makes the capsule, or brings it to the screen in use. Without one the text is still typed, and the next time tries again.
    fn capsule(&mut self, near: HWND) {
        self.smooth = animations();
        let ready = match &mut self.overlay {
            Some(o) => o.place(near),
            None => Overlay::new(self.window, near).map(|o| self.overlay = Some(o)),
        };
        if ready.is_err() { self.overlay = None; }
        if let Some(o) = &mut self.overlay { o.light = self.settings.light(); }
    }
    /// Something another thread calls to tell this one about the current dictation.
    fn poster(&self, message: u32) -> impl FnOnce() + Send + 'static {
        let (window, id) = (self.window.0 as isize, self.id);
        move || post(window, message, id)
    }
    /// False when there is nothing on the screen.
    fn draw(&mut self) -> bool {
        match self.overlay.as_mut().map(|o| o.show(&self.scene, self.smooth)) {
            Some(Ok(on)) => on,
            Some(Err(_)) => { // the graphics driver restarted, say
                self.overlay = None;
                if self.editing { self.give_up(); }
                false
            }
            None => false,
        }
    }
    fn engine_said(&mut self, id: u32, u: Update) {
        match u {
            Update::Language(code) => { if self.settings.heard != code { self.settings.heard = code; self.settings.save(); } return; }
            Update::Missing(l) => return say(self.window, &fill("sounded_like", &[("language", words::language_of(l))])),
            _ if !self.doc.has(id) || !matches!(self.phase, Phase::Listening { .. } | Phase::Paused | Phase::Finishing) => return,
            Update::Live { sure, unsure } => {
                self.doc.say(id, &self.own.correct(&sure), &self.own.correct(&unsure));
                if let Phase::Listening { news, .. } = &mut self.phase { *news = Instant::now(); }
            }
            Update::Done(text) => { self.doc.say(id, &self.own.correct(&text), ""); self.doc.done(id); }
            Update::Failed(why) => return self.failed(id, &why),
        }
        self.sync();
        self.settle();
    }
    /// Once every piece has come and nobody edits, the text goes where it belongs.
    fn settle(&mut self) {
        if !matches!(self.phase, Phase::Finishing) || self.doc.waits() { return; }
        if self.doc.text().trim().is_empty() { return self.notice(t(if self.loud.is_some_and(|l| l < MUTED) { "no_sound" } else { "heard_nothing" })); }
        self.keep(self.first..=self.id, self.doc.text().trim().into());
        self.scene.mode = Mode::Working;
        self.phase = Phase::Typing { since: Instant::now(), asked: false, clear: false, old: None };
        self.ask();
    }
    /// What "Copy last text" gives from now on.
    fn keep(&mut self, pieces: RangeInclusive<u32>, text: String) {
        let (first, before) = &self.owed;
        (self.whose, self.last) = if before.is_empty() { (pieces, text) } else { (*first..=*pieces.end(), format!("{before} {text}")) };
    }
    /// Gives the keyboard back to the window that gets the text, if it was here, and asks it what it has there.
    fn ask(&mut self) {
        let here = self.overlay.as_ref().is_some_and(Overlay::focused);
        // Held down, Enter would go on in the other program and send the text half typed.
        if here && (target::down(VK_RETURN) || target::down(VK_LBUTTON)) { return; }
        if here { unsafe { let _ = SetForegroundWindow(self.target); } }
        let (to, old) = channel();
        // With "Copy to clipboard" nothing has to be put back.
        if self.give_back() && !self.settings.copy { std::thread::spawn(move || to.send(clipboard::look())); }
        self.phase = Phase::Typing { since: Instant::now(), asked: true, clear: false, old: Some(old) };
        let (password, clear) = (self.poster(PASSWORD), self.poster(CLEAR)); // the cursor may have moved since the start
        std::thread::spawn(move || { if here { std::thread::sleep(BACK / 4); } if target::in_password_field() { password() } else { clear() } });
    }
    /// What was said before it failed can still be used.
    fn failed(&mut self, id: u32, why: &str) {
        self.doc.done(id);
        if self.editing {
            if id == self.id { self.listening_ends(); }
            self.sync();
            return say(self.window, why);
        }
        if self.doc.text().trim().is_empty() { return self.notice(why); }
        self.give_up();
    }
    /// The text cannot be typed now, but it can be copied.
    fn give_up(&mut self) {
        if self.doc.text().trim().is_empty() { return self.idle(); }
        self.keep(self.first..=self.id, self.doc.text().trim().into());
        self.stuck();
    }
    /// The text that goes into the other program. With a space, so the next dictation does not stick to this one.
    fn text(&self) -> String { target::safe(&format!("{} ", self.doc.text().trim())) }
    /// Puts the text where the cursor is: all at once where that works, and else as key presses.
    fn insert(&mut self) {
        let Phase::Typing { since, old, .. } = &self.phase else { return };
        let old = match old.as_ref().map(Receiver::try_recv) {
            Some(Err(TryRecvError::Empty)) if since.elapsed() < LOOK => return, // `tick` comes again
            r => r.and_then(Result::ok).flatten(),
        };
        let text = self.text();
        // While the shortcut is on V, the paste would only reach ourselves.
        let old = if self.settings.copy { Some(clipboard::to_stay(self.doc.text().trim())) } else { old };
        if self.settings.key != 0x56 && let Some(old) = old && target::pastes(self.target, &text) {
            let promised = clipboard::promise(self.window, &text, &old);
            self.held = Some((Instant::now(), old));
            if promised { target::press_paste(self.target); self.phase = Phase::Pasting { since: Instant::now() }; return; }
            self.give_back();
        }
        if self.settings.copy { clipboard::copy(self.window, self.doc.text().trim()); }
        self.type_it();
    }
    fn type_it(&mut self) { if target::type_text(&self.text()) { self.idle() } else { self.stuck() } }
    /// Whether the window that gets the text has the keyboard and would take it.
    fn there(&self) -> bool { let w = self.target; !w.is_invalid() && unsafe { GetForegroundWindow() } == w && !target::ours(w) && !target::out_of_reach(w) }
    /// Gives the clipboard what it had before our text. False when another program has it open just now.
    fn give_back(&mut self) -> bool {
        let done = self.held.as_ref().is_none_or(|h| clipboard::put_back(self.window, &h.1));
        if done { self.held = None; }
        done
    }
    /// The user copies something of ours, which then stays.
    fn copy(&mut self, text: &str) -> bool { let done = clipboard::copy(self.window, text); if done { self.held = None; } done }

    /// Stops the microphone and lets the user change the text, from this place on.
    fn edit(&mut self, at: usize) {
        self.listening_ends();
        if !self.editing { self.doc.fresh(); }
        (self.phase, self.editing, self.forgotten, self.touched) = (Phase::Paused, true, false, Instant::now());
        self.no_escape(); // here the key comes to us anyway
        self.doc.go(at, false);
        if let Some(o) = &self.overlay { o.focus(); }
        self.sync();
    }
    /// The text is as it should be.
    fn edited(&mut self) {
        self.editing = false;
        self.listening_ends();
        self.phase = Phase::Finishing;
        self.doc.go(usize::MAX, false);
        self.sync();
        if self.doc.text().trim().is_empty() && !self.doc.waits() { return self.idle(); }
        self.settle();
    }
    /// The mouse and the keyboard over the pill and the text.
    fn input(&mut self, msg: u32, key: u32, l: LPARAM) {
        // The places in the text are those of the picture, so it must show the text as it is now.
        if matches!(self.phase, Phase::Listening { .. } | Phase::Finishing | Phase::Paused) { self.sync(); self.draw(); }
        let Some(o) = &mut self.overlay else { return };
        let at = |o: &Overlay| o.text_at(l.0 as i16 as i32, (l.0 >> 16) as i16 as i32);
        match msg {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
                self.pressed = o.under();
                if self.pressed != Some(Part::Card) || !matches!(self.phase, Phase::Listening { .. } | Phase::Finishing | Phase::Paused) { return; }
                let Some(at) = at(o) else { return };
                if !self.editing || msg == WM_LBUTTONDOWN && key & 4 == 0 { return self.edit(at); } // 4: with Shift
                if msg == WM_LBUTTONDBLCLK { self.doc.select(self.doc.word(at)); self.pressed = None; } else { self.doc.go(at, true); }
            }
            WM_MOUSEMOVE => { if self.editing && self.pressed == Some(Part::Card) && let Some(at) = at(o) { self.doc.go(at, true); } }
            WM_LBUTTONUP => { let p = o.part(l.0 as i16 as i32, (l.0 >> 16) as i16 as i32); if self.pressed.take() == p && let Some(p) = p { return self.clicked(p); } }
            WM_MOUSEWHEEL if self.editing => o.wheel((key >> 16) as i16 as f32 / 120.0),
            WM_KEYDOWN if self.editing => return self.edit_key(key),
            WM_CHAR if self.editing => {
                let unit = key as u16;
                let s = match (self.half.take(), unit) {
                    (_, 0xd800..=0xdbff) => { self.half = Some(unit); return; }
                    (Some(first), 0xdc00..=0xdfff) => String::from_utf16_lossy(&[first, unit]),
                    _ => String::from_utf16_lossy(&[unit]),
                };
                if s.chars().any(char::is_control) { return; }
                self.listening_ends();
                self.doc.write(&s);
            }
            _ => return,
        }
        self.touched = Instant::now();
        self.sync();
    }
    fn edit_key(&mut self, key: u32) {
        let held = |k: u32| target::down(VIRTUAL_KEY(k as u16));
        let (shift, ctrl) = (held(0x10), held(0x11) && !held(0x12)); // with Alt it is AltGr, which writes letters
        let Some(o) = &self.overlay else { return };
        let (d, at) = (&self.doc, self.doc.caret());
        let how = match key { 0x25 => Some(Move::Left), 0x27 => Some(Move::Right), 0x26 => Some(Move::Up), 0x28 => Some(Move::Down), 0x24 => Some(Move::Home), 0x23 => Some(Move::End), _ => None };
        let on = (how == Some(Move::Left)) == o.right_to_left(); // the way the text runs
        let end = d.text().len();
        let to = match how {
            Some(Move::Left | Move::Right) if ctrl => Some(if on { d.word_on(at) } else { d.word_back(at) }),
            // An arrow first only ends the selection, at that side.
            Some(Move::Left | Move::Right) if !shift && !d.selection().is_empty() => Some(if on { d.selection().end } else { d.selection().start }),
            Some(Move::Home) if ctrl => Some(0),
            Some(Move::End) if ctrl => Some(end),
            Some(how) => o.moved(at, how),
            None => None,
        };
        // Up to where Backspace and Delete take away.
        let away = match key {
            0x08 if ctrl => Some(d.word_back(at)),
            0x08 => Some(d.text()[..at].char_indices().next_back().map_or(0, |c| c.0)),
            0x2e if ctrl => Some(d.word_on(at)),
            0x2e => o.moved(at, Move::On),
            _ => None,
        };
        if to.is_none() && away.is_none() && !matches!(key, 0x0d | 0x1b) && !(ctrl && matches!(key, 0x41 | 0x43 | 0x56 | 0x58 | 0x5a)) { return; }
        self.listening_ends();
        let picked = self.doc.text()[self.doc.selection()].to_string();
        match key {
            0x0d => return self.edited(),
            0x1b => return self.idle(),
            _ if to.is_some() => self.doc.go(to.unwrap(), shift),
            _ if away.is_some() => { if picked.is_empty() { self.doc.go(away.unwrap(), true); } self.doc.write(""); }
            0x41 => self.doc.select(0..end),
            0x43 | 0x58 if picked.is_empty() => {}
            0x43 => { self.copy(&picked); }
            0x58 => if self.copy(&picked) { self.doc.write(""); },
            0x56 => if let Some(s) = clipboard::read(self.window) { self.doc.write(&s); },
            _ => self.doc.undo(),
        }
        self.touched = Instant::now();
        self.sync();
    }
    /// The menu took the keyboard. The next words are for the window that had it, not for ours.
    fn step_back(&mut self) {
        // SAFETY: plain calls with windows that may be gone.
        unsafe {
            if GetForegroundWindow() != self.window { return; }
            if !self.free() { let _ = SetForegroundWindow(self.target); return; }
            // Hiding the window in front makes Windows choose the one behind it. Ours has no size, so nothing shows.
            let _ = ShowWindow(self.window, SW_SHOWNA);
            let _ = ShowWindow(self.window, SW_HIDE);
        }
    }
    /// Says it in the capsule, for a moment. Whatever ran is over.
    fn notice(&mut self, text: &str) {
        self.no_escape();
        self.editing = false;
        self.scene = Scene { mode: Mode::Label, label: text.into(), warning: true, ..Default::default() };
        self.phase = Phase::Notice { since: Instant::now() };
        self.beat(FRAME);
    }
    fn no_escape(&self) { for id in [CANCEL_KEY, CANCEL_HELD] { unsafe { let _ = UnregisterHotKey(Some(self.window), id); } } }
    fn idle(&mut self) {
        if let Phase::Listening { mic, .. } = &self.phase { mic.cancel(); }
        // It is not typed, but it can still be copied, if it was no password: Esc may have been meant for another program.
        if matches!(self.phase, Phase::Listening { .. } | Phase::Finishing | Phase::Paused) && !self.doc.text().trim().is_empty() {
            self.dropped = Some((self.first..=self.id, self.doc.text().trim().into()));
            let (password, keep) = (self.poster(PASSWORD), self.poster(KEEP_IT));
            std::thread::spawn(move || {
                // Our own window gives the keyboard back once Esc is up.
                for _ in 0..40 { if !target::ours(unsafe { GetForegroundWindow() }) { break; } std::thread::sleep(BACK / 8); }
                if target::in_password_field() { password() } else { keep() }
            });
        }
        (self.editing, self.scene.caret) = (false, None);
        self.id = 0; // nothing that still comes counts
        self.no_escape();
        self.phase = Phase::Idle;
        self.used = Instant::now();
        self.scene.mode = Mode::Closed; // `tick` goes on until it has faded away
        self.beat(FRAME);
    }
    fn tick(&mut self) {
        let key = VIRTUAL_KEY(self.settings.key as u16);
        let dt = std::mem::replace(&mut self.tock, Instant::now()).elapsed().as_secs_f32().min(0.1);
        let down = target::down(key) || self.deck.is_some_and(|d| d.elapsed() < Duration::from_secs(1));
        if self.eating && !target::down(key) {
            self.eating = false;
            for id in (EAT..EAT + 16).chain([CANCEL_HELD]) { unsafe { let _ = UnregisterHotKey(Some(self.window), id); } }
        }
        let (taken, keys) = (clipboard::taken(), target::modifiers_down() || target::down(VK_RBUTTON));
        let typed = !matches!(self.phase, Phase::Pasting { .. });
        if let Some(h) = &mut self.held && clipboard::over(h.0.elapsed(), taken, typed, keys) {
            // A program that hangs must not find there what the user had copied, once it comes to our Ctrl+V. One that answers while its page hangs cannot be told.
            if !taken && target::busy(self.target) { h.0 = Instant::now(); } else { self.give_back(); }
        }
        if !down { self.again = None; }
        if matches!(self.phase, Phase::Idle | Phase::Stuck { .. } | Phase::Notice { .. }) && let Some(pressed) = self.again.take() {
            self.start(false);
            // The key has been down since then, so it may be no tap any more.
            if let Phase::Listening { since, .. } = &mut self.phase { *since = pressed.max(*since - TAP); }
            return;
        }
        // With Ctrl and Shift held Windows opens Task Manager for it, but nobody wants the text any more.
        if matches!(self.phase, Phase::Listening { .. } | Phase::Finishing) && target::down(VK_ESCAPE) { return self.idle(); }
        // Until Enter, Esc and Alt+F4 are up again they must not reach the other program, not even by our window going away.
        if !self.editing && [VK_RETURN, VK_ESCAPE, VK_F4, VK_LBUTTON].into_iter().any(target::down) && self.overlay.as_ref().is_some_and(Overlay::focused) { return; }
        if !self.editing && !matches!(self.phase, Phase::Typing { .. }) && self.overlay.as_ref().is_some_and(Overlay::focused) { unsafe { let _ = SetForegroundWindow(self.target); } }
        match &mut self.phase {
            Phase::Idle => {
                if self.draw() || self.eating || self.held.is_some() { return; }
                if self.used.elapsed() >= KEEP - Duration::from_secs(1) { self.overlay = None; self.beat(0); } else { self.beat(KEEP.as_millis() as u32); }
                return;
            }
            Phase::Listening { mic, since, held, news } => {
                self.scene.mode = if mic.level().is_some() { Mode::Listening } else { Mode::Opening };
                if let Some(l) = mic.level() { self.ear.hear(l, dt); self.loud = Some(self.loud.unwrap_or(0.0).max(l)); }
                self.scene.voice = self.ear.voice;
                self.scene.warning = since.elapsed() > Duration::from_secs(2) && self.loud.is_some_and(|l| l < MUTED);
                self.scene.buttons = !*held || self.editing;
                let mut over = !*held && (news.elapsed() > FORGOTTEN || since.elapsed() > LONGEST);
                self.forgotten = over && !self.editing;
                if *held && !down { *held = false; over |= since.elapsed() >= TAP; }
                if over { self.listening_ends(); }
            }
            Phase::Paused => {
                self.scene.mode = Mode::Paused;
                if self.touched.elapsed() > FORGOTTEN { self.give_up(); }
            }
            Phase::Finishing => self.scene.mode = Mode::Working,
            Phase::Typing { asked: false, since, .. } => if since.elapsed() > Duration::from_secs(5) { self.stuck(); } else { self.ask(); },
            Phase::Typing { .. } if self.again.is_some() => self.stuck(), // they already want to speak in another window
            Phase::Typing { since, clear, .. } => {
                let (waited, clear) = (since.elapsed(), *clear);
                if !target::modifiers_down() && clear {
                    if self.forgotten { self.stuck(); } else if self.there() { self.insert(); } else if waited > BACK { self.stuck(); }
                } else if waited > if clear { Duration::from_secs(5) } else { ANSWER } { self.stuck(); }
            }
            Phase::Pasting { since } => {
                let waited = since.elapsed();
                if clipboard::taken() { self.idle(); } else if waited > UNREAD {
                    // Nobody reads it, so it is typed. The clipboard stays empty until `tick` gives it back: a program that was only busy still comes to our Ctrl+V, and must find neither the text again nor what the user had copied.
                    let away = clipboard::put_back(self.window, &clipboard::Old::default());
                    if clipboard::taken() { self.idle(); } else if away && !target::modifiers_down() && self.there() { self.type_it(); } else if away || waited > UNREAD * 2 { self.stuck(); }
                }
            }
            Phase::Stuck { since } => {
                if since.elapsed() > Duration::from_secs(15) { return self.idle(); }
            }
            // Long enough to read it.
            Phase::Notice { since } => if since.elapsed() > Duration::from_millis((1500 + 50 * self.scene.label.chars().count() as u64).min(6000)) { return self.idle(); },
        }
        let clicks = matches!(self.phase, Phase::Listening { .. } | Phase::Finishing | Phase::Paused | Phase::Stuck { .. });
        if let Some(o) = &mut self.overlay { o.follow_mouse(clicks); }
        self.draw();
    }
    fn stuck(&mut self) {
        // "Copy to clipboard" is for every text, and this one is known to be no password.
        if self.settings.copy && matches!(self.phase, Phase::Typing { clear: true, .. } | Phase::Pasting { .. }) { self.copy(&self.doc.text().trim().to_string()); }
        self.no_escape();
        self.editing = false;
        self.scene = Scene { mode: Mode::Label, text: self.last.clone(), label: t("click_copy").into(), warning: true, ..Default::default() };
        self.phase = Phase::Stuck { since: Instant::now() };
    }
    fn copy_last(&mut self) {
        if self.overlay.is_none() || matches!(self.phase, Phase::Idle) {
            // Where the user just clicked, not where they dictated.
            let mut p = POINT::default();
            let near = unsafe { let _ = GetCursorPos(&mut p); WindowFromPoint(p) };
            self.capsule(near);
        }
        if self.copy(&self.last.clone()) { self.notice(t("copied")); self.scene.warning = false; } else { self.notice(t("clipboard_busy")); }
    }
    fn clicked(&mut self, part: Part) {
        match (&self.phase, part) {
            (Phase::Stuck { .. }, _) => self.copy_last(),
            (Phase::Listening { .. } | Phase::Paused, Part::Cancel) => self.idle(),
            (Phase::Listening { .. } | Phase::Paused, Part::Done) => {
                // Begun in a window that is no longer in front: this click lets us bring it back.
                if self.editing && unsafe { GetForegroundWindow() } != self.target && let Some(o) = &self.overlay { o.focus(); }
                self.edited();
            }
            (Phase::Paused, Part::Rest) => self.start(true),
            (Phase::Listening { .. }, Part::Rest) if self.editing => self.listening_ends(),
            _ => {}
        }
    }
    fn listening_ends(&mut self) {
        let Phase::Listening { mic, .. } = &self.phase else { return };
        mic.finish();
        self.phase = if self.editing { Phase::Paused } else { Phase::Finishing };
        if self.editing { self.no_escape(); self.touched = Instant::now(); }
    }

    fn open_panel(&mut self) {
        if self.panel.is_none() {
            self.smooth = animations();
            // Without a language there is nothing to set yet: first get one.
            let code = || fetch::coming().or_else(|| Some(self.settings.lang.clone()).filter(|l| l != AUTO)).unwrap_or_else(|| settings::spoken().into());
            let first = self.job().is_none().then(|| First::new(code()));
            match Panel::new(PANEL_CLASS, &self.settings, settings::starts_with_windows(), first) { Ok(p) => self.panel = Some(p), Err(e) => { say(self.window, &fill("not_opened", &[("why", &e.message())])); return; } }
            self.show_panel();
        }
        if let Some(p) = &self.panel { unsafe { let _ = ShowWindow(p.window, if p.minimised() { SW_RESTORE } else { SW_SHOW }); let _ = SetForegroundWindow(p.window); } }
        // What Windows told the window meanwhile did not reach us.
        if let Some(p) = &mut self.panel { let _ = p.fit(); }
        self.show_panel();
    }
    fn show_panel(&mut self) {
        let Some(p) = &mut self.panel else { return };
        let window = p.window;
        if p.minimised() { unsafe { let _ = KillTimer(Some(window), PANEL_TICK); } return; } // coming back draws it again
        match p.show(&self.settings, settings::starts_with_windows(), self.trouble, self.smooth) {
            Ok(true) => unsafe { SetTimer(Some(window), PANEL_TICK, if p.calm() { FRAME * 3 } else { FRAME }, None); },
            Ok(false) => unsafe { let _ = KillTimer(Some(window), PANEL_TICK); },
            Err(_) => self.panel = None,
        }
    }
    fn choosing(&self) -> bool { self.panel.as_ref().is_some_and(|p| p.choosing.is_some()) }
    fn choose_key(&mut self) {
        if self.choosing() { return self.keep_key(); }
        self.idle();
        self.unbind(); // so the present keys can be pressed too
        self.trouble = None;
        if let Some(p) = &mut self.panel { p.choosing = Some(0); }
        self.show_panel();
    }
    /// Ends the choice without a new key.
    fn keep_key(&mut self) {
        if !self.choosing() { return; }
        if let Some(p) = &mut self.panel { p.choosing = None; }
        if !self.bind() { self.trouble = Some("shortcut_taken"); }
        self.show_panel();
    }
    /// A refused choice is forgotten; a shortcut that does not work is not.
    fn close_panel(&mut self) {
        self.keep_key();
        self.panel = None;
        self.unbind();
        self.trouble = (!self.bind()).then(|| "shortcut_taken");
    }
    fn new_key(&mut self, mods: u32, key: u32) {
        if let Some(why) = settings::refused(mods, key) { self.keep_key(); self.trouble.get_or_insert(why); return self.show_panel(); }
        let old = (self.settings.mods, self.settings.key);
        (self.settings.mods, self.settings.key) = (mods, key);
        if self.bind() {
            if let Some(p) = &mut self.panel { p.choosing = None; }
            tip(self.window, &self.settings);
            return self.save();
        }
        (self.settings.mods, self.settings.key) = old;
        self.keep_key();
        self.trouble.get_or_insert("shortcut_taken");
        self.show_panel();
    }
    fn save(&mut self) {
        if !self.settings.save() { say(self.window, t("not_saved")); }
        self.show_panel();
    }

    fn close_list(&mut self) { if let Some(l) = self.panel.as_mut().and_then(|p| p.list.as_mut()) { l.closing = true; } self.show_panel(); }
    /// Something is done with the open list, which then shows it. None when there is no list.
    fn list<R>(&mut self, f: impl FnOnce(&mut List, &Settings) -> R) -> Option<R> {
        let p = self.panel.as_mut()?;
        let s = p.seen(&self.settings);
        let r = f(p.list.as_mut().filter(|l| !l.closing)?, &s);
        self.show_panel();
        Some(r)
    }
    /// An item of the list was chosen.
    fn pick(&mut self, i: usize) {
        let Some((row, item)) = self.list(|l, _| l.items.get(i).map(|x| (l.row, x.clone()))).flatten() else { return };
        match (row, item.kind) {
            (_, Kind::Head) => return,
            (_, Kind::More) => { self.list(|l, s| l.enter(s, langs::find(&item.key).map(|x| x.language()))); return; }
            _ if let Some(f) = self.panel.as_mut().and_then(|p| p.first.as_mut()) => { (f.code, f.trouble) = (item.key, None); return self.close_list(); }
            (Row::Theme, _) => self.settings.theme = item.key,
            (Row::Display, _) => { self.settings.display = item.key; words::choose(&self.settings.display); tip(self.window, &self.settings); }
            (Row::Mic, _) => (self.settings.mic, self.settings.mic_name) = (item.key, item.name),
            _ => {
                if !fetch::missing(&item.key).is_empty() { self.fetch(&item.key); return self.show_panel(); }
                self.settings.choose_language(&item.key);
                self.wish = None;
            }
        }
        self.save();
        self.close_list();
    }
    /// Downloads a language. With `AUTO` on it then belongs to those it knows; else it is used as soon as it is there.
    fn fetch(&mut self, code: &str) {
        self.wish = Some(code.into());
        let (to, of) = (self.window.0 as isize, code.to_string());
        fetch::begin(code, self.settings.lang == AUTO, move |r| { FETCHED.lock().unwrap().push((of, r)); post(to, GOT, 0); });
    }
    fn fetched(&mut self, code: String, r: Result<(), String>) {
        let wish = self.wish.as_deref() == Some(&code);
        if wish { self.wish = None; }
        let away = self.panel.as_ref().is_none_or(Panel::minimised);
        let first = self.panel.as_mut().and_then(|p| p.first.as_mut()).filter(|f| f.code == code);
        let shown = first.is_some() && !away;
        if let Some(f) = first { match &r { Ok(()) => f.done = Some(Instant::now()), Err(why) => f.trouble = Some(why.clone()) } }
        match &r {
            Err(why) => if !shown { say(self.window, why) },
            Ok(()) => if away && let Some(l) = langs::find(&code) { say(self.window, &format!("{}\n{}", fill("language_ready", &[("language", words::language_of(l))]), self.settings.hint())) },
        }
        match r {
            Err(_) => {}
            Ok(()) if self.settings.lang == AUTO => { if code != AUTO { self.settings.heard.clone_from(&code); } self.settings.keep_kind(&code); self.settings.save(); }
            Ok(()) => if wish { self.settings.choose_language(&code); self.settings.save(); },
        }
        self.list(|l, s| l.fill(s));
        self.show_panel();
    }
}

fn post(window: isize, message: u32, id: u32) {
    // SAFETY: posting to a window that is gone only fails.
    unsafe { let _ = PostMessageW(Some(HWND(window as _)), message, WPARAM(id as usize), LPARAM(0)); }
}

/// False when the user told Windows to show no animations.
fn animations() -> bool {
    let mut on = windows::core::BOOL(1);
    // SAFETY: the call writes one BOOL into `on`.
    unsafe { let _ = SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, Some((&raw mut on).cast()), Default::default()); }
    on.as_bool()
}

fn text<const N: usize>(s: &str) -> [u16; N] { let mut b = [0; N]; for (d, c) in b[..N - 1].iter_mut().zip(s.encode_utf16()) { *d = c; } b }
fn tray(h: HWND) -> NOTIFYICONDATAW { NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: h, uID: 1, ..Default::default() } }
fn tip(h: HWND, s: &Settings) {
    let mut d = tray(h);
    d.uFlags = NIF_TIP;
    d.szTip = text(&format!("TinyDictation: {}", s.hint()));
    unsafe { let _ = Shell_NotifyIconW(NIM_MODIFY, &d); }
}
/// Our own icon, from the program file.
fn icon(size: SYSTEM_METRICS_INDEX) -> HICON {
    // SAFETY: icon 1 is put there by build.rs; Windows shares it, so nobody has to free it.
    unsafe { LoadImageW(GetModuleHandleW(None).ok().map(HINSTANCE::from), PCWSTR(1 as _), IMAGE_ICON, GetSystemMetrics(size), GetSystemMetrics(size), LR_SHARED).map_or(HICON::default(), |i| HICON(i.0)) }
}
fn add_tray(h: HWND) {
    let mut d = tray(h);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = TRAY;
    d.szTip = text("TinyDictation");
    d.hIcon = icon(SM_CXSMICON);
    // SAFETY: `d` lives during the calls.
    unsafe {
        let _ = Shell_NotifyIconW(NIM_DELETE, &d);
        if Shell_NotifyIconW(NIM_ADD, &d).as_bool() { let _ = KillTimer(Some(h), TRAY_AGAIN); } else { SetTimer(Some(h), TRAY_AGAIN, 2000, None); } // the taskbar can be late when Windows starts
    }
    with(|a| tip(h, &a.settings));
}
fn say(h: HWND, s: &str) { balloon(h, s); }
/// False when Windows has no icon of ours yet to show it at.
fn balloon(h: HWND, s: &str) -> bool {
    let mut d = tray(h);
    d.uFlags = NIF_INFO;
    d.szInfoTitle = text("TinyDictation");
    d.szInfo = text(s);
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() }
}
fn menu(h: HWND) {
    let Some((has_last, hint, speech)) = with(|a| (!a.last.is_empty(), a.settings.hint(), a.settings.on_this_pc())) else { return };
    // SAFETY: plain calls with our own window and menu. No borrow of the app is held while the menu is open.
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let words = |key| HSTRING::from(t(key));
        if let Some(v) = update::found() { let _ = AppendMenuW(m, MF_STRING, UPDATE, &HSTRING::from(fill("update", &[("number", &v)]))); let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null()); }
        let _ = AppendMenuW(m, MF_STRING | MF_GRAYED, 0, &HSTRING::from(hint));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(m, if has_last { MF_STRING } else { MF_STRING | MF_GRAYED }, COPY_LAST, &words("menu_copy"));
        if !speech.is_empty() && let Ok(sub) = CreatePopupMenu() {
            for (i, name, on) in speech { let _ = AppendMenuW(sub, if on { MF_STRING | MF_CHECKED } else { MF_STRING }, SPEECH + i, &HSTRING::from(name)); }
            let _ = AppendMenuW(m, MF_POPUP, sub.0 as usize, &words("speech"));
        }
        let _ = AppendMenuW(m, MF_STRING, WORDS, &words("menu_words"));
        let _ = AppendMenuW(m, MF_STRING, OPEN, &words("menu_settings"));
        let _ = AppendMenuW(m, MF_STRING, QUIT, &words("menu_quit"));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(h); // or the menu would not close on a click elsewhere
        let _ = TrackPopupMenu(m, if words::rtl() { TPM_RIGHTBUTTON | TPM_LAYOUTRTL } else { TPM_RIGHTBUTTON }, p.x, p.y, None, h, None);
        let _ = DestroyMenu(m);
    }
}

/// None while the app is already busy further up the call stack, which only a message sent by another program can cause.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let id = wp.0 as u32;
    match msg {
        TRAY if matches!(lp.0 as u32, WM_LBUTTONUP | NIN_BALLOONUSERCLICK) => { with(App::open_panel); }
        TRAY => if lp.0 as u32 == WM_RBUTTONUP { menu(h); },
        DECK => return LRESULT(with(|a| a.deck(wp.0)).unwrap_or(0) as isize),
        OPEN_NOW => { with(App::open_panel); }
        WM_COMMAND if wp.0 & 0xffff == OPEN => { with(App::open_panel); }
        WM_COMMAND if wp.0 & 0xffff == WORDS => if let Err(why) = own::edit() { say(h, &why); },
        WM_COMMAND if wp.0 & 0xffff == UPDATE => { with(App::open_panel); act(Row::Update); }
        WM_COMMAND if wp.0 & 0xffff == COPY_LAST => { with(|a| if matches!(a.phase, Phase::Idle | Phase::Stuck { .. } | Phase::Notice { .. }) { a.copy_last() }); }
        WM_COMMAND if (SPEECH..=SPEECH + LANGS.len()).contains(&(wp.0 & 0xffff)) => { with(|a| { a.settings.choose_language(LANGS.get((wp.0 & 0xffff) - SPEECH).map_or(AUTO, |l| l.code)); a.wish = None; a.save(); a.step_back(); }); }
        WM_COMMAND if wp.0 & 0xffff == QUIT => unsafe { PostQuitMessage(0) },
        WM_HOTKEY if wp.0 as i32 == KEY => { with(App::key); }
        WM_HOTKEY if matches!(wp.0 as i32, CANCEL_KEY | CANCEL_HELD) => { with(App::idle); }
        WM_HOTKEY => {} // see EAT
        WM_WTSSESSION_CHANGE if matches!(id, WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT) => { with(App::listening_ends); }
        WM_TIMER if wp.0 == TICK => { with(App::tick); }
        WM_TIMER => add_tray(h),
        ENGINE => { let mail = std::mem::take(&mut *MAIL.lock().unwrap()); with(|a| for (id, u) in mail { a.engine_said(id, u); }); }
        NO_MIC => { with(|a| if a.id == id { a.failed(id, t("no_sound")) }); }
        MIC_GONE => { with(|a| if a.id == id { a.listening_ends() }); }
        CLEAR => { with(|a| if a.id == id && let Phase::Typing { clear, .. } = &mut a.phase { *clear = true; }); }
        WM_RENDERFORMAT => clipboard::hand_over(), // without the app, which may be busy further up the call stack
        // The answer may come late: whatever was made of these words meanwhile goes too.
        PASSWORD => { with(|a| {
            if a.whose.contains(&id) { a.last.clear(); a.owed.1.clear(); }
            if a.dropped.as_ref().is_some_and(|d| d.0.contains(&id)) { a.dropped = None; }
            if a.id != 0 && (a.first..=a.id).contains(&id) && !matches!(a.phase, Phase::Idle) { a.doc = Doc::default(); a.idle(); a.notice(t("password")); }
        }); }
        PLACE => if let Some((id, at)) = WRITES.lock().unwrap().take() { with(|a| if a.id != 0 && (a.first..=a.id).contains(&id) && !a.editing && let Some(o) = &mut a.overlay { o.avoid(at); }); }
        KEEP_IT => { with(|a| if a.dropped.as_ref().is_some_and(|d| *d.0.end() == id) && let Some(d) = a.dropped.take() { a.keep(d.0, d.1); }); }
        FREE => return LRESULT(with(|a| a.free()).unwrap_or(false) as isize),
        LEAVE => if with(|a| a.free()) == Some(true) { unsafe { PostQuitMessage(0) } },
        GOT => { let all = std::mem::take(&mut *FETCHED.lock().unwrap()); with(|a| for (code, r) in all { a.fetched(code, r); }); }
        NEWER => { let why = REFUSED.lock().unwrap().take(); with(|a| {
            if let Some(why) = why { say(a.window, &why); }
            // Each version is spoken of once, for those who never open the settings.
            else if let Some(v) = update::found().filter(|v| *v != a.settings.told) && a.free() && balloon(a.window, &fill("update", &[("number", &v)])) { a.settings.told = v; a.settings.save(); }
            a.show_panel();
        }); }
        m if (INPUT..INPUT + 0x400).contains(&m) => { with(|a| a.input(m - INPUT, wp.0 as u32, lp)); }
        m if m != 0 && m == TASKBAR.load(Relaxed) => add_tray(h), // Explorer started, or restarted
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}

/// Which of our four modifiers are down.
fn held() -> u32 { [(ALT, 0x12), (CTRL, 0x11), (SHIFT, 0x10), (WIN, 0x5b), (WIN, 0x5c)].into_iter().filter(|k| target::down(VIRTUAL_KEY(k.1))).fold(0, |m, k| m | k.0) }

/// What a click or the Enter key does in a row.
fn act(row: Row) {
    match row {
        Row::Key => { with(App::choose_key); }
        Row::Live => { with(|a| { a.settings.live = !a.settings.live; a.sync(); a.save(); }); }
        Row::Copy => { with(|a| { a.settings.copy = !a.settings.copy; a.save(); }); }
        Row::Startup => { with(|a| { if !settings::start_with_windows(!settings::starts_with_windows()) { say(a.window, t("startup_refused")); } a.show_panel(); }); }
        Row::Close => { with(App::close_panel); }
        Row::Minimise => if let Some(Some(w)) = with(|a| a.panel.as_ref().map(|p| p.window)) { unsafe { let _ = ShowWindow(w, SW_MINIMIZE); } },
        Row::Get => { with(|a| if let Some(f) = a.panel.as_mut().and_then(|p| p.first.as_mut()) { f.trouble = None; let code = f.code.clone(); a.fetch(&code); a.show_panel(); }); }
        Row::Update => { with(|a| { let to = a.window.0 as isize; update::install(move || unsafe { SendMessageW(HWND(to as _), FREE, None, None) }.0 == 1, move |why| { *REFUSED.lock().unwrap() = Some(why); post(to, NEWER, 0); }); a.show_panel(); }); }
        Row::Language | Row::Theme | Row::Display | Row::Mic => {
            let mut mics = vec![(String::new(), t("mic_default").to_string())];
            if row == Row::Mic { mics.extend(mic::list()); }
            with(|a| { if let Some(p) = &mut a.panel { p.list = Some(List::new(row, &p.seen(&a.settings), mics)); } a.show_panel(); });
        }
    }
}

/// The settings window. Messages that come while the app is busy with it (made, moved, closed) fall through to Windows.
unsafe extern "system" fn panel_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y, key) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32, wp.0 as u32);
    let listed = || with(|a| a.panel.as_ref().and_then(|p| p.list.as_ref().filter(|l| !l.closing && !matches!(p.at(x, y), Some(Row::Close | Row::Minimise))).map(|_| p.in_list(x, y)))).flatten();
    let row = || with(|a| a.panel.as_ref().and_then(|p| p.at(x, y))).flatten();
    match msg {
        WM_CLOSE => { with(App::close_panel); }
        WM_ERASEBKGND => return LRESULT(1),
        WM_NCCALCSIZE => {} // all of the window is ours, without a title bar
        WM_NCHITTEST => {
            let mut p = POINT { x, y };
            unsafe { let _ = ScreenToClient(h, &mut p); }
            return LRESULT(if with(|a| a.panel.as_ref().is_some_and(|q| q.grip(p.x, p.y))) == Some(true) { HTCAPTION } else { HTCLIENT } as isize);
        }
        WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE if let Some(at) = listed() => { with(|a| match (msg, at) {
            (WM_MOUSEMOVE, _) => if a.panel.as_mut().is_some_and(|p| p.hover(None) | p.list.as_mut().is_some_and(|l| l.hover(at.flatten()))) { a.show_panel() },
            (WM_LBUTTONDOWN, None) => { if let Some(p) = &mut a.panel { p.pressed = None; } a.close_list(); }
            (WM_LBUTTONDOWN, Some(i)) => { a.list(|l, s| if i.is_none() && l.of.is_some() { l.enter(s, None) } else { l.pressed = i }); }
            (_, Some(Some(i))) => if a.list(|l, _| l.pressed.take()) == Some(Some(i)) { a.pick(i) },
            _ => {}
        }); }
        WM_MOUSEWHEEL => { with(|a| a.list(|l, _| l.wheel((wp.0 >> 16) as i16 as f32 / 120.0))); }
        WM_CHAR => { with(|a| a.list(|l, s| if let Some(c) = char::from_u32(key).filter(|c| !c.is_control() && !(*c == ' ' && l.find.is_empty())) { let find = format!("{}{c}", l.find); l.search(s, find) })); }
        WM_KEYDOWN if with(|a| a.panel.as_ref().is_some_and(|p| p.list.as_ref().is_some_and(|l| !l.closing))) == Some(true) => { with(|a| match key {
            0x26 | 0x28 => { a.list(|l, _| l.step(if key == 0x26 { -1 } else { 1 })); }
            0x0d => if let Some(Some(i)) = a.list(|l, _| l.lit()) { a.pick(i) },
            0x20 if a.list(|l, _| !l.searches()) == Some(true) => if let Some(Some(i)) = a.list(|l, _| l.lit()) { a.pick(i) },
            0x08 => { a.list(|l, s| if l.of.is_some() { l.enter(s, None) } else { let mut find = l.find.clone(); find.pop(); l.search(s, find) }); }
            0x1b => if a.list(|l, s| { let inside = l.of.is_some(); if inside { l.enter(s, None) } inside }) != Some(true) { a.close_list() },
            _ => {}
        }); }
        WM_MOUSEMOVE => {
            let on = row();
            with(|a| if a.panel.as_mut().is_some_and(|p| p.hover(on)) { a.show_panel() });
            // SAFETY: a struct of the size it says.
            unsafe { let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }); }
        }
        0x02a3 => { with(|a| if a.panel.as_mut().is_some_and(|p| p.hover(None)) { a.show_panel() }); } // WM_MOUSELEAVE
        WM_LBUTTONDOWN => { let on = row(); with(|a| if let Some(p) = &mut a.panel { p.pressed = on }); }
        WM_LBUTTONUP => if let Some(r) = row() && with(|a| a.panel.as_mut().is_some_and(|p| { let same = p.pressed.take() == Some(r); if same { p.ring = false; if p.rows().contains(&r) { p.focus = r; } } same })) == Some(true) { act(r); },
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP if with(|a| a.choosing()) == Some(true) => {
            let modifier = matches!(key, 0x10..=0x12 | 0x5b | 0x5c);
            with(|a| if modifier { if let Some(p) = &mut a.panel { p.choosing = Some(held()); } a.show_panel(); } else if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && lp.0 >> 30 & 1 == 0 { if key == 0x1b { a.keep_key() } else { a.new_key(held(), key) } });
        }
        WM_SYSCHAR if key != 0x20 => {} // or Windows would beep at an Alt shortcut; Alt+Space is the menu of the window
        WM_KEYDOWN => {
            let step = match key { 0x09 => if target::down(VIRTUAL_KEY(0x10)) { -1 } else { 1 }, 0x26 => -1, 0x28 => 1, _ => 0 };
            if step != 0 { with(|a| { if let Some(p) = &mut a.panel { p.step(step) } a.show_panel(); }); }
            else if matches!(key, 0x0d | 0x20) && lp.0 >> 30 & 1 == 0 && let Some(Some(r)) = with(|a| a.panel.as_ref().map(|p| p.focus).filter(|r| a.panel.as_ref().is_some_and(|p| p.rows().contains(r)))) { act(r); }
            else if key == 0x1b { with(App::close_panel); }
        }
        WM_KILLFOCUS => { with(|a| { a.keep_key(); a.close_list(); }); }
        WM_SIZE => { with(|a| { if let Some(p) = &mut a.panel { let _ = p.fit(); } a.show_panel(); }); }
        WM_DPICHANGED => unsafe {
            // SAFETY: Windows gives a rectangle here.
            let r = *(lp.0 as *const RECT);
            let _ = SetWindowPos(h, None, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
        },
        WM_SETTINGCHANGE => { with(|a| a.show_panel()); }
        WM_TIMER | WM_SHOWWINDOW => { with(App::show_panel); }
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}

/// For the installer: closes the copy that runs, if any. False when it is still there after a while.
fn quit_the_other() -> bool {
    // SAFETY: plain calls with a window that may go at any time; the handle is closed at the end of this process.
    unsafe {
        let Ok(first) = FindWindowW(w!("TinyDictation"), None) else { return true };
        let mut id = 0;
        GetWindowThreadProcessId(first, Some(&mut id));
        let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, id) else { return !IsWindow(Some(first)).as_bool() };
        // Asked again and again, because it does not go while a text is on its way.
        (0..80).any(|_| { post(first.0 as isize, LEAVE, 0); WaitForSingleObject(process, 250) == WAIT_OBJECT_0 })
    }
}

fn main() -> windows::core::Result<()> {
    let mut args = std::env::args().skip(1);
    let hidden = std::env::args().any(|a| a == "--hidden" || a == "--wav");
    let wav = args.find(|a| a == "--wav").and_then(|_| args.next()).map(PathBuf::from);
    if std::env::args().any(|a| a == "--quit") { std::process::exit(!quit_the_other() as i32); }
    if std::env::args().any(|a| a == update::LOOK) { std::process::exit(update::look().is_err() as i32); }
    // SAFETY: static strings and our own windows; the mutex is kept open on purpose until the program ends.
    unsafe {
        if CreateMutexW(None, false, w!("Local\\TinyDictation")).is_ok() && GetLastError() == ERROR_ALREADY_EXISTS {
            // Opened a second time: the first one shows its settings, and may come to the front for that.
            if !hidden && let Ok(first) = FindWindowW(w!("TinyDictation"), None) { let _ = AllowSetForegroundWindow(ASFW_ANY); let _ = PostMessageW(Some(first), OPEN_NOW, WPARAM(0), LPARAM(0)); }
            return Ok(());
        }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        TASKBAR.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
        let me = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me.into(), lpszClassName: w!("TinyDictation"), ..Default::default() });
        RegisterClassExW(&WNDCLASSEXW { cbSize: size_of::<WNDCLASSEXW>() as u32, lpfnWndProc: Some(panel_proc), hInstance: me.into(), lpszClassName: PANEL_CLASS, hCursor: LoadCursorW(None, IDC_ARROW)?, hIcon: icon(SM_CXICON), hIconSm: icon(SM_CXSMICON), ..Default::default() });
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("TinyDictation"), w!("TinyDictation"), WS_POPUP, 0, 0, 0, 0, None, None, Some(me.into()), None)?;
        let to = window.0 as isize;
        let engine = Engine::new(move |id, u| { MAIL.lock().unwrap().push((id, u)); post(to, ENGINE, id); });
        if wav.is_none() { update::watch(move || post(to, NEWER, 0)); }
        let settings = Settings::load();
        words::choose(&settings.display);
        APP.set(Some(App { window, engine, wav, overlay: None, phase: Phase::Idle, id: 0, doc: Doc::default(), editing: false, forgotten: false, loud: None, touched: Instant::now(), pressed: None, half: None, ear: Ear::default(), tock: Instant::now(), eating: false, target: HWND::default(), scene: Scene::default(), last: String::new(), whose: 0..=0, dropped: None, first: 0, owed: Default::default(), again: None, held: None, own: Default::default(), used: Instant::now(), smooth: true, settings, wish: None, panel: None, trouble: None, beat: 0, deck: None }));
        add_tray(window);
        let _ = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
        with(|a| if !a.bind() {
            let why = fill("keys_taken", &[("keys", &a.settings.keys().join("+"))]);
            a.trouble = Some("shortcut_taken");
            say(window, &why);
        });
        if !hidden { with(App::open_panel); }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
        with(App::give_back);
        APP.with(|a| a.take());
        update::stop();
        let _ = Shell_NotifyIconW(NIM_DELETE, &tray(window));
    }
    Ok(())
}
