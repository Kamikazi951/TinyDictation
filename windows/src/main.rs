#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Hold the key, speak, let go: the text is typed where the cursor is.
mod gfx;
mod mic;
mod overlay;
mod panel;
mod settings;
mod target;
use dictation_core::{Engine, Files, Update};
use mic::Mic;
use overlay::{CLICKED, Mode, Overlay, Part, Scene};
use panel::{Panel, Row};
use settings::{ALT, CTRL, LANGUAGES, SHIFT, Settings, THEMES, WIN};
use std::{cell::RefCell, path::PathBuf, sync::{Mutex, atomic::{AtomicU32, Ordering::Relaxed}}, time::{Duration, Instant}};
use windows::{Win32::{Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HINSTANCE, HWND, LPARAM, LRESULT, POINT, RECT, WPARAM}, System::{LibraryLoader::GetModuleHandleW, RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification}, Threading::CreateMutexW}, UI::{HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext}, Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_NOREPEAT, RegisterHotKey, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, UnregisterHotKey, VIRTUAL_KEY, VK_BACK, VK_ESCAPE}, Shell::{NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW}, WindowsAndMessaging::*}}, core::{PCWSTR, w}};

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
/// A press shorter than this is a tap: listen until the next press.
const TAP: Duration = Duration::from_millis(300);
/// A dictation begun with a tap ends by itself after this long without new words.
const FORGOTTEN: Duration = Duration::from_secs(60);
/// How long the other program may take to say whether the cursor is in a password field.
const ANSWER: Duration = Duration::from_millis(1500);
/// The drawing objects stay this long after the last use.
const KEEP: Duration = Duration::from_secs(60);
const FRAME: u32 = 15;
const TAKEN: &str = "Another program uses these keys. Choose others.";
const PANEL_CLASS: PCWSTR = w!("TinyDictationSettings");

static MAIL: Mutex<Vec<(u32, Update)>> = Mutex::new(Vec::new());
static TASKBAR: AtomicU32 = AtomicU32::new(0);
thread_local! { static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

enum Phase {
    Idle,
    Listening { mic: Mic, since: Instant, held: bool, news: Instant },
    /// The key is up; the last words are on their way.
    Finishing,
    /// The text is ready, and waits until the user has let go of Ctrl and Shift and the field is known to be no password.
    Typing { text: String, since: Instant, clear: bool },
    /// The text could not be typed: a click copies it.
    Stuck { since: Instant },
    Notice { since: Instant },
}

/// `first` to `id` are the dictations that count: the user can speak on while the last words of the one before still come.
/// `before` is the text of those that are done, and is typed together with the last one.
struct App { window: HWND, engine: Engine, wav: Option<PathBuf>, overlay: Option<Overlay>, phase: Phase, id: u32, first: u32, before: String, eating: bool, target: HWND, scene: Scene, last: String, used: Instant, smooth: bool, settings: Settings, panel: Option<Panel>, /// Why the shortcut does not work, if so.
    trouble: Option<String>, beat: u32, /// The button of a deck is down; when we last heard so.
    deck: Option<Instant> }

impl App {
    fn key(&mut self) {
        if self.settings.mods & ALT != 0 { target::not_alt_alone(); }
        match &mut self.phase {
            Phase::Listening { .. } => { self.listening_ends(); self.hold_keys(); }
            // shortcut: a press in another window waits for nothing and is lost while the last text is on its way, keep a target per dictation if that bites.
            Phase::Finishing | Phase::Typing { .. } if unsafe { GetForegroundWindow() } != self.target => {}
            Phase::Finishing => self.start(true),
            Phase::Typing { text, .. } => { self.before = format!("{text} "); self.start(true); }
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
            Phase::Listening { .. } => 1 | ((overlay::loud(self.scene.level) * 255.0) as usize) << 8,
            Phase::Finishing | Phase::Typing { .. } => 2,
            Phase::Stuck { .. } => 3,
            Phase::Notice { .. } if self.scene.warning => 3,
            Phase::Notice { .. } | Phase::Idle => 0,
        }
    }
    /// `on` when the text before belongs to it.
    fn start(&mut self, on: bool) {
        if !on {
            self.target = unsafe { GetForegroundWindow() };
            self.scene = Scene::default();
            self.capsule(self.target);
            // There we could neither type nor see that the key is up, and the microphone would stay open.
            if target::out_of_reach(self.target) { return self.notice("This program runs as administrator, I cannot type here"); }
            self.before.clear();
        }
        self.scene.mode = Mode::Opening;
        self.hold_keys();
        self.beat(FRAME);
        let voice = self.engine.start(&self.settings.lang, on);
        self.id = voice.id;
        if !on { self.first = self.id; }
        let (none, gone) = (self.poster(NO_MIC), self.poster(MIC_GONE));
        let mic = Mic::start(voice, self.settings.mic.clone(), self.wav.clone(), move |heard| if heard { gone() } else { none() });
        let password = self.poster(PASSWORD);
        std::thread::spawn(move || if target::in_password_field() { password() });
        self.phase = Phase::Listening { mic, since: Instant::now(), held: true, news: Instant::now() };
        self.draw();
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
            Some(Err(_)) => { self.overlay = None; false } // the graphics driver restarted, say
            None => false,
        }
    }
    fn engine_said(&mut self, id: u32, u: Update) {
        if id < self.first || id > self.id || !matches!(self.phase, Phase::Listening { .. } | Phase::Finishing) { return; }
        match u {
            Update::Live { sure, unsure } => {
                if self.settings.live { (self.scene.sure, self.scene.unsure) = (format!("{}{sure}", self.before), unsure); }
                if let Phase::Listening { news, .. } = &mut self.phase { *news = Instant::now(); }
            }
            Update::Done(text) if id < self.id => {
                if !text.trim().is_empty() { self.before += &text; self.before.push(' '); }
                if self.settings.live { (self.scene.sure, self.scene.unsure) = (self.before.clone(), String::new()); }
            }
            Update::Done(text) => {
                let text = format!("{}{text}", self.before).trim_end().to_string();
                if text.trim().is_empty() { return self.notice("I heard nothing"); }
                self.last.clone_from(&text);
                self.scene = Scene { mode: Mode::Working, sure: if self.settings.live { text.clone() } else { String::new() }, ..Default::default() };
                self.phase = Phase::Typing { text, since: Instant::now(), clear: false };
                let (password, clear) = (self.poster(PASSWORD), self.poster(CLEAR)); // the cursor may have moved since the start
                std::thread::spawn(move || if target::in_password_field() { password() } else { clear() });
            }
            Update::Failed(why) if id == self.id => self.failed(&why),
            Update::Failed(_) => {}
        }
    }
    /// What was said before it failed can still be copied.
    fn failed(&mut self, why: &str) {
        if self.before.is_empty() { return self.notice(why); }
        self.last = self.before.trim_end().into();
        self.stuck();
    }
    /// Says it in the capsule, for a moment. Whatever ran is over.
    fn notice(&mut self, text: &str) {
        self.no_escape();
        self.scene = Scene { mode: Mode::Label, label: text.into(), warning: true, ..Default::default() };
        self.phase = Phase::Notice { since: Instant::now() };
        self.beat(FRAME);
    }
    fn no_escape(&self) { for id in [CANCEL_KEY, CANCEL_HELD] { unsafe { let _ = UnregisterHotKey(Some(self.window), id); } } }
    fn idle(&mut self) {
        if let Phase::Listening { mic, .. } = &self.phase { mic.cancel(); }
        // Only the part spoken last is thrown away; the one before it can still be copied.
        if matches!(self.phase, Phase::Listening { .. } | Phase::Finishing) && !self.before.is_empty() { self.last = self.before.trim_end().into(); }
        self.id = 0; // nothing that still comes counts
        self.no_escape();
        self.phase = Phase::Idle;
        self.used = Instant::now();
        self.scene.mode = Mode::Closed; // `tick` goes on until it has faded away
        self.beat(FRAME);
    }
    fn tick(&mut self) {
        let key = VIRTUAL_KEY(self.settings.key as u16);
        let down = target::down(key) || self.deck.is_some_and(|d| d.elapsed() < Duration::from_secs(1));
        if self.eating && !target::down(key) {
            self.eating = false;
            for id in (EAT..EAT + 16).chain([CANCEL_HELD]) { unsafe { let _ = UnregisterHotKey(Some(self.window), id); } }
        }
        // With Ctrl and Shift held Windows opens Task Manager for it, but nobody wants the text any more.
        if matches!(self.phase, Phase::Listening { .. } | Phase::Finishing) && target::down(VK_ESCAPE) { return self.idle(); }
        match &mut self.phase {
            Phase::Idle => {
                if self.draw() || self.eating { return; }
                if self.used.elapsed() >= KEEP - Duration::from_secs(1) { self.overlay = None; self.beat(0); } else { self.beat(KEEP.as_millis() as u32); }
                return;
            }
            Phase::Listening { mic, since, held, news } => {
                self.scene.mode = if mic.level().is_some() { Mode::Listening } else { Mode::Opening };
                self.scene.level = mic.level().unwrap_or(0.0);
                self.scene.buttons = !*held;
                if !*held && news.elapsed() > FORGOTTEN { mic.finish(); self.phase = Phase::Finishing; return; }
                if *held && !down {
                    *held = false;
                    if since.elapsed() >= TAP { mic.finish(); self.phase = Phase::Finishing; }
                }
            }
            Phase::Finishing => self.scene.mode = Mode::Working,
            Phase::Typing { text, since, clear } => {
                let waited = since.elapsed();
                if !target::modifiers_down() && *clear {
                    let text = format!("{text} "); // so the next dictation does not stick to this one
                    let same = unsafe { GetForegroundWindow() } == self.target;
                    if same && !target::ours(self.target) && !target::out_of_reach(self.target) && target::type_text(&text) { return self.idle(); }
                    self.stuck();
                } else if waited > if *clear { Duration::from_secs(5) } else { ANSWER } { self.stuck(); }
            }
            Phase::Stuck { since } => {
                if since.elapsed() > Duration::from_secs(15) { return self.idle(); }
            }
            Phase::Notice { since } => if since.elapsed() > Duration::from_millis(2200) { return self.idle(); },
        }
        let clicks = matches!(self.phase, Phase::Listening { .. } | Phase::Stuck { .. });
        if let Some(o) = &mut self.overlay { o.follow_mouse(clicks); }
        self.draw();
    }
    fn stuck(&mut self) {
        self.no_escape();
        self.scene = Scene { mode: Mode::Label, sure: self.last.clone(), label: "Click to copy".into(), warning: true, ..Default::default() };
        self.phase = Phase::Stuck { since: Instant::now() };
    }
    fn copy_last(&mut self) {
        if self.overlay.is_none() || matches!(self.phase, Phase::Idle) {
            // Where the user just clicked, not where they dictated.
            let mut p = POINT::default();
            let near = unsafe { let _ = GetCursorPos(&mut p); WindowFromPoint(p) };
            self.capsule(near);
        }
        if target::copy(self.window, &self.last) { self.notice("Copied"); self.scene.warning = false; } else { self.notice("The clipboard is busy. Try again."); }
    }
    fn clicked(&mut self) {
        match (&self.phase, self.overlay.as_ref().and_then(Overlay::under)) {
            (Phase::Stuck { .. }, _) => self.copy_last(),
            (Phase::Listening { .. }, Some(Part::Cancel)) => self.idle(),
            (Phase::Listening { .. }, Some(Part::Done)) => self.listening_ends(),
            _ => {}
        }
    }
    fn listening_ends(&mut self) { if let Phase::Listening { mic, .. } = &self.phase { mic.finish(); self.phase = Phase::Finishing; } }

    fn open_panel(&mut self) {
        if self.panel.is_none() {
            self.smooth = animations();
            match Panel::new(PANEL_CLASS, &self.settings, settings::starts_with_windows()) { Ok(p) => self.panel = Some(p), Err(e) => { say(self.window, &format!("The settings did not open: {}", e.message())); return; } }
            self.show_panel();
        }
        if let Some(p) = &self.panel { unsafe { let _ = ShowWindow(p.window, if IsIconic(p.window).as_bool() { SW_RESTORE } else { SW_SHOW }); let _ = SetForegroundWindow(p.window); } }
    }
    fn show_panel(&mut self) {
        let Some(p) = &mut self.panel else { return };
        let window = p.window;
        match p.show(&self.settings, settings::starts_with_windows(), self.trouble.as_deref(), self.smooth) {
            Ok(true) => unsafe { SetTimer(Some(window), PANEL_TICK, FRAME, None); },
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
        if !self.bind() { self.trouble = Some(TAKEN.into()); }
        self.show_panel();
    }
    /// A refused choice is forgotten; a shortcut that does not work is not.
    fn close_panel(&mut self) {
        self.keep_key();
        self.panel = None;
        self.unbind();
        self.trouble = (!self.bind()).then(|| TAKEN.into());
    }
    fn new_key(&mut self, mods: u32, key: u32) {
        if let Some(why) = settings::refused(mods, key) { self.keep_key(); self.trouble.get_or_insert(why.into()); return self.show_panel(); }
        let old = (self.settings.mods, self.settings.key);
        (self.settings.mods, self.settings.key) = (mods, key);
        if self.bind() {
            if let Some(p) = &mut self.panel { p.choosing = None; }
            tip(self.window, &self.settings);
            return self.save();
        }
        (self.settings.mods, self.settings.key) = old;
        self.keep_key();
        self.trouble.get_or_insert("Another program uses those keys".into());
        self.show_panel();
    }
    fn save(&mut self) {
        if !self.settings.save() { say(self.window, "The settings could not be saved."); }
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
fn say(h: HWND, s: &str) {
    let mut d = tray(h);
    d.uFlags = NIF_INFO;
    d.szInfoTitle = text("TinyDictation");
    d.szInfo = text(s);
    unsafe { let _ = Shell_NotifyIconW(NIM_MODIFY, &d); }
}
fn menu(h: HWND) {
    let Some((has_last, hint)) = with(|a| (!a.last.is_empty(), a.settings.hint())) else { return };
    // SAFETY: plain calls with our own window and menu. No borrow of the app is held while the menu is open.
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(m, MF_STRING | MF_GRAYED, 0, &windows::core::HSTRING::from(hint));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(m, if has_last { MF_STRING } else { MF_STRING | MF_GRAYED }, COPY_LAST, w!("Copy last text"));
        let _ = AppendMenuW(m, MF_STRING, OPEN, w!("Settings"));
        let _ = AppendMenuW(m, MF_STRING, QUIT, w!("Quit"));
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let _ = SetForegroundWindow(h); // or the menu would not close on a click elsewhere
        let _ = TrackPopupMenu(m, TPM_RIGHTBUTTON, p.x, p.y, None, h, None);
        let _ = DestroyMenu(m);
    }
}

/// None while the app is already busy further up the call stack, which only a message sent by another program can cause.
fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> { APP.with(|a| a.try_borrow_mut().ok()?.as_mut().map(f)) }

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let id = wp.0 as u32;
    match msg {
        TRAY if lp.0 as u32 == WM_LBUTTONUP => { with(App::open_panel); }
        TRAY => if lp.0 as u32 == WM_RBUTTONUP { menu(h); },
        DECK => return LRESULT(with(|a| a.deck(wp.0)).unwrap_or(0) as isize),
        OPEN_NOW => { with(App::open_panel); }
        WM_COMMAND if wp.0 & 0xffff == OPEN => { with(App::open_panel); }
        WM_COMMAND if wp.0 & 0xffff == COPY_LAST => { with(|a| if matches!(a.phase, Phase::Idle | Phase::Stuck { .. } | Phase::Notice { .. }) { a.copy_last() }); }
        WM_COMMAND if wp.0 & 0xffff == QUIT => unsafe { PostQuitMessage(0) },
        WM_HOTKEY if wp.0 as i32 == KEY => { with(App::key); }
        WM_HOTKEY if matches!(wp.0 as i32, CANCEL_KEY | CANCEL_HELD) => { with(App::idle); }
        WM_HOTKEY => {} // see EAT
        WM_WTSSESSION_CHANGE if matches!(id, WTS_SESSION_LOCK | WTS_CONSOLE_DISCONNECT) => { with(App::listening_ends); }
        WM_TIMER if wp.0 == TICK => { with(App::tick); }
        WM_TIMER => add_tray(h),
        ENGINE => { let mail = std::mem::take(&mut *MAIL.lock().unwrap()); with(|a| for (id, u) in mail { a.engine_said(id, u); }); }
        NO_MIC => { with(|a| if a.id == id { a.failed("No sound from the microphone") }); }
        MIC_GONE => { with(|a| if a.id == id { a.listening_ends() }); }
        CLEAR => { with(|a| if a.id == id && let Phase::Typing { clear, .. } = &mut a.phase { *clear = true }); }
        PASSWORD => { with(|a| if a.id == id && !matches!(a.phase, Phase::Idle) { if matches!(a.phase, Phase::Typing { .. }) { a.last.clear(); } a.idle(); a.notice("Password field: I am not listening"); }); }
        CLICKED => { with(App::clicked); }
        m if m != 0 && m == TASKBAR.load(Relaxed) => add_tray(h), // Explorer started, or restarted
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    LRESULT(0)
}

/// Which of our four modifiers are down.
fn held() -> u32 { [(ALT, 0x12), (CTRL, 0x11), (SHIFT, 0x10), (WIN, 0x5b), (WIN, 0x5c)].into_iter().filter(|k| target::down(VIRTUAL_KEY(k.1))).fold(0, |m, k| m | k.0) }

/// What a click or the Enter key does in a row. Menus wait, so the app is not borrowed meanwhile.
fn act(row: Row) {
    let Some((window, place, s)) = with(|a| a.panel.as_ref().map(|p| (p.window, p.menu_place(row), a.settings.clone()))).flatten() else { return };
    match row {
        Row::Key => { with(App::choose_key); }
        Row::Live => { with(|a| {
            a.settings.live = !a.settings.live;
            if !a.settings.live && matches!(a.phase, Phase::Listening { .. } | Phase::Finishing) { a.scene.sure.clear(); a.scene.unsure.clear(); }
            a.save();
        }); }
        Row::Startup => { with(|a| { if !settings::start_with_windows(!settings::starts_with_windows()) { say(a.window, "Windows did not accept the change."); } a.show_panel(); }); }
        Row::Language => {
            let names: Vec<String> = LANGUAGES.iter().map(|l| l.1.into()).collect();
            if let Some(i) = panel::choose(window, place, &names, LANGUAGES.iter().position(|l| l.0 == s.lang).unwrap_or(0)) { with(|a| { a.settings.lang = LANGUAGES[i].0.into(); a.save(); }); }
        }
        Row::Theme => {
            let names: Vec<String> = THEMES.iter().map(|t| t.1.into()).collect();
            if let Some(i) = panel::choose(window, place, &names, THEMES.iter().position(|t| t.0 == s.theme).unwrap_or(0)) { with(|a| { a.settings.theme = THEMES[i].0.into(); a.save(); }); }
        }
        Row::Mic => {
            let mut all = vec![(String::new(), "Windows default".to_string())];
            all.extend(mic::list());
            let names: Vec<String> = all.iter().map(|m| m.1.clone()).collect();
            if let Some(i) = panel::choose(window, place, &names, all.iter().position(|m| m.0 == s.mic).unwrap_or(usize::MAX)) { with(|a| { (a.settings.mic, a.settings.mic_name) = all.swap_remove(i); a.save(); }); }
        }
    }
}

/// The settings window. Messages that come while the app is busy with it (made, moved, closed) fall through to Windows.
unsafe extern "system" fn panel_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y, key) = (lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32, wp.0 as u32);
    let row = || with(|a| a.panel.as_ref().and_then(|p| p.at(x, y))).flatten();
    match msg {
        WM_CLOSE => { with(App::close_panel); }
        WM_ERASEBKGND => return LRESULT(1),
        WM_MOUSEMOVE => {
            let on = row();
            with(|a| if a.panel.as_mut().is_some_and(|p| p.hover(on)) { a.show_panel() });
            // SAFETY: a struct of the size it says.
            unsafe { let _ = TrackMouseEvent(&mut TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 }); }
        }
        0x02a3 => { with(|a| if a.panel.as_mut().is_some_and(|p| p.hover(None)) { a.show_panel() }); } // WM_MOUSELEAVE
        WM_LBUTTONDOWN => { let on = row(); with(|a| if let Some(p) = &mut a.panel { p.pressed = on }); }
        WM_LBUTTONUP => if let Some(r) = row() && with(|a| a.panel.as_mut().is_some_and(|p| { let same = p.pressed.take() == Some(r); if same { (p.focus, p.ring) = (r, false); } same })) == Some(true) { act(r); },
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_KEYUP | WM_SYSKEYUP if with(|a| a.choosing()) == Some(true) => {
            let modifier = matches!(key, 0x10..=0x12 | 0x5b | 0x5c);
            with(|a| if modifier { if let Some(p) = &mut a.panel { p.choosing = Some(held()); } a.show_panel(); } else if matches!(msg, WM_KEYDOWN | WM_SYSKEYDOWN) && lp.0 >> 30 & 1 == 0 { if key == 0x1b { a.keep_key() } else { a.new_key(held(), key) } });
        }
        WM_SYSCHAR => {} // or Windows would beep at an Alt shortcut
        WM_KEYDOWN => {
            let step = match key { 0x09 => if target::down(VIRTUAL_KEY(0x10)) { -1 } else { 1 }, 0x26 => -1, 0x28 => 1, _ => 0 };
            if step != 0 { with(|a| { if let Some(p) = &mut a.panel { p.step(step) } a.show_panel(); }); }
            else if matches!(key, 0x0d | 0x20) && lp.0 >> 30 & 1 == 0 && let Some(Some(r)) = with(|a| a.panel.as_ref().map(|p| p.focus)) { act(r); }
            else if key == 0x1b { with(App::close_panel); }
        }
        WM_KILLFOCUS => { with(App::keep_key); }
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

/// `models` beside the program, or in a folder above it while we develop.
fn models() -> PathBuf {
    let exe = std::env::current_exe().unwrap_or_default();
    exe.ancestors().skip(1).map(|p| p.join("models")).find(|p| p.is_dir()).unwrap_or_else(|| "models".into())
}

fn main() -> windows::core::Result<()> {
    let mut args = std::env::args().skip(1);
    let hidden = std::env::args().any(|a| a == "--hidden" || a == "--wav");
    let wav = args.find(|a| a == "--wav").and_then(|_| args.next()).map(PathBuf::from);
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
        let (dir, to) = (models(), window.0 as isize);
        let engine = Engine::new(Files { asr: dir.join("ar.tzf"), vad: dir.join("silero_vad.onnx") }, move |id, u| { MAIL.lock().unwrap().push((id, u)); post(to, ENGINE, id); });
        APP.set(Some(App { window, engine, wav, overlay: None, phase: Phase::Idle, id: 0, first: 1, before: String::new(), eating: false, target: HWND::default(), scene: Scene::default(), last: String::new(), used: Instant::now(), smooth: true, settings: Settings::load(), panel: None, trouble: None, beat: 0, deck: None }));
        add_tray(window);
        let _ = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
        with(|a| if !a.bind() {
            let why = format!("Another program uses {}. Choose other keys in the settings.", a.settings.keys().join("+"));
            a.trouble = Some(TAKEN.into());
            say(window, &why);
        });
        if !hidden { with(App::open_panel); }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
        APP.with(|a| a.take());
        let _ = Shell_NotifyIconW(NIM_DELETE, &tray(window));
    }
    Ok(())
}
