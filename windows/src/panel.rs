//! The settings window: eight rows, drawn like the pill. Before there is a language it asks for one and shows the download. What a click does is decided in `main`.
use crate::{fetch, gfx::{AMBER, CREAM, Canvas, Colour, GREEN, INK, MINT, PAPER, RUST, Rect, Spring, mix, see}, list::List, settings::{Settings, mod_names}, update, words::{self, fill, t}};
use dictation_core::langs::{self, AUTO, LANGS};
use std::{borrow::Cow, time::{Duration, Instant}};
use windows::{Win32::{Foundation::{HWND, RECT}, Graphics::Dwm::{DWMWA_USE_IMMERSIVE_DARK_MODE, DwmExtendFrameIntoClientArea, DwmSetWindowAttribute}, System::LibraryLoader::GetModuleHandleW, UI::{Controls::MARGINS, HiDpi::{GetDpiForSystem, GetDpiForWindow}, WindowsAndMessaging::*}}, core::{PCWSTR, Result, w}};

const WIDTH: f32 = 460.0;
pub const HEIGHT: f32 = 598.0;
const SIDE: f32 = 24.0;
const TOP: f32 = 104.0;
const ROW: f32 = 54.0;
const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);
const STYLE_EX: WINDOW_EX_STYLE = WS_EX_NOREDIRECTIONBITMAP;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Row { Key, Mic, Language, Live, Copy, Theme, Display, Startup, /// The button that begins the first download.
    Get, /// Our own buttons of the window.
    Close, Minimise, /// Gets the newer version, if there is one.
    Update }
pub const ROWS: [Row; 8] = [Row::Key, Row::Mic, Row::Language, Row::Live, Row::Copy, Row::Theme, Row::Display, Row::Startup];

/// What the window shows while there is no language: a choice, its download, and then the way to the settings.
pub struct First { pub code: String, pub trouble: Option<String>, pub done: Option<Instant>, born: Instant, /// How far the button has become a bar, how much of that is full, the tick, and the way out.
    load: Spring, full: Spring, tick: Spring, gone: Spring }
impl First {
    pub fn new(code: String) -> First { let s = Spring::at(0.0); First { code, trouble: None, done: None, born: Instant::now(), load: s, full: s, tick: s, gone: s } }
    fn go(&mut self, dt: f32, smooth: bool) {
        let on = |b: bool| b as u8 as f32;
        let ready = self.done.is_some();
        // It stays full while the last file is unpacked, and never goes back.
        let full = if ready { 1.0 } else { fetch::progress(&self.code).unwrap_or(0.0) };
        let tick = ready && self.full.now > 0.97;
        let leave = self.done.is_some_and(|d| d.elapsed() > STAY);
        for (v, to, pull) in [(&mut self.load, on(ready || fetch::progress(&self.code).is_some()), 15.0), (&mut self.full, full, 9.0), (&mut self.tick, on(tick), 14.0), (&mut self.gone, on(leave), 11.0)] {
            if smooth { v.go(to, pull, 1.0, dt); } else { *v = Spring::at(to); }
        }
    }
}
/// The most room for what is chosen in a row.
const CHOSEN: f32 = 170.0;
/// How long "Ready" stays.
const STAY: Duration = Duration::from_millis(2600);
/// The window has no title bar of Windows: this high a strip at the top moves it.
const STRIP: f32 = 52.0;
const CLOSE: Rect = Rect { x: WIDTH - 10.0 - 26.0, y: 10.0, w: 26.0, h: 26.0 };
const MINIMISE: Rect = Rect { x: CLOSE.x - 32.0, ..CLOSE };
const CHOICE: Rect = Rect { x: SIDE, y: 330.0, w: WIDTH - SIDE * 2.0, h: 58.0 };
const UPDATE: Rect = Rect { x: WIDTH - SIDE - 150.0, y: HEIGHT - 30.0 - 14.0, w: 150.0, h: 28.0 };
const BUTTON: Rect = Rect { x: SIDE, y: 404.0, w: WIDTH - SIDE * 2.0, h: 46.0 };

/// Page, card, open list, hairlines, text, quiet text, hover, switched on, warning.
pub struct Look { page: Colour, card: Colour, pub list: Colour, pub line: Colour, pub text: Colour, pub quiet: Colour, pub hover: Colour, pub on: Colour, warn: Colour }
const DARK: Look = Look { page: [0.075, 0.075, 0.075, 1.0], card: INK, list: [0.137, 0.137, 0.137, 1.0], line: [0.933, 0.922, 0.89, 0.09], text: CREAM, quiet: [0.933, 0.922, 0.89, 0.6], hover: [0.933, 0.922, 0.89, 0.05], on: MINT, warn: AMBER };
const LIGHT: Look = Look { page: PAPER, card: [1.0, 1.0, 1.0, 1.0], list: [1.0, 1.0, 1.0, 1.0], line: [0.102, 0.102, 0.102, 0.1], text: INK, quiet: [0.102, 0.102, 0.102, 0.64], hover: [0.102, 0.102, 0.102, 0.04], on: GREEN, warn: RUST };

pub struct Panel { pub window: HWND, canvas: Canvas, light: bool, hover: Option<Row>, /// Where the mouse button went down.
    pub pressed: Option<Row>, pub focus: Row, pub ring: bool, /// The keys held while the user chooses new ones.
    pub choosing: Option<u32>, knobs: [Spring; 3], last: Instant, pub list: Option<List>, pub first: Option<First> }

fn row(i: usize) -> Rect { Rect { x: SIDE, y: TOP + i as f32 * ROW, w: WIDTH - SIDE * 2.0, h: ROW } }

impl Panel {
    pub fn new(class: PCWSTR, s: &Settings, startup: bool, first: Option<First>) -> Result<Panel> {
        // SAFETY: plain calls with our own window and locals.
        unsafe {
            let size = |dpi: u32| (WIDTH as i32 * dpi as i32 / 96, HEIGHT as i32 * dpi as i32 / 96);
            let dpi = GetDpiForSystem();
            let (w, h) = size(dpi);
            let (x, y) = ((GetSystemMetrics(SM_CXSCREEN) - w) / 2, (GetSystemMetrics(SM_CYSCREEN) - h) / 2);
            let window = CreateWindowExW(STYLE_EX, class, w!("TinyDictation"), STYLE, x, y, w, h, None, None, Some(GetModuleHandleW(None)?.into()), None)?;
            let canvas = match Canvas::new(window) { Ok(c) => c, Err(e) => { let _ = DestroyWindow(window); return Err(e); } };
            // The system's scale is the one from when we started; the screen's may be another by now.
            let real = GetDpiForWindow(window);
            if real != dpi { let (w, h) = size(real); let _ = SetWindowPos(window, None, (GetSystemMetrics(SM_CXSCREEN) - w) / 2, (GetSystemMetrics(SM_CYSCREEN) - h) / 2, w, h, SWP_NOZORDER | SWP_NOACTIVATE); }
            let on = |b: bool| Spring::at(b as u8 as f32);
            let mut p = Panel { window, canvas, light: s.light(), hover: None, pressed: None, focus: if first.is_some() { Row::Get } else { Row::Key }, ring: false, choosing: None, knobs: [on(s.live), on(s.copy), on(startup)], last: Instant::now(), list: None, first };
            p.fit()?;
            p.dress();
            Ok(p)
        }
    }
    /// Only the pill of the first page breathes, which needs few pictures.
    pub fn calm(&self) -> bool { self.list.is_none() && self.first.as_ref().is_some_and(|f| f.load.now == 0.0 && fetch::progress(&f.code).is_none()) }
    fn look(&self) -> &'static Look { if self.light { &LIGHT } else { &DARK } }
    /// The thin edge that Windows draws, for our theme. The one pixel of frame keeps the shadow on Windows 10.
    fn dress(&self) {
        let dark = !self.light as u32;
        // SAFETY: the value is 4 bytes, as said.
        unsafe { let _ = DwmSetWindowAttribute(self.window, DWMWA_USE_IMMERSIVE_DARK_MODE, (&raw const dark).cast(), 4); let _ = DwmExtendFrameIntoClientArea(self.window, &MARGINS { cyBottomHeight: 1, ..Default::default() }); }
    }
    /// A point of the window in our units, as if the window were not mirrored.
    fn point(&self, x: i32, y: i32) -> (f32, f32) { let k = 96.0 / self.canvas.dpi; (if words::rtl() { WIDTH - x as f32 * k } else { x as f32 * k }, y as f32 * k) }
    /// True where the mouse takes hold of the window to move it.
    pub fn grip(&self, x: i32, y: i32) -> bool { self.list.is_none() && (y as f32) < STRIP * self.canvas.dpi / 96.0 && self.at(x, y).is_none() }
    pub fn minimised(&self) -> bool { unsafe { IsIconic(self.window) }.as_bool() }
    /// After the window or its screen changed size.
    pub fn fit(&mut self) -> Result<()> {
        let mut r = RECT::default();
        let dpi = unsafe { let _ = GetClientRect(self.window, &mut r); GetDpiForWindow(self.window) };
        if r.right == 0 || self.minimised() { return Ok(()); }
        self.canvas.resize(r.right, r.bottom, dpi as f32)
    }
    pub fn at(&self, x: i32, y: i32) -> Option<Row> {
        let (x, y) = self.point(x, y);
        self.rows().iter().copied().chain([Row::Close, Row::Minimise]).find(|r| self.row(*r).has(x, y))
    }
    /// True when that changes the picture.
    pub fn hover(&mut self, r: Option<Row>) -> bool { std::mem::replace(&mut self.hover, r) != r }
    pub fn step(&mut self, by: i32) { let all = self.rows(); let i = all.iter().position(|r| *r == self.focus).unwrap_or(0) as i32; if let Some(r) = all.get((i + by).rem_euclid(all.len().max(1) as i32) as usize) { (self.focus, self.ring) = (*r, true); } }
    /// What can be clicked now.
    pub fn rows(&self) -> &'static [Row] {
        match &self.first {
            None if update::found().is_some() => &[Row::Key, Row::Mic, Row::Language, Row::Live, Row::Copy, Row::Theme, Row::Display, Row::Startup, Row::Update],
            None => &ROWS,
            Some(f) if f.done.is_some() || fetch::progress(&f.code).is_some() => &[],
            Some(_) => &[Row::Language, Row::Get],
        }
    }
    /// The settings as the open list should show them: with the language that is only chosen so far.
    pub fn seen<'a>(&self, s: &'a Settings) -> Cow<'a, Settings> { match &self.first { Some(f) => Cow::Owned(Settings { lang: f.code.clone(), ..s.clone() }), None => Cow::Borrowed(s) } }
    pub fn row(&self, r: Row) -> Rect { match r { Row::Get => return BUTTON, Row::Close => return CLOSE, Row::Minimise => return MINIMISE, Row::Update => return UPDATE, _ => {} } if self.first.is_some() { return CHOICE; } row(ROWS.iter().position(|x| *x == r).unwrap_or(0)) }
    /// What of the open list is there; see `List::at`.
    pub fn in_list(&self, x: i32, y: i32) -> Option<Option<usize>> {
        let (l, (x, y)) = (self.list.as_ref()?, self.point(x, y));
        l.at(self.row(l.row), HEIGHT, x, y)
    }

    /// Draws it all. True while something still moves. `trouble` is the key of what is said under the shortcut.
    pub fn show(&mut self, s: &Settings, startup: bool, trouble: Option<&str>, smooth: bool) -> Result<bool> {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f32().min(0.05);
        self.last = now;
        if self.light != s.light() { self.light = !self.light; self.dress(); }
        for (k, on) in self.knobs.iter_mut().zip([s.live, s.copy, startup]) { let to = on as u8 as f32; if smooth { k.go(to, 26.0, 0.85, dt); } else { *k = Spring::at(to); } }
        let mut moving = fetch::busy() || update::coming().is_some();
        match self.list.as_mut().map(|l| l.go(dt, smooth)) { Some(None) => { self.list = None; moving = true; } Some(Some(m)) => moving |= m, None => {} }
        if let Some(f) = &mut self.first {
            f.go(dt, smooth);
            moving |= smooth || f.done.is_some(); // the pill breathes
            if f.gone.now == 1.0 { (self.first, self.focus, self.hover) = (None, Row::Key, None); }
        }
        let page = self.look().page;
        self.canvas.mirror = words::rtl().then_some(WIDTH);
        self.canvas.paint(page, |c| {
            let gone = self.first.as_ref().map_or(1.0, |f| f.gone.now.clamp(0.0, 1.0));
            // The one goes up and away, then the other comes from below.
            let (out, back) = ((gone * 2.0).min(1.0), (2.0 - gone * 2.0).min(1.0));
            match &self.first { Some(f) if gone < 0.5 => c.lower(-18.0 * out, || self.welcome(c, s, f))?, _ => c.lower(18.0 * back, || self.render(c, s, trouble))? }
            c.fill(Rect { x: 0.0, y: 0.0, w: WIDTH, h: HEIGHT }, 0.0, see(page, if gone < 0.5 { out } else { back }));
            self.buttons(c);
            Ok(())
        })?;
        moving |= self.knobs.iter().zip([s.live, s.copy, startup]).any(|(k, on)| k.now != on as u8 as f32);
        Ok(moving)
    }
    fn buttons(&self, c: &Canvas) {
        let l = self.look();
        for (r, b) in [(Row::Close, CLOSE), (Row::Minimise, MINIMISE)] {
            let (on, x, y) = (self.hover == Some(r), b.x + b.w / 2.0, b.y + b.h / 2.0);
            c.fill(b, 13.0, see(l.text, if on { 0.14 } else { 0.06 }));
            let ink = if on { l.text } else { l.quiet };
            if r == Row::Close { for d in [-1.0, 1.0] { c.line((x - 4.0, y - 4.0 * d), (x + 4.0, y + 4.0 * d), 1.6, ink); } } else { c.line((x - 4.5, y), (x + 4.5, y), 1.6, ink); }
        }
    }
    /// The first thing a new user sees.
    fn welcome(&self, c: &Canvas, s: &Settings, f: &First) -> Result<()> {
        let l = self.look();
        let unit = |x: f32| x.clamp(0.0, 1.0);
        let (load, full, tick) = (unit(f.load.now), unit(f.full.now), unit(f.tick.now));
        let middle = |t: &str, size, weight, y, colour| -> Result<()> { let t = c.fit(t, size, weight, WIDTH - SIDE * 2.0)?; c.put(&t, (WIDTH - t.w) / 2.0, y - t.h / 2.0, colour); Ok(()) };

        // The pill the user will meet later. Its bars fill with the download, then it closes around a tick.
        let (x, y, time) = (WIDTH / 2.0, 146.0, f.born.elapsed().as_secs_f32());
        let pill = Rect::middle(x, y, 184.0 - 120.0 * tick, 64.0);
        for i in 1..=8 { let i = i as f32; c.fill(Rect { y: pill.y + 6.0, ..pill }.grow(i * 2.4), 32.0 + i * 2.4, [0.0, 0.0, 0.0, 0.02]); }
        c.fill(pill, 32.0, mix(INK, MINT, tick));
        c.edge(pill, 32.0, 1.5, see(MINT, 0.15 + 0.6 * load * (1.0 - tick)));
        const BARS: usize = 11;
        c.inside(pill, || {
            for i in 0..BARS {
                let (n, far) = (i as f32, i as f32 - (BARS / 2) as f32);
                let on = unit(full * BARS as f32 - n) * load;
                let calm = (time * 2.4 - n * 0.55).sin().max(0.0).powi(2) * 0.35;
                let lively = 0.35 + 0.65 * (time * 6.0 + n * 1.3).sin().abs() * (1.0 - far.abs() / 9.0);
                let h = 5.0 + 27.0 * (calm + (lively - calm) * on) * (1.0 - tick);
                c.fill(Rect::middle(x + far * 13.0 * (1.0 - tick), y, 5.0, h), 2.5, see(mix(see(CREAM, 0.5), MINT, on), 1.0 - tick));
            }
            Ok(())
        })?;
        // Drawn as by hand: the short side, then the long one.
        let (a, b) = (unit(tick * 3.0 - 1.4), unit(tick * 3.0 - 2.0));
        c.check((x, y), 25.0, (a, b), 4.0, INK);

        let name = langs::find(&f.code).map_or_else(|| t("auto"), words::name_of);
        let (choose, wait, ready) = (unit(1.0 - load * 2.0), unit(load * 4.0 - 3.0) * unit(1.0 - tick * 2.0), unit(tick * 2.0 - 1.0));
        middle(t("what_speak"), 24.0, 600, 238.0, see(l.text, choose))?;
        middle(&getting(&f.code), 24.0, 600, 238.0, see(l.text, wait))?;
        middle(t("ready"), 24.0, 600, 238.0, see(l.text, ready))?;
        if let Some(why) = &f.trouble {
            let t = c.text(why, 14.0, 400, WIDTH - SIDE * 2.0, words::rtl())?;
            c.put(&t, (WIDTH - t.w) / 2.0, 260.0, see(l.warn, choose));
        } else { middle(t("first_about"), 14.0, 400, 270.0, see(l.quiet, choose))?; }
        middle(t("first_wait"), 14.0, 400, 270.0, see(l.quiet, wait))?;
        if ready > 0.0 {
            let w = self.hold(c, "hold", s, 0.0, 272.0, 0.0)?;
            self.hold(c, "hold", s, (WIDTH - w) / 2.0, 272.0, ready)?;
        }

        c.fill(CHOICE, 12.0, see(l.card, choose));
        if self.hover == Some(Row::Language) { c.fill(CHOICE.grow(-4.0), 9.0, see(l.hover, choose)); }
        c.edge(CHOICE, 12.0, 1.0, see(l.line, choose));
        c.say_in(t("speech"), 14.0, 500, CHOICE.x + 16.0, CHOICE.y + 20.0, 180.0, see(l.text, choose))?;
        c.say_in(t("more_later"), 12.0, 400, CHOICE.x + 16.0, CHOICE.y + 38.5, 200.0, see(l.quiet, choose))?;
        self.choice(c, name, Row::Language, CHOICE, choose)?;

        // The button becomes the bar of the download.
        let end = Rect { h: 6.0, y: 340.0, ..BUTTON };
        let at = |a: f32, b: f32| a + (b - a) * load;
        let b = Rect { x: BUTTON.x, y: at(BUTTON.y, end.y), w: BUTTON.w, h: at(BUTTON.h, end.h) };
        let a = 1.0 - tick;
        c.fill(b, 12.0, see(l.line, load * a));
        c.fill(Rect { w: b.w * at(1.0, full.max(0.015)), ..b }, 12.0, see(l.on, a));
        if self.hover == Some(Row::Get) { c.fill(b, 12.0, [1.0, 1.0, 1.0, 0.1 * choose]); }
        for (r, frame) in [(Row::Get, b), (Row::Language, CHOICE)] { if self.ring && self.focus == r { c.edge(frame.grow(3.0), 14.0, 2.0, see(l.text, 0.7 * choose)); } }
        let size: u32 = fetch::need(&f.code, s.lang == AUTO).iter().map(|m| m.size).sum();
        let label = if size == 0 { t("use_this").to_string() } else { format!("{} · \u{2066}{:.0} MB\u{2069}", t(if f.trouble.is_some() { "try_again" } else { "download" }), size as f32 / 1e6) };
        middle(&label, 15.0, 600, b.y + b.h / 2.0, see(if self.light { [1.0; 4] } else { INK }, choose))?;
        if let Some((_, all)) = fetch::amount(&f.code) {
            let came = full * all as f32; // what the bar shows
            c.say(&format!("{:.0} / {:.0} MB", came / 1e6, all as f32 / 1e6), 12.5, 400, b.x, 364.0, see(l.quiet, wait))?;
            let t = c.fit(&format!("{:.0}%", full * 100.0), 12.5, 600, 100.0)?;
            c.put(&t, b.x + b.w - t.w, 364.0 - t.h / 2.0, see(l.on, wait));
        }
        middle(t("private"), 12.0, 400, HEIGHT - 30.0, l.quiet)?;
        if let Some(list) = &self.list { list.draw(c, l, self.row(list.row), HEIGHT)?; }
        Ok(())
    }
    /// What is chosen in a row with a list, and the arrow that opens it.
    fn choice(&self, c: &Canvas, name: &str, r: Row, b: Rect, a: f32) -> Result<()> {
        let (l, right, y) = (self.look(), b.x + b.w - 16.0, b.y + b.h / 2.0);
        let t = c.fit(name, 13.0, 400, CHOSEN)?;
        c.put(&t, right - 18.0 - t.w, y - t.h / 2.0, see(l.text, a));
        let open = if self.list.as_ref().is_some_and(|l| l.row == r && !l.closing) { -1.0 } else { 1.0 };
        for side in [-4.0, 4.0] { c.line((right - 5.0 + side, y + 0.5 - 2.0 * open), (right - 5.0, y + 0.5 + 2.0 * open), 1.4, see(l.quiet, a)); }
        Ok(())
    }
    fn render(&self, c: &Canvas, s: &Settings, trouble: Option<&str>) -> Result<()> {
        let l = self.look();
        c.say("TinyDictation", 22.0, 600, SIDE, 36.0, l.text)?;
        self.hold(c, "hold_go", s, SIDE, 71.0, 1.0)?;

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
                Row::Key => (t("shortcut"), if choosing.is_some() { t("shortcut_press") } else { t(trouble.unwrap_or("shortcut_about")) }),
                Row::Mic => (t("mic"), t("mic_about")),
                Row::Language => (t("speech"), language.as_str()),
                Row::Live => (t("live"), t("live_about")),
                Row::Copy => (t("copy"), t("copy_about")),
                Row::Theme => (t("theme"), t("theme_about")),
                Row::Display => (t("display"), t("display_about")),
                Row::Startup | Row::Get | Row::Close | Row::Minimise | Row::Update => (t("startup"), t("startup_about")),
            };
            let (left, right, y) = (b.x + 16.0, b.x + b.w - 16.0, b.y + b.h / 2.0);
            // What the right side takes is not there for the words.
            let keys: Vec<String> = if r != Row::Key { Vec::new() } else { match choosing { Some(0) => vec!["…".into()], Some(m) => mod_names(m).chain(["…".into()]).collect(), None => s.keys() } };
            let value = if r == Row::Language { s.language() } else if r == Row::Theme { s.theme_name() } else if r == Row::Display { s.display_name() } else if s.mic.is_empty() { t("mic_default") } else { &s.mic_name };
            let taken = match r {
                Row::Key => { let mut w = 0.0; for k in &keys { w += self.cap(c, k, 0.0, y, 0.0)? + 4.0; } w }
                Row::Mic | Row::Language | Row::Theme | Row::Display => c.fit(value, 13.0, 400, CHOSEN)?.w + 18.0,
                _ => 38.0,
            };
            let most = right - left - taken - 10.0;
            c.say_in(title, 14.0, 500, left, y - 9.0, most, l.text)?;
            c.say_in(about, 12.0, 400, left, y + 9.5, most, if r == Row::Key && choosing.is_none() && trouble.is_some() || r == Row::Language && !fetch::missing(&s.lang).is_empty() { l.warn } else { l.quiet })?;
            match r {
                Row::Key => {
                    let mut x = right - taken + 4.0;
                    for k in &keys { x += self.cap(c, k, x, y, 1.0)? + 4.0; }
                }
                Row::Mic | Row::Language | Row::Theme | Row::Display => self.choice(c, value, r, b, 1.0)?,
                Row::Live | Row::Copy | Row::Startup | Row::Get | Row::Close | Row::Minimise | Row::Update => {
                    let k = self.knobs[match r { Row::Live => 0, Row::Copy => 1, _ => 2 }].now.clamp(-0.1, 1.1);
                    let track = Rect::middle(right - 19.0, y, 38.0, 22.0);
                    c.fill(track, 11.0, see(l.quiet, 0.45 * (1.0 - k).clamp(0.0, 1.0)));
                    c.fill(track, 11.0, see(l.on, k.clamp(0.0, 1.0)));
                    c.fill(Rect::middle(track.x + 11.0 + 16.0 * k, y, 16.0, 16.0), 8.0, if self.light || k < 0.5 { [1.0; 4] } else { INK });
                }
            }
        }
        c.edge(all, 12.0, 1.0, l.line);
        let (y, new) = (HEIGHT - 30.0, update::found());
        c.say_in(t("private"), 12.0, 400, SIDE, y, if new.is_some() { UPDATE.x - SIDE - 12.0 } else { 290.0 }, l.quiet)?;
        if let Some(new) = new {
            c.fill(UPDATE, 14.0, l.on);
            if self.hover == Some(Row::Update) { c.fill(UPDATE, 14.0, [1.0, 1.0, 1.0, 0.14]); }
            if self.ring && self.focus == Row::Update { c.edge(UPDATE.grow(3.0), 17.0, 2.0, see(l.text, 0.7)); }
            let v = c.fit(&fill("update", &[("number", &new)]), 12.5, 600, UPDATE.w - 20.0)?;
            c.put(&v, UPDATE.x + (UPDATE.w - v.w) / 2.0, y - v.h / 2.0, if self.light { [1.0; 4] } else { INK });
        } else {
            let coming = update::coming().map(|(v, part)| (v, format!(" · {:.0}%", part * 100.0)));
            let (number, part) = coming.as_ref().map_or((env!("CARGO_PKG_VERSION"), ""), |(v, p)| (v, p));
            let v = c.fit(&(fill("version", &[("number", number)]) + part), 12.0, 400, 110.0)?;
            c.put(&v, WIDTH - SIDE - v.w, y - v.h / 2.0, if part.is_empty() { l.quiet } else { l.on });
        }
        if let Some(list) = &self.list { list.draw(c, l, self.row(list.row), HEIGHT)?; }
        Ok(())
    }
    /// The sentence `key` with the shortcut drawn into it. Gives back its width.
    fn hold(&self, c: &Canvas, key: &str, s: &Settings, from: f32, y: f32, a: f32) -> Result<f32> {
        let (before, after) = t(key).split_once("{keys}").unwrap_or((t(key), ""));
        let (before, after, keys, l) = (before.trim(), after.trim(), s.keys(), self.look());
        let mut caps = 0.0;
        for k in &keys { caps += self.cap(c, k, 0.0, y, 0.0)? + 4.0; }
        // Both parts get smaller together where the sentence is long.
        let words = c.say(before, 14.0, 400, 0.0, y, see(l.quiet, 0.0))? + c.say(after, 14.0, 400, 0.0, y, see(l.quiet, 0.0))?;
        let size = 14.0 * ((WIDTH - SIDE * 2.0 - caps - 10.0) / words).clamp(0.8, 1.0);
        let mut x = from;
        if !before.is_empty() { x += c.say(before, size, 400, x, y, see(l.quiet, a))? + 7.0; }
        for k in &keys { x += self.cap(c, k, x, y, a)? + 4.0; }
        if !after.is_empty() { x += 3.0 + c.say_in(after, size, 400, x + 3.0, y, WIDTH - SIDE - x - 3.0 + if a == 0.0 { SIDE } else { 0.0 }, see(l.quiet, a))?; }
        Ok(x - from)
    }
    /// A key as it looks on a keyboard. Gives back its width.
    fn cap(&self, c: &Canvas, name: &str, x: f32, y: f32, a: f32) -> Result<f32> {
        let l = self.look();
        let t = c.fit(name, 12.0, 500, 120.0)?;
        let r = Rect { x, y: y - 11.0, w: t.w + 14.0, h: 22.0 };
        c.fill(r, 6.0, see(l.hover, a));
        c.edge(r, 6.0, 1.0, see(l.text, 0.25 * a));
        c.put(&t, x + 7.0, y - t.h / 2.0, see(l.text, a));
        Ok(r.w)
    }
}
impl Drop for Panel { fn drop(&mut self) { unsafe { let _ = DestroyWindow(self.window); } } }

fn getting(code: &str) -> String { langs::find(code).map_or_else(|| t("getting_ready").into(), |l| fill("getting", &[("language", &words::apart(words::language_of(l)))])) }
/// One line on what the language choice means now.
fn about_language(s: &Settings) -> String {
    if let Some((l, p)) = LANGS.iter().find_map(|l| Some((l, fetch::progress(l.code)?))) { return format!("{} · {:.0}%", getting(l.code), p * 100.0); }
    if let Some(p) = fetch::progress(AUTO) { return format!("{} · {:.0}%", t("getting_ready"), p * 100.0); }
    if s.lang != AUTO { return t(if fetch::missing(&s.lang).is_empty() { "offline" } else { "needs_download" }).into(); }
    let here: Vec<_> = s.candidates().into_iter().filter(|l| fetch::path(l.model).is_some()).map(|l| words::apart(words::language_of(l))).collect();
    if here.is_empty() || !fetch::missing(AUTO).is_empty() { return t("no_language").into(); }
    let more = if here.len() > 3 { format!(" +{}", here.len() - 3) } else { String::new() };
    fill("hears", &[("list", &(here[..here.len().min(3)].join(", ") + &more))])
}
