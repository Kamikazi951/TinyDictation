//! The pill that listens, and above it the live text. It never takes the keyboard, and the mouse goes through it, except over the pill.
use crate::gfx::{AMBER, CREAM, Canvas, Colour, GREEN, INK, MINT, PAPER, RUST, Rect, Spring, Text, see};
use std::time::{Duration, Instant};
use windows::{Win32::{Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM}, Graphics::{Direct2D::D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, Direct2D::Common::D2D_RECT_F, Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow}}, System::LibraryLoader::GetModuleHandleW, UI::{HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI}, WindowsAndMessaging::*}}, core::{Result, w}};

/// Sizes in units of 1/96 inch. The window is larger than what is drawn and otherwise empty.
const WIDTH: f32 = 500.0;
const HEIGHT: f32 = 172.0;
const ABOVE_TASKBAR: f32 = 6.0;
const PILL: f32 = 32.0;
/// From the bottom of the window to the middle of the pill.
const PILL_UP: f32 = 28.0;
const TEXT_WIDTH: f32 = 420.0;
const TEXT_SIZE: f32 = 14.0;
const LINES: u32 = 3;
const PAD: (f32, f32) = (16.0, 11.0);
const CARD_ROUND: f32 = 15.0;
/// The background lets a little of the screen through, and its outline is only a hint.
const SOLID: f32 = 0.91;
const OUTLINE: f32 = 0.2;
/// A new word needs this long to appear.
const APPEAR: f32 = 0.18;
const BARS: usize = 10;
/// Sent to the window given to `Overlay::new` when the pill is clicked; see `Overlay::under`.
pub const CLICKED: u32 = WM_APP + 10;

#[derive(Default, Clone, Copy, PartialEq, Debug)]
pub enum Mode {
    /// Going away, or gone.
    #[default] Closed,
    /// The microphone is not open yet.
    Opening,
    Listening,
    /// The last words are on their way.
    Working,
    /// The pill says `Scene::label`.
    Label,
}
#[derive(Default, Clone, PartialEq)]
pub struct Scene { pub mode: Mode, pub sure: String, pub unsure: String, pub label: String, pub warning: bool, pub level: f32, pub buttons: bool }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part { Cancel, Done, Rest }

/// The live text: its layout, and when each of its words came.
struct Words { text: Text, all: String, sure: usize, rtl: bool, born: Vec<(u32, u32, Instant)> }

pub struct Overlay { window: HWND, canvas: Canvas, words: Option<Words>, pill: [Spring; 2], card: [Spring; 2], scroll: Spring, shown: f32, card_shown: f32, buttons: f32, voice: f32, bars: [f32; BARS], label: String, began: Instant, last: Instant, visible: bool, clickable: bool, over: Option<Part>, pub light: bool }

/// Arabic, Hebrew and their relatives: the first letter with a direction decides for the whole text.
pub fn right_to_left(s: &str) -> bool {
    s.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff | 0x1e800..=0x1efff))
}

/// Loudness as people hear it: a quiet room is 0, a clear voice near 1.
pub fn loud(peak: f32) -> f32 { ((20.0 * peak.max(1e-5).log10() + 46.0) / 36.0).clamp(0.0, 1.0) }

/// Heights of the bars, 0 to 1, `t` seconds after the start. Without a voice a small wave runs through them; a voice lifts the middle most.
fn wave(t: f32, voice: f32, working: bool) -> [f32; BARS] {
    std::array::from_fn(|i| {
        let x = i as f32;
        let far = (x - (BARS as f32 - 1.0) / 2.0) / (BARS as f32 / 2.0);
        let round = if working { 0.8 } else { 1.7 };
        let at = (t % round) / round * (BARS as f32 + 3.0) - 2.0;
        let idle = (-(x - at).powi(2) / 2.2).exp() * if working { 0.5 } else { 0.42 };
        let dance = 0.62 + 0.38 * (t * (9.0 + 2.3 * (x * 1.7).sin()) + x * 2.4).sin();
        let speak = voice * (1.0 - 0.55 * far * far) * dance;
        idle * (1.0 - voice).max(0.0) + speak
    })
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

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: called by Windows with our own window; the owner is the window given at its creation.
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_LBUTTONUP => { let _ = PostMessageW(Some(HWND(GetWindowLongPtrW(h, GWLP_USERDATA) as _)), CLICKED, WPARAM(0), LPARAM(0)); }
            _ => return DefWindowProcW(h, msg, wp, lp),
        }
    }
    LRESULT(0)
}

impl Overlay {
    /// On the screen where `near` is, at the bottom in the middle.
    pub fn new(owner: HWND, near: HWND) -> Result<Overlay> {
        // SAFETY: plain calls with static names and our own window.
        unsafe {
            let me = GetModuleHandleW(None)?;
            let class = w!("TinyDictationCapsule");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_HAND)?, ..Default::default() });
            let window = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT, class, w!("TinyDictation"), WS_POPUP, 0, 0, 1, 1, None, None, Some(me.into()), None)?;
            SetWindowLongPtrW(window, GWLP_USERDATA, owner.0 as isize);
            let made = SetLayeredWindowAttributes(window, Default::default(), 255, LWA_ALPHA).and_then(|_| Canvas::new(window));
            let canvas = match made { Ok(c) => c, Err(e) => { let _ = DestroyWindow(window); return Err(e); } };
            let now = Instant::now();
            // From here on `Drop` closes the window.
            let mut o = Overlay { window, canvas, words: None, pill: [Spring::default(); 2], card: [Spring::default(); 2], scroll: Spring::default(), shown: 0.0, card_shown: 0.0, buttons: 0.0, voice: 0.0, bars: [0.0; BARS], label: String::new(), began: now, last: now, visible: false, clickable: false, over: None, light: false };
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
            SetWindowPos(self.window, Some(HWND_TOPMOST), (area.left + area.right - w) / 2, area.bottom - h - px(ABOVE_TASKBAR), w, h, SWP_NOACTIVATE)?;
        }
        (self.pill, self.words) = ([Spring::at(34.0), Spring::at(8.0)], None);
        (self.shown, self.card_shown, self.buttons, self.voice, self.bars, self.over) = (0.0, 0.0, 0.0, 0.0, [0.0; BARS], None);
        (self.began, self.last) = (Instant::now(), Instant::now());
        Ok(())
    }

    fn read(&mut self, s: &Scene, now: Instant) -> Result<()> {
        let all = format!("{}{}", s.sure, s.unsure);
        if all.trim().is_empty() || self.words.as_ref().is_some_and(|w| w.all == all && w.sure == s.sure.len()) { return Ok(()); }
        let rtl = right_to_left(&all);
        let text = self.canvas.text(&all, TEXT_SIZE, 400, TEXT_WIDTH, rtl)?;
        if !s.unsure.is_empty() {
            let from = s.sure.encode_utf16().count() as u32;
            self.canvas.tint(&text, from, s.unsure.encode_utf16().count() as u32, see(self.pen(), 0.62))?;
        }
        let born = self.words.as_ref().map_or_else(|| ages(&all, "", &[], now), |w| ages(&all, &w.all, &w.born, now));
        self.words = Some(Words { text, all, sure: s.sure.len(), rtl, born });
        Ok(())
    }

    /// Moves everything a step and draws it. `smooth` is off for people who told Windows to show no animations. False once it is gone.
    pub fn show(&mut self, s: &Scene, smooth: bool) -> Result<bool> {
        let now = Instant::now();
        let before = std::mem::replace(&mut self.last, now);
        let dt = now.duration_since(before).as_secs_f32().min(0.1);
        let open = s.mode != Mode::Closed;
        if !open && !self.visible { return Ok(false); }
        if s.mode == Mode::Label { self.label = if s.label.chars().count() > 60 { s.label.chars().take(59).chain(['…']).collect() } else { s.label.clone() }; }
        if open && s.sure.is_empty() && s.unsure.is_empty() { if self.card_shown <= 0.0 { self.words = None; } } else if open { self.read(s, now)?; }
        let label = if s.mode == Mode::Label { Some(self.canvas.text(&self.label, 13.0, 500, 10_000.0, false)?) } else { None };

        // Where everything should be.
        let near = |v: &mut f32, to: f32, time: f32| *v = if smooth { let n = *v + (to - *v) * (1.0 - (-dt / time).exp()); if (to - n).abs() < 0.004 { to } else { n } } else { to };
        near(&mut self.shown, open as u8 as f32, if open { 0.045 } else { 0.05 });
        let has_text = open && !(s.sure.trim().is_empty() && s.unsure.trim().is_empty());
        let hears = matches!(s.mode, Mode::Opening | Mode::Listening);
        let buttons = hears && (s.buttons || self.over.is_some());
        near(&mut self.buttons, buttons as u8 as f32, 0.06);
        let level = if s.mode == Mode::Listening { loud(s.level) } else { 0.0 };
        let quick = if level > self.voice { 0.03 } else { 0.14 };
        near(&mut self.voice, level, quick);
        let size = match (s.mode, &label) {
            (Mode::Closed, _) => [30.0, 8.0],
            (_, Some(t)) => [t.w + 44.0, PILL],
            _ => [if buttons { 122.0 } else { 70.0 }, PILL],
        };
        let go = |v: &mut Spring, to: f32, pull: f32, damp: f32| if smooth { v.go(to, pull, damp, dt) } else { *v = Spring::at(to) };
        for (v, to) in self.pill.iter_mut().zip(size) { go(v, to, 24.0, 0.78); }
        if let Some(w) = &self.words {
            let line = w.text.h / w.text.lines as f32;
            let seen = line * w.text.lines.min(LINES) as f32;
            let want = [w.text.w + PAD.0 * 2.0, seen + PAD.1 * 2.0];
            if self.card_shown == 0.0 && has_text {
                self.card = [Spring::at(want[0] * 0.9), Spring::at(want[1])]; self.scroll = Spring::at(w.text.h - seen);
            }
            for (v, to) in self.card.iter_mut().zip(want) { go(v, to, 20.0, 1.0); }
            go(&mut self.scroll, w.text.h - seen, 20.0, 1.0);
        }
        near(&mut self.card_shown, has_text as u8 as f32, 0.06);
        let t = now.duration_since(self.began).as_secs_f32();
        let heights = if smooth { wave(t, self.voice, s.mode == Mode::Working) } else { [self.voice * 0.7; BARS] };
        for (b, to) in self.bars.iter_mut().zip(heights) { near(b, to, 0.025); }

        self.canvas.paint([0.0; 4], |c| self.render(c, s, label.as_ref(), (before, now), smooth))?;
        if open && !self.visible { self.visible = true; unsafe { let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE); } }
        if !open && self.shown <= 0.0 { self.hide(); }
        Ok(self.visible)
    }

    fn render(&self, c: &Canvas, s: &Scene, label: Option<&Text>, (before, now): (Instant, Instant), smooth: bool) -> Result<()> {
        let a = self.shown;
        let (pen, paper) = (self.pen(), if self.light { PAPER } else { INK });
        let (x, y) = (WIDTH / 2.0, HEIGHT - PILL_UP);
        let pill = Rect::middle(x, y, self.pill[0].now, self.pill[1].now);
        c.shade(pill, PILL / 2.0, a * 0.6);
        c.fill(pill, PILL / 2.0, see(paper, SOLID * a));
        c.edge(pill, PILL / 2.0, 1.0, see(pen, OUTLINE * a));
        // SAFETY: the clip ends below, and nothing in between leaves early.
        unsafe { c.context.PushAxisAlignedClip(&D2D_RECT_F { left: pill.x + 2.0, top: pill.y + 2.0, right: pill.x + pill.w - 2.0, bottom: pill.y + pill.h - 2.0 }, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE); }
        if let Some(t) = label {
            let left = x - (t.w + 14.0) / 2.0;
            c.fill(Rect::middle(left + 3.0, y, 6.0, 6.0), 3.0, see(match (s.warning, self.light) { (true, false) => AMBER, (true, true) => RUST, (false, false) => MINT, (false, true) => GREEN }, a));
            c.draw(t, left + 14.0, y - t.h / 2.0 - 0.5, see(pen, a));
        } else {
            let quiet = match s.mode { Mode::Opening => 0.45, Mode::Closed => 0.0, Mode::Working if !smooth => 0.45, _ => 1.0 };
            for (i, h) in self.bars.iter().enumerate() {
                let at = x + (i as f32 - (BARS as f32 - 1.0) / 2.0) * 4.6;
                c.fill(Rect::middle(at, y, 2.4, 3.0 + 16.0 * h), 1.2, see(pen, a * quiet));
            }
            let b = a * self.buttons;
            if b > 0.01 {
                let (no, yes) = (self.button(Part::Cancel), self.button(Part::Done));
                let (nx, ny, yx) = (no.x + no.w / 2.0, y, yes.x + yes.w / 2.0);
                c.fill(no, 11.0, see(pen, b * if self.over == Some(Part::Cancel) { 0.34 } else { 0.18 }));
                for d in [-1.0, 1.0] { c.line((nx - 3.2, ny - 3.2 * d), (nx + 3.2, ny + 3.2 * d), 1.6, see(pen, b)); }
                c.fill(yes, 11.0, see(pen, b * if self.over == Some(Part::Done) { 1.0 } else { 0.88 }));
                c.line((yx - 4.0, ny + 0.2), (yx - 1.2, ny + 3.0), 1.7, see(paper, b));
                c.line((yx - 1.2, ny + 3.0), (yx + 4.2, ny - 2.9), 1.7, see(paper, b));
            }
        }
        unsafe { c.context.PopAxisAlignedClip(); }

        let (Some(w), k) = (&self.words, self.card_shown * a) else { return Ok(()) };
        if k <= 0.01 { return Ok(()); }
        let card = self.card_at();
        c.shade(card, CARD_ROUND, k * 0.6);
        c.fill(card, CARD_ROUND, see(paper, SOLID * k));
        c.edge(card, CARD_ROUND, 1.0, see(pen, OUTLINE * k));
        let unsure = w.all[..w.sure].encode_utf16().count() as u32;
        for &(from, len, born) in &w.born {
            let age = |at: Instant| if smooth { (at.saturating_duration_since(born).as_secs_f32() / APPEAR).min(1.0) } else { 1.0 };
            // Until a frame has shown it in full, and all of them while the card itself fades.
            let (last, age) = (age(before), age(now));
            if last < 1.0 || k < 1.0 { c.tint(&w.text, from, len, see(pen, k * age * if from >= unsure { 0.62 } else { 1.0 }))?; }
        }
        let inner = D2D_RECT_F { left: card.x + 6.0, top: card.y + PAD.1 - 1.0, right: card.x + card.w - 6.0, bottom: card.y + card.h - PAD.1 + 1.0 };
        let left = if w.rtl { card.x + card.w - PAD.0 - TEXT_WIDTH } else { card.x + PAD.0 };
        unsafe { c.context.PushAxisAlignedClip(&inner, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE); }
        c.draw(&w.text, left, card.y + PAD.1 - self.scroll.now, see(pen, k));
        unsafe { c.context.PopAxisAlignedClip(); }
        Ok(())
    }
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
    /// Looks where the mouse is. Over the pill the window takes clicks, if `clicks` have a use now; elsewhere it never does.
    pub fn follow_mouse(&mut self, clicks: bool) {
        if !clicks { self.over = None; return self.set_clickable(false); }
        let (mut p, mut r) = (POINT::default(), Default::default());
        // SAFETY: both calls write into locals.
        unsafe { let _ = GetCursorPos(&mut p); let _ = GetWindowRect(self.window, &mut r); }
        let k = 96.0 / self.canvas.dpi;
        let (x, y) = ((p.x - r.left) as f32 * k, (p.y - r.top) as f32 * k);
        let on = Rect::middle(WIDTH / 2.0, HEIGHT - PILL_UP, self.pill[0].now, self.pill[1].now).has(x, y);
        self.over = on.then(|| [Part::Cancel, Part::Done].into_iter().find(|b| self.buttons > 0.5 && self.button(*b).grow(3.0).has(x, y)).unwrap_or(Part::Rest));
        self.set_clickable(on);
    }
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
    /// Shows every state of the pill for a second, to look at: cargo test --release look -- --ignored
    #[test]
    #[ignore]
    fn look() {
        let scene = |mode, sure: &str, unsure: &str, label: &str, buttons| Scene { mode, sure: sure.into(), unsure: unsure.into(), label: label.into(), warning: !label.is_empty(), level: 0.0, buttons };
        let scenes = [
            (0.0, scene(Mode::Opening, "", "", "", false)), (0.0, scene(Mode::Listening, "", "", "", false)), (0.12, scene(Mode::Listening, "", "سلام", "", false)),
            (0.2, scene(Mode::Listening, "سلام، بغيت", " نصاوب", "", false)), (0.3, scene(Mode::Listening, "سلام، بغيت نصاوب واحد commit فـ GitHub ومن بعد نشوف واش الكود خدام مزيان،", " وإلا ما خدمش نعاودو", "", true)),
            (0.1, scene(Mode::Listening, "سلام، بغيت نصاوب واحد commit فـ GitHub ومن بعد نشوف واش الكود خدام مزيان، وإلا ما خدمش نعاودو نشوفوه مرة أخرى حتى يتصلح كلشي، ومن بعد غادي نصيفطو النسخة الجديدة للناس اللي", " كيتسناوها", "", true)),
            (0.0, scene(Mode::Working, "Open the pull request and check the tests.", "", "", false)), (0.0, scene(Mode::Label, "Open the pull request and check the tests.", "", "Click to copy", false)), (0.0, scene(Mode::Label, "", "", "I heard nothing", false)), (0.0, scene(Mode::Closed, "", "", "", false)),
        ];
        let mut o = Overlay::new(HWND::default(), HWND::default()).unwrap();
        o.light = std::env::var_os("LIGHT").is_some();
        for (level, mut s) in scenes {
            let t = Instant::now();
            while t.elapsed() < Duration::from_secs(1) { s.level = level * (0.6 + 0.4 * (t.elapsed().as_secs_f32() * 14.0).sin()); o.show(&s, true).unwrap(); std::thread::sleep(Duration::from_millis(15)); }
        }
        assert!(!o.visible);
    }
    #[test]
    fn bars_stay_inside_the_pill_and_a_voice_shows() {
        for i in 0..200 { for v in [0.0, 0.5, 1.0] { for h in wave(i as f32 * 0.05, v, false) { assert!((0.0..=1.05).contains(&h), "{h}"); } } }
        let sum = |v| (0..100).flat_map(|i| wave(i as f32 * 0.05, v, false)).sum::<f32>();
        assert!(sum(0.9) > sum(0.0) * 3.0);
        assert!(loud(0.002) < 0.05 && loud(0.3) > 0.9);
    }
}
