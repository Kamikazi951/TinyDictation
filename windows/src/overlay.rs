//! The pill that listens, and above it the live text, which a click opens for editing. Only then it takes the keyboard, and the mouse goes through it everywhere except over what is drawn.
use crate::{target::Place, doc::{byte, units}, gfx::{AMBER, CREAM, Canvas, Colour, GREEN, INK, MINT, PAPER, RUST, Rect, Spring, Text, mix, see}};
use std::{ops::Range, sync::atomic::{AtomicBool, Ordering::Relaxed}, time::{Duration, Instant}};
use windows::{Win32::{Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM}, Graphics::{Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow}}, System::LibraryLoader::GetModuleHandleW, UI::{HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI}, Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture}, WindowsAndMessaging::*}}, core::{Result, w}};

/// Sizes in units of 1/96 inch. The window is larger than what is drawn and otherwise empty.
const WIDTH: f32 = 500.0;
const HEIGHT: f32 = 224.0;
const ABOVE_TASKBAR: f32 = 6.0;
/// The same above the field where the user writes, which mostly has a frame around it.
const ABOVE_FIELD: f32 = 10.0;
const PILL: f32 = 32.0;
/// From the bottom of the window to the middle of the pill.
const PILL_UP: f32 = 28.0;
const TEXT_WIDTH: f32 = 420.0;
const TEXT_SIZE: f32 = 14.0;
const LINES: u32 = 3;
/// While the text is edited it may be higher.
const EDIT_LINES: u32 = 6;
const PAD: (f32, f32) = (16.0, 11.0);
const CARD_ROUND: f32 = 15.0;
/// The background lets a little of the screen through, and its outline is only a hint.
const SOLID: f32 = 0.91;
const OUTLINE: f32 = 0.2;
/// A new word needs this long to appear.
const APPEAR: f32 = 0.18;
const BARS: usize = 10;
/// The middle bars are what is heard now, the ones beside them what was heard this long before.
const STEP: f32 = 0.05;
/// The mouse and keyboard messages of this window go on to the one given to `Overlay::new`, with this added to their number.
pub const INPUT: u32 = WM_APP + 0x1000;
static OVER_TEXT: AtomicBool = AtomicBool::new(false);

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    /// Going away, or gone.
    #[default] Closed,
    /// The microphone is not open yet.
    Opening,
    Listening,
    /// The microphone is closed, and the text can be edited.
    Paused,
    /// The last words are on their way.
    Working,
    /// The pill says `Scene::label`.
    Label,
}
#[derive(Default, Clone, PartialEq)]
pub struct Scene { pub mode: Mode, pub text: String, /// The bytes of it that may still change.
    pub unsure: Range<usize>, /// While it is edited: where the selection began, and the caret.
    pub caret: Option<(usize, usize)>, pub label: String, pub warning: bool, /// See `Ear`.
    pub voice: f32, pub buttons: bool }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Move { Left, Right, On, Up, Down, Home, End }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part { Cancel, Done, Rest, Card }

/// The live text: its layout, and when each of its words came.
struct Words { text: Text, all: String, unsure: Range<usize>, rtl: bool, born: Vec<(u32, u32, Instant)> }

pub struct Overlay { window: HWND, canvas: Canvas, words: Option<Words>, pill: [Spring; 2], card: [Spring; 2], scroll: Spring, shown: f32, card_shown: f32, buttons: f32, voice: f32, trail: [f32; BARS / 2], stepped: f32, bars: [f32; BARS], caret: Option<(usize, usize)>, /// Where the text should be scrolled to.
    view: f32, /// Where the window is when nothing is in its way, and the part of the screen it may use.
    home: RECT, area: RECT, /// The window that gets the text, and where the user writes in it.
    near: HWND, writes: Option<Place>, /// How far above `home` it is, in pixels, and how far it should be.
    up: Spring, lift: i32, moved: Instant, drawn: Vec<f32>, done: Scene, label: String, began: Instant, last: Instant, visible: bool, clickable: bool, over: Option<Part>, pub light: bool }

/// Arabic, Hebrew and their relatives: the first letter with a direction decides for the whole text.
pub fn right_to_left(s: &str) -> bool {
    s.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff | 0x1e800..=0x1efff))
}

/// Tells a voice from the noise of the room, which it gets to know: 0 is only the room, 1 a clear voice.
pub struct Ear { room: f32, pub voice: f32 }
impl Default for Ear { fn default() -> Self { Ear { room: -50.0, voice: 0.0 } } }
impl Ear {
    /// `peak` is the loudest sample of the last `dt` seconds.
    pub fn hear(&mut self, peak: f32, dt: f32) {
        let db = 20.0 * peak.max(1e-4).log10();
        // Between two words it is quiet at once; a fan that starts is learned slowly.
        self.room = if db < self.room { self.room + (db - self.room) * (dt / 0.15).min(1.0) } else { (self.room + 6.0 * dt).min(db) }.clamp(-65.0, -28.0);
        self.voice = ((db - self.room - 9.0) / 26.0).clamp(0.0, 1.0);
    }
}

/// Heights of the bars, 0 to 1. While it listens they are only what was heard: silence is a row of still dots.
fn heard(trail: &[f32; BARS / 2]) -> [f32; BARS] {
    std::array::from_fn(|i| {
        let far = (i as f32 - (BARS as f32 - 1.0) / 2.0).abs() as usize; // 0 in the middle
        trail[far] * (1.0 - 0.1 * far as f32) * [0.92, 0.72, 1.0, 0.8, 1.0, 0.86, 1.0, 0.76, 0.95, 0.85][i]
    })
}
/// A wave that runs through them while the last words are on their way.
fn wave(t: f32) -> [f32; BARS] {
    std::array::from_fn(|i| 0.5 * (-(i as f32 - (t % 0.8) / 0.8 * (BARS as f32 + 3.0) + 2.0).powi(2) / 2.2).exp())
}

/// Words that were there in `old` keep their age, also when they are corrected, so only new ones appear slowly.
fn ages(text: &str, old: &str, before: &[(u32, u32, Instant)], now: Instant) -> Vec<(u32, u32, Instant)> {
    let words: Vec<&str> = text.split_inclusive(' ').collect();
    let old: Vec<&str> = old.split_inclusive(' ').take(before.len()).collect();
    let same = |a: &&str, b: &&str| a.trim_end() == b.trim_end();
    let front = words.iter().zip(&old).take_while(|(a, b)| same(a, b)).count();
    let back = words[front..].iter().rev().zip(old[front..].iter().rev()).take_while(|(a, b)| same(a, b)).count();
    let (mut at, mut new) = (0, 0);
    words.iter().enumerate().map(|(i, w)| {
        let was = if i + back >= words.len() { Some(i + old.len() - words.len()) } else { Some(i).filter(|i| i + back < old.len()) };
        let born = was.map_or_else(|| { new += 1; now + Duration::from_millis(35) * (new - 1).min(6) }, |i| before[i].2);
        let len = w.encode_utf16().count() as u32;
        at += len;
        (at - len, len, born)
    }).collect()
}

/// How far this window has to go up so that it does not cover the place where the user writes. 0 when that is somewhere else, or when there is no room above.
fn lift(me: &RECT, area: &RECT, at: &Place, gap: i32) -> Option<i32> {
    let high = |r: &RECT| r.bottom - r.top;
    let keep = match (at.field, at.line) {
        (Some(f), _) if high(&f) * 3 <= high(area) => f,
        // A document or a terminal: only the line with the cursor, and some above it, because a terminal can have a box drawn around the text and more below it.
        (f, Some(l)) => RECT { top: l.top - 4 * high(&l), bottom: l.bottom, ..f.unwrap_or(*area) },
        _ => return None, // not known
    };
    // Above a text of three lines this window is empty.
    let covers = keep.left < me.right && keep.right > me.left && keep.top < me.bottom && keep.bottom > me.top + high(me) * 2 / 5;
    let up = me.bottom - keep.top + gap;
    Some(if covers && me.top - up >= area.top { up } else { 0 })
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: called by Windows with our own window; the owner is the window given at its creation.
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP | WM_MOUSEMOVE | WM_MOUSEWHEEL | WM_KEYDOWN | WM_CHAR => {
                if msg == WM_LBUTTONDOWN { SetCapture(h); } else if msg == WM_LBUTTONUP { let _ = ReleaseCapture(); }
                if msg != WM_MOUSEMOVE || wp.0 & 1 == 1 { let _ = PostMessageW(Some(HWND(GetWindowLongPtrW(h, GWLP_USERDATA) as _)), INPUT + msg, wp, lp); }
            }
            // Alt+F4 while the text is edited: like Esc.
            WM_CLOSE => { let _ = PostMessageW(Some(HWND(GetWindowLongPtrW(h, GWLP_USERDATA) as _)), INPUT + WM_KEYDOWN, WPARAM(0x1b), LPARAM(0)); }
            WM_SETCURSOR if OVER_TEXT.load(Relaxed) => { SetCursor(LoadCursorW(None, IDC_IBEAM).ok()); return LRESULT(1); }
            _ => return DefWindowProcW(h, msg, wp, lp),
        }
    }
    LRESULT(0)
}

impl Overlay {
    /// On the screen where `near` is, at the bottom in the middle, or higher if the user writes there: see `avoid`.
    pub fn new(owner: HWND, near: HWND) -> Result<Overlay> {
        // SAFETY: plain calls with static names and our own window.
        unsafe {
            let me = GetModuleHandleW(None)?;
            let class = w!("TinyDictationCapsule");
            RegisterClassW(&WNDCLASSW { style: CS_DBLCLKS, lpfnWndProc: Some(proc), hInstance: me.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_HAND)?, ..Default::default() });
            let window = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT, class, w!("TinyDictation"), WS_POPUP, 0, 0, 1, 1, None, None, Some(me.into()), None)?;
            SetWindowLongPtrW(window, GWLP_USERDATA, owner.0 as isize);
            let made = SetLayeredWindowAttributes(window, Default::default(), 255, LWA_ALPHA).and_then(|_| Canvas::new(window));
            let canvas = match made { Ok(c) => c, Err(e) => { let _ = DestroyWindow(window); return Err(e); } };
            let now = Instant::now();
            // From here on `Drop` closes the window.
            let mut o = Overlay { window, canvas, words: None, pill: [Spring::default(); 2], card: [Spring::default(); 2], scroll: Spring::default(), shown: 0.0, card_shown: 0.0, buttons: 0.0, voice: 0.0, trail: [0.0; BARS / 2], stepped: 0.0, bars: [0.0; BARS], caret: None, view: 0.0, home: RECT::default(), area: RECT::default(), near: HWND::default(), writes: None, up: Spring::default(), lift: 0, moved: now, drawn: Vec::new(), done: Scene::default(), label: String::new(), began: now, last: now, visible: false, clickable: false, over: None, light: false };
            o.place(near)?;
            Ok(o)
        }
    }
    /// Moves to the screen of `near` and starts again, small.
    pub fn place(&mut self, near: HWND) -> Result<()> {
        self.set_clickable(false);
        // SAFETY: plain calls with our own window and locals.
        unsafe {
            let screen = MonitorFromWindow(near, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(screen, &mut info).ok()?;
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            let px = |v: f32| (v * x as f32 / 96.0).round() as i32;
            let (w, h, area) = (px(WIDTH), px(HEIGHT), info.rcWork);
            self.canvas.resize(w, h, x as f32)?;
            let (left, bottom) = ((area.left + area.right - w) / 2, area.bottom - px(ABOVE_TASKBAR));
            (self.home, self.area) = (RECT { left, top: bottom - h, right: left + w, bottom }, area);
            // In the same window as the last time the user mostly writes in the same place.
            if std::mem::replace(&mut self.near, near) != near { self.writes = None; }
            self.lift = self.writes.and_then(|at| lift(&self.home, &area, &at, px(ABOVE_FIELD))).unwrap_or(0);
            self.up = Spring::at(self.lift as f32);
            SetWindowPos(self.window, Some(HWND_TOPMOST), left, self.home.top - self.lift, w, h, SWP_NOACTIVATE)?;
        }
        (self.pill, self.words) = ([Spring::at(34.0), Spring::at(8.0)], None);
        (self.shown, self.card_shown, self.buttons, self.voice, self.trail, self.bars, self.over) = (0.0, 0.0, 0.0, 0.0, [0.0; BARS / 2], [0.0; BARS], None);
        self.drawn.clear();
        (self.began, self.last) = (Instant::now(), Instant::now());
        Ok(())
    }

    /// Goes up if it would cover the place where the user writes.
    pub fn avoid(&mut self, at: Place) {
        if let Some(up) = lift(&self.home, &self.area, &at, (ABOVE_FIELD * self.canvas.dpi / 96.0).round() as i32) { (self.writes, self.lift) = (Some(at), up); }
    }

    fn read(&mut self, s: &Scene, now: Instant) -> Result<()> {
        if self.words.as_ref().is_some_and(|w| w.all == s.text && w.unsure == s.unsure) { return Ok(()); }
        let rtl = right_to_left(&s.text);
        let text = self.canvas.text(&s.text, TEXT_SIZE, 400, TEXT_WIDTH, rtl)?;
        let at = units(&s.text, s.unsure.start);
        if !s.unsure.is_empty() { self.canvas.tint(&text, at, units(&s.text, s.unsure.end) - at, see(self.pen(), 0.62))?; }
        let born = self.words.as_ref().map_or_else(|| ages(&s.text, "", &[], now), |w| ages(&s.text, &w.all, &w.born, now));
        self.words = Some(Words { text, all: s.text.clone(), unsure: s.unsure.clone(), rtl, born });
        Ok(())
    }

    /// Moves everything a step and draws it. `smooth` is off for people who told Windows to show no animations. False once it is gone.
    pub fn show(&mut self, s: &Scene, smooth: bool) -> Result<bool> {
        let now = Instant::now();
        let before = std::mem::replace(&mut self.last, now);
        let dt = now.duration_since(before).as_secs_f32().min(0.1);
        let open = s.mode != Mode::Closed;
        if !open && !self.visible { return Ok(false); }
        if s.mode == Mode::Label { self.label = if s.label.chars().count() > 90 { s.label.chars().take(89).chain(['…']).collect() } else { s.label.clone() }; }
        let editing = s.caret.is_some();
        let has_text = open && (editing || !s.text.trim().is_empty());
        if has_text { self.read(s, now)?; } else if open && self.card_shown <= 0.0 { self.words = None; }
        let label = if s.mode == Mode::Label { Some(self.canvas.fit(&self.label, 13.0, 500, WIDTH - 60.0)?) } else { None };

        // Where everything should be.
        let near = |v: &mut f32, to: f32, time: f32| *v = if smooth { let n = *v + (to - *v) * (1.0 - (-dt / time).exp()); if (to - n).abs() < 0.004 { to } else { n } } else { to };
        near(&mut self.shown, open as u8 as f32, if open { 0.045 } else { 0.05 });
        let hears = matches!(s.mode, Mode::Opening | Mode::Listening);
        let buttons = hears && (s.buttons || self.over.is_some_and(|o| o != Part::Card)) || s.mode == Mode::Paused;
        near(&mut self.buttons, buttons as u8 as f32, 0.06);
        let voice = if s.mode == Mode::Listening { s.voice } else { 0.0 };
        let time = if voice > self.voice { 0.03 } else { 0.14 };
        near(&mut self.voice, voice, time);
        self.stepped += dt;
        while self.stepped >= STEP { self.stepped -= STEP; self.trail.rotate_right(1); }
        self.trail[0] = self.voice;
        let size = match (s.mode, &label) {
            (Mode::Closed, _) => [30.0, 8.0],
            (_, Some(t)) => [t.w + 44.0, PILL],
            _ => [if buttons { 122.0 } else { 70.0 }, PILL],
        };
        let go = |v: &mut Spring, to: f32, pull: f32, damp: f32| if smooth { v.go(to, pull, damp, dt) } else { *v = Spring::at(to) };
        for (v, to) in self.pill.iter_mut().zip(size) { go(v, to, 24.0, 0.78); }
        if self.up.now != self.lift as f32 {
            go(&mut self.up, self.lift as f32, 18.0, 1.0);
            unsafe { let _ = SetWindowPos(self.window, None, self.home.left, self.home.top - self.up.now.round() as i32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
        }
        if let Some(w) = &self.words {
            let line = w.text.h / w.text.lines as f32;
            let seen = line * w.text.lines.min(if editing { EDIT_LINES } else { LINES }) as f32;
            let want = [w.text.w.max(if editing { 60.0 } else { 0.0 }) + PAD.0 * 2.0, seen + PAD.1 * 2.0];
            // The end of the text, or while it is edited the caret, stays in view.
            if s.caret != self.caret || w.all != self.done.text {
                if let Some((_, c)) = s.caret {
                    let (_, top, h, ..) = w.text.caret(units(&w.all, c));
                    self.view = self.view.min(top).max(top + h - seen);
                }
                self.moved = now;
            }
            self.view = if editing { self.view.clamp(0.0, (w.text.h - seen).max(0.0)) } else { w.text.h - seen };
            if self.card_shown == 0.0 && has_text {
                self.card = [Spring::at(want[0] * 0.9), Spring::at(want[1])]; self.scroll = Spring::at(self.view);
            }
            for (v, to) in self.card.iter_mut().zip(want) { go(v, to, 20.0, 1.0); }
            go(&mut self.scroll, self.view, 20.0, 1.0);
        }
        near(&mut self.card_shown, has_text as u8 as f32, 0.06);
        self.caret = s.caret;
        let heights = match s.mode { Mode::Working if smooth => wave(now.duration_since(self.began).as_secs_f32()), Mode::Listening => heard(&self.trail), _ => [0.0; BARS] };
        for (b, to) in self.bars.iter_mut().zip(heights) { near(b, to, 0.025); }

        // A picture like the last one is not drawn again: in silence nothing moves, and nothing is spent.
        let blink = s.caret.is_some() && (s.mode != Mode::Paused || now.duration_since(self.moved).as_millis() % 1060 < 530);
        let young = self.words.as_ref().is_some_and(|w| w.born.iter().any(|b| before.saturating_duration_since(b.2).as_secs_f32() < APPEAR));
        let mut sizes = vec![blink as u8 as f32, self.over.map_or(0.0, |o| o as u8 as f32 + 1.0), self.light as u8 as f32, self.shown, self.card_shown, self.buttons, self.voice, self.scroll.now];
        sizes.extend(self.pill.iter().chain(&self.card).map(|v| v.now).chain(self.bars));
        let same = Scene { voice: s.voice, ..self.done.clone() } == *s;
        if young || !same || sizes != self.drawn {
            self.canvas.paint([0.0; 4], |c| self.render(c, s, label.as_ref(), (before, now), smooth, blink))?;
            self.drawn = sizes;
            if !same { self.done = s.clone(); }
        }
        if open && !self.visible { self.visible = true; unsafe { let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE); } }
        if !open && self.shown <= 0.0 { self.hide(); }
        Ok(self.visible)
    }

    fn render(&self, c: &Canvas, s: &Scene, label: Option<&Text>, (before, now): (Instant, Instant), smooth: bool, blink: bool) -> Result<()> {
        let a = self.shown;
        let (pen, paper, live) = (self.pen(), if self.light { PAPER } else { INK }, if self.light { GREEN } else { MINT });
        let warn = if self.light { RUST } else { AMBER };
        let (x, y) = (WIDTH / 2.0, HEIGHT - PILL_UP);
        let pill = Rect::middle(x, y, self.pill[0].now, self.pill[1].now);
        c.shade(pill, PILL / 2.0, a * 0.6);
        c.fill(pill, PILL / 2.0, see(paper, SOLID * a));
        // The rim lights up with the voice too.
        c.edge(pill, PILL / 2.0, 1.0 + 0.6 * self.voice, see(mix(pen, live, (self.voice * 3.0).min(1.0)), (OUTLINE + 0.6 * self.voice) * a));
        c.inside(pill.grow(-2.0), || {
            if let Some(t) = label {
                let left = x - (t.w + 14.0) / 2.0;
                c.fill(Rect::middle(left + 3.0, y, 6.0, 6.0), 3.0, see(if s.warning { warn } else { live }, a));
                c.put(t, left + 14.0, y - t.h / 2.0 - 0.5, see(pen, a));
                return Ok(());
            }
            let quiet = match s.mode { Mode::Opening => 0.35, Mode::Closed | Mode::Paused => 0.0, Mode::Working if !smooth => 0.45, _ => 0.7 };
            for (i, h) in self.bars.iter().enumerate() {
                let at = x + (i as f32 - (BARS as f32 - 1.0) / 2.0) * 4.6;
                let lit = if s.mode == Mode::Listening { (h * 5.0).min(1.0) } else { 0.0 };
                c.fill(Rect::middle(at, y, 2.4, 3.0 + 16.0 * h), 1.2, see(if s.warning { warn } else { mix(pen, live, lit) }, a * (quiet + (1.0 - quiet) * lit)));
            }
            let b = a * self.buttons;
            if s.mode == Mode::Paused {
                let t = c.fit(crate::words::t("speak"), 12.5, 500, self.pill[0].now - 58.0)?;
                c.put(&t, x - t.w / 2.0, y - t.h / 2.0 - 0.5, see(live, b * if self.over == Some(Part::Rest) { 1.0 } else { 0.85 }));
            }
            if b > 0.01 {
                let (no, yes) = (self.button(Part::Cancel), self.button(Part::Done));
                let (nx, ny, yx) = (no.x + no.w / 2.0, y, yes.x + yes.w / 2.0);
                c.fill(no, 11.0, see(pen, b * if self.over == Some(Part::Cancel) { 0.34 } else { 0.18 }));
                for d in [-1.0, 1.0] { c.line((nx - 3.2, ny - 3.2 * d), (nx + 3.2, ny + 3.2 * d), 1.6, see(pen, b)); }
                c.fill(yes, 11.0, see(pen, b * if self.over == Some(Part::Done) { 1.0 } else { 0.88 }));
                c.check((yx, ny), 8.8, (1.0, 1.0), 1.7, see(paper, b));
            }
            Ok(())
        })?;

        let (Some(w), k) = (&self.words, self.card_shown * a) else { return Ok(()) };
        if k <= 0.01 { return Ok(()); }
        let card = self.card_at();
        c.shade(card, CARD_ROUND, k * 0.6);
        c.fill(card, CARD_ROUND, see(paper, SOLID * k));
        c.edge(card, CARD_ROUND, 1.0, if s.caret.is_some() { see(live, 0.55 * k) } else { see(pen, k * if self.over == Some(Part::Card) { 0.5 } else { OUTLINE }) });
        let unsure = units(&w.all, w.unsure.start)..units(&w.all, w.unsure.end);
        for &(from, len, born) in &w.born {
            let age = |at: Instant| if smooth { (at.saturating_duration_since(born).as_secs_f32() / APPEAR).min(1.0) } else { 1.0 };
            // Until a frame has shown it in full, and all of them while the card itself fades.
            let (last, age) = (age(before), age(now));
            if last < 1.0 || k < 1.0 || self.drawn.get(4).is_some_and(|k| *k < 1.0) { c.tint(&w.text, from, len, see(pen, k * age * if unsure.contains(&from) { 0.62 } else { 1.0 }))?; }
        }
        let (left, top) = self.text_place(w);
        c.inside(Rect { x: card.x + 6.0, y: card.y + PAD.1 - 1.0, w: card.w - 12.0, h: card.h - PAD.1 * 2.0 + 2.0 }, || {
            if let Some((from, to)) = s.caret && from != to {
                let (from, to) = (units(&w.all, from.min(to)), units(&w.all, from.max(to)));
                for r in w.text.areas(from, to - from) { c.fill(Rect { x: r.x + left, y: r.y + top, ..r }, 3.0, see(live, 0.3 * k)); }
            }
            c.draw(&w.text, left, top, see(pen, k));
            if let Some((_, at)) = s.caret && blink {
                let (x, y, h, ..) = w.text.caret(units(&w.all, at));
                c.fill(Rect { x: left + x - 0.8, y: top + y + 1.5, w: 1.6, h: h - 3.0 }, 0.8, see(live, k));
            }
            Ok(())
        })
    }
    /// The top left corner of the text's own box, which is `TEXT_WIDTH` wide.
    fn text_place(&self, w: &Words) -> (f32, f32) {
        let card = self.card_at();
        (if w.rtl { card.x + card.w - PAD.0 - TEXT_WIDTH } else { card.x + PAD.0 }, card.y + PAD.1 - self.scroll.now)
    }
    /// The place in the text at this point of the window, in pixels.
    pub fn text_at(&self, x: i32, y: i32) -> Option<usize> {
        let w = self.words.as_ref()?;
        let (k, (left, top)) = (96.0 / self.canvas.dpi, self.text_place(w));
        Some(byte(&w.all, w.text.at(x as f32 * k - left, y as f32 * k - top)))
    }
    /// Where an arrow or another key takes the caret from `at`. The text must be the one shown last.
    pub fn moved(&self, at: usize, how: Move) -> Option<usize> {
        let w = self.words.as_ref()?;
        let u = units(&w.all, at);
        let (x, y, h, _, next) = w.text.caret(u);
        // Left goes on in Arabic, and back in English.
        let to = match how {
            Move::Left if w.rtl => next,
            Move::Right if !w.rtl => next,
            Move::Left | Move::Right => if u == 0 { 0 } else { w.text.caret(u - 1).3 },
            Move::On => next,
            Move::Up if y <= 0.5 => 0,
            Move::Up => w.text.at(x, y - h / 2.0),
            Move::Down if y + h >= w.text.h - 0.5 => u32::MAX,
            Move::Down => w.text.at(x, y + h * 1.5),
            Move::Home | Move::End => {
                let (lines, mut from, mut i) = (w.text.line_lengths(), 0, 0);
                while i + 1 < lines.len() && u >= from + lines[i].0 { from += lines[i].0; i += 1; }
                let (len, space) = lines.get(i).copied().unwrap_or_default();
                if how == Move::Home { from } else { from + len - (i + 1 < lines.len() && space) as u32 }
            }
        };
        Some(byte(&w.all, to))
    }
    pub fn right_to_left(&self) -> bool { self.words.as_ref().is_some_and(|w| w.rtl) }
    pub fn wheel(&mut self, turns: f32) { self.view -= turns * 40.0; }
    /// Takes the keyboard. The click that led here allows it.
    pub fn focus(&self) { unsafe { let _ = SetForegroundWindow(self.window); } }
    pub fn focused(&self) -> bool { unsafe { GetForegroundWindow() == self.window } }
    fn pen(&self) -> Colour { if self.light { INK } else { CREAM } }
    fn card_at(&self) -> Rect {
        let (w, h) = (self.card[0].now, self.card[1].now);
        Rect { x: (WIDTH - w) / 2.0, y: HEIGHT - PILL_UP - PILL / 2.0 - 8.0 - h + 5.0 * (1.0 - self.card_shown), w, h }
    }
    fn button(&self, p: Part) -> Rect { let side = if p == Part::Cancel { -1.0 } else { 1.0 }; Rect::middle(WIDTH / 2.0 + side * (self.pill[0].now / 2.0 - 16.0), HEIGHT - PILL_UP, 22.0, 22.0) }

    fn hide(&mut self) {
        self.set_clickable(false);
        (self.visible, self.words) = (false, None);
        // SAFETY: our own window.
        unsafe { let _ = ShowWindow(self.window, SW_HIDE); }
    }
    /// Looks where the mouse is. Over the pill and the card the window takes clicks, if `clicks` have a use now; elsewhere it never does.
    pub fn follow_mouse(&mut self, clicks: bool) {
        if unsafe { GetCapture() } == self.window { return; } // it is being dragged over
        OVER_TEXT.store(false, Relaxed);
        if !clicks { self.over = None; return self.set_clickable(false); }
        let (mut p, mut r) = (POINT::default(), Default::default());
        // SAFETY: both calls write into locals.
        unsafe { let _ = GetCursorPos(&mut p); let _ = GetWindowRect(self.window, &mut r); }
        let k = 96.0 / self.canvas.dpi;
        let (x, y) = ((p.x - r.left) as f32 * k, (p.y - r.top) as f32 * k);
        self.over = self.part_at(x, y);
        OVER_TEXT.store(self.over == Some(Part::Card), Relaxed);
        self.set_clickable(self.over.is_some());
    }
    fn part_at(&self, x: f32, y: f32) -> Option<Part> {
        if self.card_shown > 0.5 && self.card_at().has(x, y) { return Some(Part::Card); }
        let on = Rect::middle(WIDTH / 2.0, HEIGHT - PILL_UP, self.pill[0].now, self.pill[1].now).has(x, y);
        on.then(|| [Part::Cancel, Part::Done].into_iter().find(|b| self.buttons > 0.5 && self.button(*b).grow(3.0).has(x, y)).unwrap_or(Part::Rest))
    }
    /// What is at this point of the window, in pixels.
    pub fn part(&self, x: i32, y: i32) -> Option<Part> { let k = 96.0 / self.canvas.dpi; self.part_at(x as f32 * k, y as f32 * k) }
    /// What the mouse is on.
    pub fn under(&self) -> Option<Part> { self.over }
    fn set_clickable(&mut self, on: bool) {
        if on == self.clickable { return; }
        self.clickable = on;
        // SAFETY: our own window.
        unsafe {
            let style = GetWindowLongPtrW(self.window, GWL_EXSTYLE);
            let through = WS_EX_TRANSPARENT.0 as isize;
            SetWindowLongPtrW(self.window, GWL_EXSTYLE, if on { style & !through } else { style | through });
        }
    }
}
impl Drop for Overlay { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.window); } } }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_first_letter_decides_the_direction() {
        for s in ["سلام Claude", "123 سلام", "\"واخا\""] { assert!(right_to_left(s), "{s}"); }
        for s in ["Claude كود", "git", "", "12"] { assert!(!right_to_left(s), "{s}"); }
    }
    #[test]
    fn a_corrected_word_keeps_its_age_and_a_new_one_starts() {
        let t = Instant::now();
        let first = ages("سلام Cloud", "", &[], t);
        let later = t + Duration::from_secs(1);
        let next = ages("سلام Claude Code", "سلام Cloud", &first, later);
        assert_eq!(next.iter().map(|w| (w.0, w.1)).collect::<Vec<_>>(), [(0, 5), (5, 7), (12, 4)]);
        assert!(next[1].2 < later && next[2].2 >= later);
        let split = ages("push Git hub now", "push Github now", &ages("push Github now", "", &[], t), later);
        assert_eq!(split.iter().map(|w| w.2 < later).collect::<Vec<_>>(), [true, true, false, true]);
    }
    #[test]
    fn it_goes_up_only_when_it_would_cover_the_text_field() {
        let r = |left, top, right, bottom| RECT { left, top, right, bottom };
        let (area, me) = (r(0, 0, 1920, 1040), r(710, 810, 1210, 1034));
        let up = |field, line| lift(&me, &area, &Place { field, line }, 10);
        assert_eq!(up(Some(r(600, 940, 1300, 1000)), Some(r(610, 950, 611, 970))), Some(104)); // a chat box: 10 above it
        assert_eq!(up(Some(r(600, 480, 1300, 540)), None), Some(0)); // in the middle of the screen
        assert_eq!(up(Some(r(600, 840, 1300, 890)), None), Some(0)); // lower, but still above the live text
        assert_eq!(up(Some(r(1400, 940, 1900, 1000)), None), Some(0)); // beside it
        let all = Some(r(0, 40, 1920, 1040)); // a terminal
        assert_eq!((up(all, None), up(all, Some(r(0, 200, 50, 220))), up(all, Some(r(0, 960, 50, 980)))), (None, Some(0), Some(164)));
        assert_eq!(up(None, Some(r(0, 960, 1, 980))), Some(164)); // only the cursor is known
        assert_eq!(lift(&r(0, 76, 500, 300), &r(0, 0, 500, 306), &Place { field: Some(r(0, 200, 500, 290)), line: None }, 10), Some(0)); // no room
    }
    /// Shows every state of the pill for a second, to look at: cargo test --release look -- --ignored
    #[test]
    #[ignore]
    fn look() {
        let scene = |mode, sure: &str, unsure: &str, label: &str, buttons| Scene { mode, text: format!("{sure}{unsure}"), unsure: sure.len()..sure.len() + unsure.len(), label: label.into(), warning: !label.is_empty(), buttons, ..Default::default() };
        let scenes = [
            (0.0, scene(Mode::Opening, "", "", "", false)), (0.0, scene(Mode::Listening, "", "", "", false)), (0.5, scene(Mode::Listening, "", "سلام", "", false)),
            (0.7, scene(Mode::Listening, "سلام، بغيت", " نصاوب", "", false)), (0.9, scene(Mode::Listening, "سلام، بغيت نصاوب واحد commit فـ GitHub ومن بعد نشوف واش الكود خدام مزيان،", " وإلا ما خدمش نعاودو", "", true)),
            (0.4, scene(Mode::Listening, "سلام، بغيت نصاوب واحد commit فـ GitHub ومن بعد نشوف واش الكود خدام مزيان، وإلا ما خدمش نعاودو نشوفوه مرة أخرى حتى يتصلح كلشي، ومن بعد غادي نصيفطو النسخة الجديدة للناس اللي", " كيتسناوها", "", true)),
            (0.0, Scene { caret: Some((0, "سلام، بغيت نصاوب واحد commit".len())), ..scene(Mode::Paused, "سلام، بغيت نصاوب واحد commit فـ GitHub ومن بعد نشوف واش الكود خدام مزيان، وإلا ما خدمش نعاودو نشوفوه مرة أخرى حتى يتصلح كلشي، ومن بعد غادي نصيفطو النسخة الجديدة للناس اللي كيتسناوها", "", "", true) }),
            (0.0, Scene { caret: Some((9, 9)), ..scene(Mode::Paused, "Open the pull request and check the tests.", "", "", true) }),
            (0.0, scene(Mode::Working, "Open the pull request and check the tests.", "", "", false)), (0.0, scene(Mode::Label, "Open the pull request and check the tests.", "", "Click to copy", false)), (0.0, scene(Mode::Label, "", "", "I heard nothing", false)), (0.0, scene(Mode::Closed, "", "", "", false)),
        ];
        let mut o = Overlay::new(HWND::default(), HWND::default()).unwrap();
        o.light = std::env::var_os("LIGHT").is_some();
        for (level, mut s) in scenes {
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(1) { s.voice = level * (0.6 + 0.4 * (t.elapsed().as_secs_f32() * 14.0).sin()); o.show(&s, true).unwrap(); std::thread::sleep(Duration::from_millis(15)); }
        }
        assert!(!o.visible);
    }
    #[test]
    fn silence_is_still_and_a_voice_shows() {
        let mut ear = Ear::default();
        let mut run = |db: f32, seconds: f32| { for i in 0..(seconds / 0.015) as u32 { ear.hear(10f32.powf((db + 3.0 * (i as f32).sin()) / 20.0), 0.015); } ear.voice };
        assert_eq!(run(-80.0, 1.0), 0.0); // a silent room
        assert!(run(-20.0, 0.5) > 0.9);
        assert_eq!(run(-46.0, 2.0), 0.0); // a fan
        assert!(run(-15.0, 0.5) > 0.6);
        run(-35.0, 10.0); // a loud fan is learned
        assert!(run(-35.0, 0.1) < 0.05 && run(-8.0, 0.5) > 0.4);
        assert_eq!(heard(&[0.0; 5]), [0.0; BARS]);
        let new = heard(&[1.0, 0.0, 0.0, 0.0, 0.0]);
        assert!(new[4] > 0.8 && new[5] > 0.8 && new[3] == 0.0 && new[6] == 0.0);
        for i in 0..200 { assert!(wave(i as f32 * 0.05).iter().all(|h| (0.0..=1.0).contains(h))); }
    }
}
