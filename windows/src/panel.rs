//! The settings window: six rows, drawn like the pill. What a click does is decided in `main`.
use crate::{gfx::{AMBER, CREAM, Canvas, Colour, GREEN, INK, MINT, PAPER, RUST, Rect, Spring, see}, settings::{Settings, mod_names}};
use std::time::Instant;
use windows::{Win32::{Foundation::{HWND, RECT}, Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute}, System::LibraryLoader::GetModuleHandleW, UI::{HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow}, WindowsAndMessaging::*}}, core::{HSTRING, PCWSTR, Result, w}};

const WIDTH: f32 = 460.0;
const HEIGHT: f32 = 514.0;
const SIDE: f32 = 24.0;
const TOP: f32 = 104.0;
const ROW: f32 = 58.0;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);
const STYLE_EX: WINDOW_EX_STYLE = WS_EX_NOREDIRECTIONBITMAP;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Row { Key, Mic, Language, Live, Theme, Startup }
pub const ROWS: [Row; 6] = [Row::Key, Row::Mic, Row::Language, Row::Live, Row::Theme, Row::Startup];

/// Page, card, hairlines, text, quiet text, hover, switched on, warning.
struct Look { page: Colour, card: Colour, line: Colour, text: Colour, quiet: Colour, hover: Colour, on: Colour, warn: Colour }
const DARK: Look = Look { page: [0.075, 0.075, 0.075, 1.0], card: INK, line: [0.933, 0.922, 0.89, 0.09], text: CREAM, quiet: [0.933, 0.922, 0.89, 0.6], hover: [0.933, 0.922, 0.89, 0.05], on: MINT, warn: AMBER };
const LIGHT: Look = Look { page: PAPER, card: [1.0, 1.0, 1.0, 1.0], line: [0.102, 0.102, 0.102, 0.1], text: INK, quiet: [0.102, 0.102, 0.102, 0.64], hover: [0.102, 0.102, 0.102, 0.04], on: GREEN, warn: RUST };

pub struct Panel { pub window: HWND, canvas: Canvas, light: bool, hover: Option<Row>, /// Where the mouse button went down.
    pub pressed: Option<Row>, pub focus: Row, pub ring: bool, /// The keys held while the user chooses new ones.
    pub choosing: Option<u32>, knobs: [Spring; 2], last: Instant }

fn row(i: usize) -> Rect { Rect { x: SIDE, y: TOP + i as f32 * ROW, w: WIDTH - SIDE * 2.0, h: ROW } }

impl Panel {
    pub fn new(class: PCWSTR, s: &Settings, startup: bool) -> Result<Panel> {
        // SAFETY: plain calls with our own window and locals.
        unsafe {
            let size = |dpi: u32| -> Result<(i32, i32)> {
                let mut r = RECT { right: WIDTH as i32 * dpi as i32 / 96, bottom: HEIGHT as i32 * dpi as i32 / 96, ..Default::default() };
                AdjustWindowRectExForDpi(&mut r, STYLE, false, STYLE_EX, dpi)?;
                Ok((r.right - r.left, r.bottom - r.top))
            };
            let dpi = GetDpiForSystem();
            let (w, h) = size(dpi)?;
            let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - w) / 2, (GetSystemMetrics(SM_CYSCREEN) - h) / 2);
            let window = CreateWindowExW(STYLE_EX, class, w!("TinyDictation settings"), STYLE, x, y, w, h, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
            let canvas = match Canvas::new(window) { Ok(c) => c, Err(e) => { let _ = DestroyWindow(window); return Err(e); } };
            // The system's scale is the one from when we started; the screen's may be another by now.
            let real = GetDpiForWindow(window);
            if real != dpi && let Ok((w, h)) = size(real) { let _ = SetWindowPos(window, None, (GetSystemMetrics(SM_CXSCREEN) - w) / 2, (GetSystemMetrics(SM_CYSCREEN) - h) / 2, w, h, SWP_NOZORDER | SWP_NOACTIVATE); }
            let on = |b: bool| Spring::at(b as u8 as f32);
            let mut p = Panel { window, canvas, light: s.light(), hover: None, pressed: None, focus: Row::Key, ring: false, choosing: None, knobs: [on(s.live), on(startup)], last: Instant::now() };
            p.fit()?;
            p.dress();
            Ok(p)
        }
    }
    fn look(&self) -> &'static Look { if self.light { &LIGHT } else { &DARK } }
    /// The title bar in the colour of the page.
    fn dress(&self) {
        let [r, g, b, _] = self.look().page.map(|v| (v * 255.0).round() as u32);
        let (dark, bar) = (!self.light as u32, r | g << 8 | b << 16);
        // SAFETY: both values are 4 bytes. Windows 10 does not know the second one, which is fine.
        unsafe { let _ = DwmSetWindowAttribute(self.window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4); let _ = DwmSetWindowAttribute(self.window, DWMWA_CAPTION_COLOR, (&raw const bar).cast(), 4); }
    }
    /// After the window or its screen changed size.
    pub fn fit(&mut self) -> Result<()> {
        let mut r = RECT::default();
        let dpi = unsafe { let _ = GetClientRect(self.window, &mut r); GetDpiForWindow(self.window) };
        if r.right == 0 { return Ok(()); } // minimised
        self.canvas.resize(r.right, r.bottom, dpi as f32)
    }
    pub fn at(&self, x: i32, y: i32) -> Option<Row> {
        let k = 96.0 / self.canvas.dpi;
        (0..ROWS.len()).find(|i| row(*i).has(x as f32 * k, y as f32 * k)).map(|i| ROWS[i])
    }
    /// True when that changes the picture.
    pub fn hover(&mut self, r: Option<Row>) -> bool { std::mem::replace(&mut self.hover, r) != r }
    pub fn step(&mut self, by: i32) { let i = ROWS.iter().position(|r| *r == self.focus).unwrap_or(0) as i32; self.focus = ROWS[(i + by).rem_euclid(ROWS.len() as i32) as usize]; self.ring = true; }
    /// Where a menu of this row opens, on the screen: its top right corner.
    pub fn menu_place(&self, r: Row) -> (i32, i32) {
        let b = row(ROWS.iter().position(|x| *x == r).unwrap_or(0));
        let mut p = windows::Win32::Foundation::POINT { x: self.canvas.px(b.x + b.w - 8.0), y: self.canvas.px(b.y + b.h - 8.0) };
        unsafe { let _ = windows::Win32::Graphics::Gdi::ClientToScreen(self.window, &mut p); }
        (p.x, p.y)
    }

    /// Draws it all. True while a switch still moves. `trouble` is said under the shortcut.
    pub fn show(&mut self, s: &Settings, startup: bool, trouble: Option<&str>, smooth: bool) -> Result<bool> {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.05);
        self.last = now;
        if self.light != s.light() { self.light = !self.light; self.dress(); }
        for (k, on) in self.knobs.iter_mut().zip([s.live, startup]) { let to = on as u8 as f32; if smooth { k.go(to, 26.0, 0.85, dt); } else { *k = Spring::at(to); } }
        self.canvas.paint(self.look().page, |c| self.render(c, s, trouble))?;
        let moving = self.knobs.iter().zip([s.live, startup]).any(|(k, on)| k.now != on as u8 as f32);
        Ok(moving)
    }
    fn render(&self, c: &Canvas, s: &Settings, trouble: Option<&str>) -> Result<()> {
        let l = self.look();
        c.say("TinyDictation", 22.0, 600, SIDE, 36.0, l.text)?;
        let mut x = SIDE + c.say("Hold", 14.0, 400, SIDE, 71.0, l.quiet)? + 7.0;
        for k in s.keys() { x += self.cap(c, &k, x, 71.0)? + 4.0; }
        c.say("speak, and let go.", 14.0, 400, x + 3.0, 71.0, l.quiet)?;

        let all = Rect { h: ROW * ROWS.len() as f32, ..row(0) };
        c.fill(all, 12.0, l.card);
        for (i, r) in ROWS.into_iter().enumerate() {
            let b = row(i);
            if self.hover == Some(r) { c.fill(b.grow(-4.0), 9.0, l.hover); }
            if i > 0 { c.line((b.x + 16.0, b.y), (b.x + b.w - 16.0, b.y), 1.0, l.line); }
            if self.ring && self.focus == r { c.edge(b.grow(-3.0), 10.0, 2.0, l.on); }
            let choosing = self.choosing.filter(|_| r == Row::Key);
            let (title, about) = match r {
                Row::Key => ("Shortcut", if choosing.is_some() { "Press the new keys. Esc keeps the old ones." } else { trouble.unwrap_or("Hold it, or tap once to start and once to end") }),
                Row::Mic => ("Microphone", "Open only while you dictate"),
                Row::Language => ("Language", "More languages are coming"),
                Row::Live => ("Live text", "Shows your words above the pill as you speak"),
                Row::Theme => ("Theme", "For the pill, the text and this window"),
                Row::Startup => ("Start with Windows", "Waits quietly beside the clock"),
            };
            let (left, right, y) = (b.x + 16.0, b.x + b.w - 16.0, b.y + b.h / 2.0);
            c.say(title, 14.0, 500, left, y - 9.0, l.text)?;
            c.say(about, 12.0, 400, left, y + 9.5, if r == Row::Key && choosing.is_none() && trouble.is_some() { l.warn } else { l.quiet })?;
            match r {
                Row::Key => {
                    let keys = match choosing { Some(0) => vec!["…".into()], Some(m) => mod_names(m).chain(["…".into()]).collect(), None => s.keys() };
                    let mut x = right;
                    for k in keys.iter().rev() { x -= c.text(k, 12.0, 500, 1000.0, false)?.w + 14.0; self.cap(c, k, x, y)?; x -= 4.0; }
                }
                Row::Mic | Row::Language | Row::Theme => {
                    let name = if r == Row::Language { s.language() } else if r == Row::Theme { s.theme_name() } else if s.mic.is_empty() { "Windows default" } else { &s.mic_name };
                    let name: String = if name.chars().count() > 26 { name.chars().take(25).chain(['…']).collect() } else { name.into() };
                    let t = c.text(&name, 13.0, 400, 1000.0, false)?;
                    c.draw(&t, right - 18.0 - t.w, y - t.h / 2.0, l.text);
                    c.line((right - 9.0, y - 1.5), (right - 5.0, y + 2.5), 1.4, l.quiet);
                    c.line((right - 5.0, y + 2.5), (right - 1.0, y - 1.5), 1.4, l.quiet);
                }
                Row::Live | Row::Startup => {
                    let k = self.knobs[(r == Row::Startup) as usize].now.clamp(-0.1, 1.1);
                    let track = Rect::middle(right - 19.0, y, 38.0, 22.0);
                    c.fill(track, 11.0, see(l.quiet, 0.45 * (1.0 - k).clamp(0.0, 1.0)));
                    c.fill(track, 11.0, see(l.on, k.clamp(0.0, 1.0)));
                    c.fill(Rect::middle(track.x + 11.0 + 16.0 * k, y, 16.0, 16.0), 8.0, if self.light || k < 0.5 { [1.0; 4] } else { INK });
                }
            }
        }
        c.edge(all, 12.0, 1.0, l.line);
        c.say("Your voice never leaves this PC.", 12.0, 400, SIDE, HEIGHT - 30.0, l.quiet)?;
        let v = c.text(concat!("Version ", env!("CARGO_PKG_VERSION")), 12.0, 400, 1000.0, false)?;
        c.draw(&v, WIDTH - SIDE - v.w, HEIGHT - 30.0 - v.h / 2.0, l.quiet);
        Ok(())
    }
    /// A key as it looks on a keyboard. Gives back its width.
    fn cap(&self, c: &Canvas, name: &str, x: f32, y: f32) -> Result<f32> {
        let l = self.look();
        let t = c.text(name, 12.0, 500, 1000.0, false)?;
        let r = Rect { x, y: y - 11.0, w: t.w + 14.0, h: 22.0 };
        c.fill(r, 6.0, l.hover);
        c.edge(r, 6.0, 1.0, see(l.text, 0.25));
        c.draw(&t, x + 7.0, y - t.h / 2.0, l.text);
        Ok(r.w)
    }
}
impl Drop for Panel { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.window); } } }

/// A menu of choices with the current one checked. Gives back which was chosen. Waits, so no borrow of the app may be held.
pub fn choose(owner: HWND, (x, y): (i32, i32), names: &[String], now: usize) -> Option<usize> {
    // SAFETY: plain calls with our own menu.
    unsafe {
        let m = CreatePopupMenu().ok()?;
        for (i, n) in names.iter().enumerate() { let _ = AppendMenuW(m, if i == now { MF_STRING | MF_CHECKED } else { MF_STRING }, i + 1, &HSTRING::from(n.replace('&', "&&"))); }
        let picked = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTALIGN, x, y, None, owner, None).0 as usize;
        let _ = DestroyMenu(m);
        picked.checked_sub(1)
    }
}
