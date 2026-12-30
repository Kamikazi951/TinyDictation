#![cfg_attr(not(test), windows_subsystem = "windows")]
//! Hold the key, speak, let go: the text is typed where the cursor is.
mod mic;
mod overlay;
mod target;
use dictation_core::{Engine, Files, Update};
use mic::Mic;
use overlay::{CLICKED, Overlay, Scene};
use std::{cell::RefCell, path::PathBuf, sync::{Mutex, atomic::{AtomicU32, Ordering::Relaxed}}, time::{Duration, Instant}};
use windows::{Win32::{Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, POINT, WPARAM}, System::{LibraryLoader::GetModuleHandleW, RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification}, Threading::CreateMutexW}, UI::{HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext}, Input::KeyboardAndMouse::{HOT_KEY_MODIFIERS, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, RegisterHotKey, UnregisterHotKey, VK_BACK, VK_ESCAPE, VK_SPACE}, Shell::{NIF_ICON, NIF_INFO, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NIM_MODIFY, NOTIFYICONDATAW, Shell_NotifyIconW}, WindowsAndMessaging::*}}, core::{PCWSTR, w}};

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
const KEY: i32 = 1;
const CANCEL_KEY: i32 = 2;
/// Esc with Ctrl and Shift held belongs to Windows (Task Manager), so while the keys are down Backspace cancels.
const CANCEL_HELD: i32 = 3;
/// Space with Ctrl or Shift already up: it repeats while it is held, and must not reach the other program.
const EAT: [(i32, HOT_KEY_MODIFIERS); 3] = [(4, HOT_KEY_MODIFIERS(0)), (5, MOD_CONTROL), (6, MOD_SHIFT)];
const TICK: usize = 1;
const TRAY_AGAIN: usize = 2;
const COPY_LAST: usize = 1;
const QUIT: usize = 2;
/// A press shorter than this is a tap: listen until the next press.
const TAP: Duration = Duration::from_millis(300);
/// A dictation begun with a tap ends by itself after this long without new words.
const FORGOTTEN: Duration = Duration::from_secs(60);
/// How long the other program may take to say whether the cursor is in a password field.
const ANSWER: Duration = Duration::from_millis(1500);
/// The drawing objects stay this long after the last use.
const KEEP: Duration = Duration::from_secs(60);
const LANGUAGE: &str = "ar-MA";
const HINT: &str = "Hold Ctrl+Shift+Space and speak";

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
struct App { window: HWND, engine: Engine, wav: Option<PathBuf>, overlay: Option<Overlay>, phase: Phase, id: u32, first: u32, before: String, eating: bool, target: HWND, scene: Scene, last: String, used: Instant, smooth: bool }

impl App {
    fn key(&mut self) {
        match &mut self.phase {
            Phase::Listening { mic, .. } => { mic.finish(); self.phase = Phase::Finishing; }
            // shortcut: a press in another window waits for nothing and is lost while the last text is on its way, keep a target per dictation if that bites.
            Phase::Finishing | Phase::Typing { .. } if unsafe { GetForegroundWindow() } != self.target => {}
            Phase::Finishing => self.start(true),
            Phase::Typing { text, .. } => { self.before = format!("{text} "); self.start(true); }
            Phase::Idle | Phase::Stuck { .. } | Phase::Notice { .. } => self.start(false),
        }
    }
    /// `on` when the text before belongs to it.
    fn start(&mut self, on: bool) {
        if !on {
            self.target = unsafe { GetForegroundWindow() };
            self.scene = Scene::default();
            self.capsule();
            // There we could neither type nor see that the key is up, and the microphone would stay open.
            if target::out_of_reach(self.target) { return self.notice("I cannot type here: this program runs as administrator"); }
            self.before.clear();
        }
        // SAFETY: plain calls with our own window.
        unsafe {
            let _ = RegisterHotKey(Some(self.window), CANCEL_KEY, MOD_NOREPEAT, VK_ESCAPE.0 as u32);
            let _ = RegisterHotKey(Some(self.window), CANCEL_HELD, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, VK_BACK.0 as u32);
            for (id, with) in EAT { let _ = RegisterHotKey(Some(self.window), id, with, VK_SPACE.0 as u32); }
            SetTimer(Some(self.window), TICK, 15, None);
        }
        self.eating = true;
        let voice = self.engine.start(LANGUAGE, on);
        self.id = voice.id;
        if !on { self.first = self.id; }
        let (none, gone) = (self.poster(NO_MIC), self.poster(MIC_GONE));
        let mic = Mic::start(voice, self.wav.clone(), move |heard| if heard { gone() } else { none() });
        let password = self.poster(PASSWORD);
        std::thread::spawn(move || if target::in_password_field() { password() });
        self.phase = Phase::Listening { mic, since: Instant::now(), held: true, news: Instant::now() };
        self.draw();
    }
    /// Makes the capsule, or brings it to the screen in use. Without one the text is still typed, and the next time tries again.
    fn capsule(&mut self) {
        self.smooth = animations();
        let near = unsafe { GetForegroundWindow() };
        let ready = match &mut self.overlay {
            Some(o) => o.place(near),
            None => Overlay::new(self.window, near).map(|o| self.overlay = Some(o)),
        };
        if ready.is_err() { self.overlay = None; }
    }
    /// Something another thread calls to tell this one about the current dictation.
    fn poster(&self, message: u32) -> impl FnOnce() + Send + 'static {
        let (window, id) = (self.window.0 as isize, self.id);
        move || post(window, message, id)
    }
    fn draw(&mut self) {
        if let Some(o) = &mut self.overlay && o.show(&self.scene, self.smooth).is_err() { self.overlay = None; } // the graphics driver restarted, say
    }
    fn engine_said(&mut self, id: u32, u: Update) {
        if id < self.first || id > self.id || !matches!(self.phase, Phase::Listening { .. } | Phase::Finishing) { return; }
        match u {
            Update::Live { sure, unsure } => {
                (self.scene.sure, self.scene.unsure) = (format!("{}{sure}", self.before), unsure);
                if let Phase::Listening { news, .. } = &mut self.phase { *news = Instant::now(); }
            }
            Update::Done(text) if id < self.id => {
                if !text.trim().is_empty() { self.before += &text; self.before.push(' '); }
                (self.scene.sure, self.scene.unsure) = (self.before.clone(), String::new());
            }
            Update::Done(text) => {
                let text = format!("{}{text}", self.before).trim_end().to_string();
                if text.trim().is_empty() { return self.notice("I heard nothing"); }
                self.last.clone_from(&text);
                self.scene = Scene { sure: text.clone(), ..Default::default() };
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
        self.scene = Scene { sure: self.last.clone(), ..Default::default() };
        self.stuck();
    }
    /// Says it in the capsule, for a moment. Whatever ran is over.
    fn notice(&mut self, text: &str) {
        self.no_escape();
        self.scene = Scene { sure: text.into(), warning: true, ..Default::default() };
        self.phase = Phase::Notice { since: Instant::now() };
        unsafe { SetTimer(Some(self.window), TICK, 15, None); }
    }
    fn no_escape(&self) { for id in [CANCEL_KEY, CANCEL_HELD] { unsafe { let _ = UnregisterHotKey(Some(self.window), id); } } }
    fn idle(&mut self) {
        if let Phase::Listening { mic, .. } = &self.phase { mic.cancel(); }
        self.id = 0; // nothing that still comes counts
        self.no_escape();
        self.phase = Phase::Idle;
        self.used = Instant::now();
        if let Some(o) = &mut self.overlay { o.hide(); }
        // SAFETY: our own window and timer. From here the timer only waits for Space to go up, and then to free the drawing objects.
        unsafe { SetTimer(Some(self.window), TICK, if self.eating { 15 } else { KEEP.as_millis() as u32 }, None); }
    }
    fn tick(&mut self) {
        if self.eating && !target::down(VK_SPACE) {
            self.eating = false;
            for (id, _) in EAT { unsafe { let _ = UnregisterHotKey(Some(self.window), id); } }
            if matches!(self.phase, Phase::Idle) { unsafe { SetTimer(Some(self.window), TICK, KEEP.as_millis() as u32, None); } }
        }
        // With Ctrl and Shift held Windows opens Task Manager for it, but nobody wants the text any more.
        if matches!(self.phase, Phase::Listening { .. } | Phase::Finishing) && target::down(VK_ESCAPE) { return self.idle(); }
        match &mut self.phase {
            Phase::Idle => {
                if self.used.elapsed() >= KEEP - Duration::from_secs(1) {
                    self.overlay = None;
                    unsafe { let _ = KillTimer(Some(self.window), TICK); }
                }
                return;
            }
            Phase::Listening { mic, since, held, news } => {
                self.scene.listening = mic.level().is_some();
                self.scene.level = mic.level().unwrap_or(0.0);
                if !*held && news.elapsed() > FORGOTTEN { mic.finish(); self.phase = Phase::Finishing; return; }
                if *held && !target::down(VK_SPACE) {
                    *held = false;
                    if since.elapsed() >= TAP { mic.finish(); self.phase = Phase::Finishing; }
                }
            }
            Phase::Finishing => { self.scene.listening = false; }
            Phase::Typing { text, since, clear } => {
                let waited = since.elapsed();
                if !target::modifiers_down() && *clear {
                    let text = format!("{text} "); // so the next dictation does not stick to this one
                    let same = unsafe { GetForegroundWindow() } == self.target;
                    if same && self.target != self.window && !target::out_of_reach(self.target) && target::type_text(&text) { return self.idle(); }
                    self.stuck();
                } else if waited > if *clear { Duration::from_secs(5) } else { ANSWER } { self.stuck(); }
            }
            Phase::Stuck { since } => {
                if since.elapsed() > Duration::from_secs(15) { return self.idle(); }
                if let Some(o) = &mut self.overlay { o.clickable_under_mouse(); }
            }
            Phase::Notice { since } => if since.elapsed() > Duration::from_millis(2200) { return self.idle(); },
        }
        self.draw();
    }
    fn stuck(&mut self) {
        self.no_escape();
        self.scene.warning = true;
        self.scene.unsure = "  Click to copy".into();
        self.phase = Phase::Stuck { since: Instant::now() };
    }
    fn copy_last(&mut self) {
        if self.overlay.is_none() { self.capsule(); }
        if target::copy(self.window, &self.last) { self.notice("Copied"); self.scene.warning = false; } else { self.notice("The clipboard is busy. Try again."); }
    }
    fn listening_ends(&mut self) { if let Phase::Listening { mic, .. } = &self.phase { mic.finish(); self.phase = Phase::Finishing; } }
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
fn add_tray(h: HWND) {
    let mut d = tray(h);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = TRAY;
    d.szTip = text(&format!("TinyDictation: {HINT}"));
    // A drop: white on nothing, so it reads on a dark and, with its dark edge, on a light taskbar.
    let pixels: Vec<u8> = (0..32 * 32).flat_map(|i| {
        let far = (((i % 32) as f32 - 15.5).powi(2) + ((i / 32) as f32 - 15.5).powi(2)).sqrt();
        match far { ..5.0 => [184, 219, 89, 255], ..12.0 => [30, 26, 24, 255], ..14.5 => [255, 255, 255, 255], _ => [0; 4] }
    }).collect();
    // SAFETY: the picture is 32 x 32 with 4 bytes each, and the mask 1 bit each. Windows copies the icon and `d`.
    unsafe {
        d.hIcon = CreateIcon(None, 32, 32, 1, 32, [0u8; 128].as_ptr(), pixels.as_ptr()).unwrap_or_default();
        let _ = Shell_NotifyIconW(NIM_DELETE, &d);
        if Shell_NotifyIconW(NIM_ADD, &d).as_bool() { let _ = KillTimer(Some(h), TRAY_AGAIN); } else { SetTimer(Some(h), TRAY_AGAIN, 2000, None); } // the taskbar can be late when Windows starts
        let _ = DestroyIcon(d.hIcon);
    }
}
fn say(h: HWND, s: &str) {
    let mut d = tray(h);
    d.uFlags = NIF_INFO;
    d.szInfoTitle = text("TinyDictation");
    d.szInfo = text(s);
    unsafe { let _ = Shell_NotifyIconW(NIM_MODIFY, &d); }
}
fn menu(h: HWND) {
    let has_last = with(|a| !a.last.is_empty()).unwrap_or(false);
    // SAFETY: plain calls with our own window and menu. No borrow of the app is held while the menu is open.
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return };
        let _ = AppendMenuW(m, MF_STRING | MF_GRAYED, 0, &windows::core::HSTRING::from(HINT));
        let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
        let _ = AppendMenuW(m, if has_last { MF_STRING } else { MF_STRING | MF_GRAYED }, COPY_LAST, w!("Copy last text"));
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
        TRAY => if matches!(lp.0 as u32, WM_LBUTTONUP | WM_RBUTTONUP) { menu(h); },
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
        CLICKED => { with(|a| if matches!(a.phase, Phase::Stuck { .. }) { a.copy_last() }); }
        m if m != 0 && m == TASKBAR.load(Relaxed) => add_tray(h), // Explorer started, or restarted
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
    let wav = args.find(|a| a == "--wav").and_then(|_| args.next()).map(PathBuf::from);
    // SAFETY: static strings and our own windows; the mutex is kept open on purpose until the program ends.
    unsafe {
        if CreateMutexW(None, false, w!("Local\\TinyDictation")).is_ok() && GetLastError() == ERROR_ALREADY_EXISTS { return Ok(()); }
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        TASKBAR.store(RegisterWindowMessageW(w!("TaskbarCreated")), Relaxed);
        let me = GetModuleHandleW(None)?;
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me.into(), lpszClassName: w!("TinyDictation"), ..Default::default() });
        let window = CreateWindowExW(WINDOW_EX_STYLE(0), w!("TinyDictation"), w!("TinyDictation"), WS_POPUP, 0, 0, 0, 0, None, None, Some(me.into()), None)?;
        let (dir, to) = (models(), window.0 as isize);
        let engine = Engine::new(Files { asr: dir.join("ar.tzf"), vad: dir.join("silero_vad.onnx") }, move |id, u| { MAIL.lock().unwrap().push((id, u)); post(to, ENGINE, id); });
        APP.set(Some(App { window, engine, wav, overlay: None, phase: Phase::Idle, id: 0, first: 1, before: String::new(), eating: false, target: HWND::default(), scene: Scene::default(), last: String::new(), used: Instant::now(), smooth: true }));
        add_tray(window);
        let _ = WTSRegisterSessionNotification(window, NOTIFY_FOR_THIS_SESSION);
        if RegisterHotKey(Some(window), KEY, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, VK_SPACE.0 as u32).is_err() { say(window, "Another program uses Ctrl+Shift+Space. Close it and start TinyDictation again."); }
        let mut m = MSG::default();
        while GetMessageW(&mut m, None, 0, 0).0 > 0 { let _ = TranslateMessage(&m); DispatchMessageW(&m); }
        APP.with(|a| a.take());
        let _ = Shell_NotifyIconW(NIM_DELETE, &tray(window));
    }
    Ok(())
}
