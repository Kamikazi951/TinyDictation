//! The settings window: seven rows, drawn like the pill. What a click does is decided in `main`.
use crate::{fetch, gfx::{AMBER, CREAM, Canvas, Colour, GREEN, INK, MINT, PAPER, RUST, Rect, Spring, see}, list::List, settings::{Settings, mod_names}};
use dictation_core::langs::{AUTO, LANGS};
use std::time::Instant;
use windows::{Win32::{Foundation::{HWND, RECT}, Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE, DwmSetWindowAttribute}, System::LibraryLoader::GetModuleHandleW, UI::{HiDpi::{AdjustWindowRectExForDpi, GetDpiForSystem, GetDpiForWindow}, WindowsAndMessaging::*}}, core::{PCWSTR, Result, w}};

const WIDTH: f32 = 460.0;
pub const HEIGHT: f32 = 572.0;
const SIDE: f32 = 24.0;
const TOP: f32 = 104.0;
const ROW: f32 = 58.0;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);
const STYLE_EX: WINDOW_EX_STYLE = WS_EX_NOREDIRECTIONBITMAP;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Row { Key, Mic, Language, Live, Copy, Theme, Startup }
pub const ROWS: [Row; 7] = [Row::Key, Row::Mic, Row::Language, Row::Live, Row::Copy, Row::Theme, Row::Startup];

/// Page, card, open list, hairlines, text, quiet text, hover, switched on, warning.
pub struct Look { page: Colour, card: Colour, pub list: Colour, pub line: Colour, pub text: Colour, pub quiet: Colour, pub hover: Colour, pub on: Colour, warn: Colour }
const DARK: Look = Look { page: [0.075, 0.075, 0.075, 1.0], card: INK, list: [0.137, 0.137, 0.137, 1.0], line: [0.933, 0.922, 0.89, 0.09], text: CREAM, quiet: [0.933, 0.922, 0.89, 0.6], hover: [0.933, 0.922, 0.89, 0.05], on: MINT, warn: AMBER };
const LIGHT: Look = Look { page: PAPER, card: [1.0, 1.0, 1.0, 1.0], list: [1.0, 1.0, 1.0, 1.0], line: [0.102, 0.102, 0.102, 0.1], text: INK, quiet: [0.102, 0.102, 0.102, 0.64], hover: [0.102, 0.102, 0.102, 0.04], on: GREEN, warn: RUST };

pub struct Panel { pub window: HWND, canvas: Canvas, light: bool, hover: Option<Row>, /// Where the mouse button went down.
    pub pressed: Option<Row>, pub focus: Row, pub ring: bool, /// The keys held while the user chooses new ones.
    pub choosing: Option<u32>, knobs: [Spring; 3], last: Instant, pub list: Option<List> }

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
            let mut p = Panel { window, canvas, light: s.light(), hover: None, pressed: None, focus: Row::Key, ring: false, choosing: None, knobs: [on(s.live), on(s.copy), on(startup)], last: Instant::now(), list: None };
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
    pub fn row(&self, r: Row) -> Rect { row(ROWS.iter().position(|x| *x == r).unwrap_or(0)) }
    /// What of the open list is there; see `List::at`.
    pub fn in_list(&self, x: i32, y: i32) -> Option<Option<usize>> {
        let (l, k) = (self.list.as_ref()?, 96.0 / self.canvas.dpi);
        l.at(self.row(l.row), HEIGHT, x as f32 * k, y as f32 * k)
    }

    /// Draws it all. True while something still moves. `trouble` is said under the shortcut.
    pub fn show(&mut self, s: &Settings, startup: bool, trouble: Option<&str>, smooth: bool) -> Result<bool> {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.05);
        self.last = now;
        if self.light != s.light() { self.light = !self.light; self.dress(); }
        for (k, on) in self.knobs.iter_mut().zip([s.live, s.copy, startup]) { let to = on as u8 as f32; if smooth { k.go(to, 26.0, 0.85, dt); } else { *k = Spring::at(to); } }
        let mut moving = fetch::busy();
        match self.list.as_mut().map(|l| l.go(dt, smooth)) { Some(None) => { self.list = None; moving = true; } Some(Some(m)) => moving |= m, None => {} }
        self.canvas.paint(self.look().page, |c| self.render(c, s, trouble))?;
        moving |= self.knobs.iter().zip([s.live, s.copy, startup]).any(|(k, on)| k.now != on as u8 as f32);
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
        let language = about_language(s);
        for (i, r) in ROWS.into_iter().enumerate() {
            let b = row(i);
            if self.hover == Some(r) { c.fill(b.grow(-4.0), 9.0, l.hover); }
            if i > 0 { c.line((b.x + 16.0, b.y), (b.x + b.w - 16.0, b.y), 1.0, l.line); }
            if self.ring && self.focus == r { c.edge(b.grow(-3.0), 10.0, 2.0, l.on); }
            let choosing = self.choosing.filter(|_| r == Row::Key);
            let (title, about) = match r {
                Row::Key => ("Shortcut", if choosing.is_some() { "Press the new keys. Esc keeps the old ones." } else { trouble.unwrap_or("Hold it, or tap once to start and once to end") }),
                Row::Mic => ("Microphone", "Open only while you dictate"),
                Row::Language => ("Language", language.as_str()),
                Row::Live => ("Live text", "Shows your words above the pill as you speak"),
                Row::Copy => ("Copy to clipboard", "Every text also stays ready for Ctrl+V"),
                Row::Theme => ("Theme", "For the pill, the text and this window"),
                Row::Startup => ("Start with Windows", "Waits quietly beside the clock"),
            };
            let (left, right, y) = (b.x + 16.0, b.x + b.w - 16.0, b.y + b.h / 2.0);
            c.say(title, 14.0, 500, left, y - 9.0, l.text)?;
            c.say(about, 12.0, 400, left, y + 9.5, if r == Row::Key && choosing.is_none() && trouble.is_some() || r == Row::Language && !fetch::missing(&s.lang).is_empty() { l.warn } else { l.quiet })?;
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
                    let open = if self.list.as_ref().is_some_and(|l| l.row == r && !l.closing) { -1.0 } else { 1.0 };
                    for side in [-4.0, 4.0] { c.line((right - 5.0 + side, y + 0.5 - 2.0 * open), (right - 5.0, y + 0.5 + 2.0 * open), 1.4, l.quiet); }
                }
                Row::Live | Row::Copy | Row::Startup => {
                    let k = self.knobs[match r { Row::Live => 0, Row::Copy => 1, _ => 2 }].now.clamp(-0.1, 1.1);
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
        if let Some(list) = &self.list { list.draw(c, l, self.row(list.row), HEIGHT)?; }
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

/// One line on what the language choice means now.
fn about_language(s: &Settings) -> String {
    if let Some((l, p)) = LANGS.iter().find_map(|l| Some((l, fetch::progress(l.code)?))) { return format!("Getting {}: {:.0}%", l.language(), p * 100.0); }
    if let Some(p) = fetch::progress(AUTO) { return format!("Getting ready: {:.0}%", p * 100.0); }
    if s.lang != AUTO { return if fetch::missing(&s.lang).is_empty() { "Works without internet" } else { "Needs one download: open this list" }.into(); }
    let here: Vec<_> = s.candidates().into_iter().filter(|l| fetch::path(l.model).is_some()).map(|l| l.language()).collect();
    if here.is_empty() || !fetch::missing(AUTO).is_empty() { return "Open this list and choose your languages".into(); }
    let more = if here.len() > 3 { format!(" and {} more", here.len() - 3) } else { String::new() };
    format!("Hears {}{more} by itself", here[..here.len().min(3)].join(", "))
}
