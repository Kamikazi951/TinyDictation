//! A list of choices that opens under a row of the settings window. Drawn by us, because Windows' own menus neither move nor scroll nicely.
use crate::{overlay::right_to_left, fetch, gfx::{Canvas, Rect, Spring, see}, panel::{Look, Row}, settings::{Settings, THEMES}, words::{self, t}};
use dictation_core::langs::{self, AUTO, LANGS};
use windows::core::Result;

const ITEM: f32 = 36.0;
const HEAD: f32 = 28.0;
/// The line at the top with the search, or the way back.
const BAR: f32 = 42.0;
const MOST: f32 = 372.0;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { /// A title between the others.
    Head, Pick, /// Opens the kinds of this language.
    More }
#[derive(Clone, Debug)]
pub struct Item { pub key: String, pub name: String, pub note: String, pub kind: Kind, pub on: bool }
impl Item { fn h(&self) -> f32 { if self.kind == Kind::Head { HEAD } else { ITEM } } }

pub struct List { pub row: Row, pub items: Vec<Item>, mics: Vec<(String, String)>, /// What was typed to search for.
    pub find: String, /// The language whose kinds are shown.
    pub of: Option<&'static str>, lit: Option<usize>, pub pressed: Option<usize>, pub closing: bool, open: Spring, turn: Spring, height: Spring, glow: Spring, scroll: Spring, to: f32 }

fn head(name: &str) -> Item { Item { key: String::new(), name: name.into(), note: String::new(), kind: Kind::Head, on: false } }
fn mb(m: &langs::Model) -> String { format!("{} MB", (m.size as f32 / 1e6).round()) }
/// What the search box finds: the beginning of any word of the name.
fn fits(name: &str, find: &str) -> bool { let (n, f) = (name.to_lowercase(), find.trim().to_lowercase()); f.is_empty() || n.split([' ', '(']).any(|w| w.starts_with(&f)) || n.starts_with(&f) }

/// The English name of its language, which stays the same whatever the user reads.
fn language(code: &str) -> Option<&'static str> { langs::find(code).map(|l| l.language()) }
/// The languages of the program's own texts.
fn displays(s: &Settings, find: &str) -> Vec<Item> {
    let mut all: Vec<Item> = words::all().filter(|w| fits(w.1, find) || fits(words::english_name(w.0), find)).map(|w| Item { key: w.0.into(), name: w.1.into(), note: String::new(), kind: Kind::Pick, on: s.display == w.0 }).collect();
    all.sort_by_key(|i| i.name.to_lowercase());
    if find.is_empty() { all.insert(0, Item { key: String::new(), name: t("theme_windows").into(), note: String::new(), kind: Kind::Pick, on: s.display.is_empty() }); }
    if all.is_empty() { all.push(head(t("not_found"))); }
    all
}
fn languages(s: &Settings, find: &str, of: Option<&str>) -> Vec<Item> {
    let here = |l: &langs::Lang| fetch::path(l.model).is_some();
    if let Some(of) = of { return LANGS.iter().filter(|l| l.language() == of).map(|l| Item { key: l.code.into(), name: words::kind_of(l).into(), note: if here(l) { String::new() } else { mb(l.model) }, kind: Kind::Pick, on: s.lang == l.code }).collect(); }
    let mut all = Vec::new();
    // With no language here yet there is nothing to choose among.
    if fits(t("auto"), find) && LANGS.iter().any(here) { all.push(Item { key: AUTO.into(), name: t("auto").into(), note: t("auto_about").into(), kind: Kind::Pick, on: s.lang == AUTO }); }
    let now = langs::find(&s.lang).map(|l| l.language());
    for ready in [true, false] {
        let mut some: Vec<Item> = Vec::new();
        for l in LANGS.iter().filter(|l| here(l) == ready) {
            if some.last().is_some_and(|i| language(&i.key) == Some(l.language())) || !LANGS.iter().any(|k| k.language() == l.language() && (fits(k.name, find) || fits(k.own, find))) { continue; }
            let on = now == Some(l.language());
            let kind = if l.kind().is_empty() { "" } else if on { langs::find(&s.lang).map_or("", words::kind_of) } else { "" };
            some.push(Item { key: l.code.into(), name: words::language_of(l).into(), note: if ready { kind.into() } else { mb(l.model) }, kind: if l.kind().is_empty() { Kind::Pick } else { Kind::More }, on });
        }
        if !words::english() { some.sort_by_key(|i| i.name.to_lowercase()); }
        if !some.is_empty() { all.push(head(t(if ready { "on_pc" } else { "one_download" }))); all.append(&mut some); }
    }
    if all.is_empty() { all.push(head(t("not_found"))); }
    all
}

impl List {
    pub fn new(row: Row, s: &Settings, mics: Vec<(String, String)>) -> List {
        let mut l = List { row, items: Vec::new(), mics, find: String::new(), of: None, lit: None, pressed: None, closing: false, open: Spring::at(0.0), turn: Spring::at(0.0), height: Spring::at(0.0), glow: Spring::at(0.0), scroll: Spring::at(0.0), to: 0.0 };
        l.fill(s);
        l.show_chosen();
        l.height = Spring::at(l.wants());
        l
    }
    /// The items as they are now: a download may have ended, or the search changed.
    pub fn fill(&mut self, s: &Settings) {
        let was = self.lit().map(|i| self.items[i].key.clone());
        let item = |key: &str, name: &str, on: bool| Item { key: key.into(), name: name.into(), note: String::new(), kind: Kind::Pick, on };
        self.items = match self.row {
            Row::Language => languages(s, &self.find, self.of),
            Row::Theme => THEMES.iter().map(|x| item(x.0, t(x.1), x.0 == s.theme)).collect(),
            Row::Display => displays(s, &self.find),
            _ => self.mics.iter().map(|m| item(&m.0, &m.1, m.0 == s.mic)).collect(),
        };
        // The same item, wherever it is now.
        if let Some(i) = was.and_then(|k| self.items.iter().position(|i| i.kind != Kind::Head && i.key == k)) { self.lit = Some(i); }
        self.pressed = None;
        self.to = self.to.clamp(0.0, self.over());
    }
    fn show_chosen(&mut self) {
        self.lit = self.items.iter().position(|i| i.on).or_else(|| self.items.iter().position(|i| i.kind != Kind::Head));
        let y = self.lit.map_or(0.0, |i| self.top(i));
        self.to = (y - 80.0).clamp(0.0, self.over());
        (self.scroll, self.glow) = (Spring::at(self.to), Spring::at(y));
    }
    pub fn searches(&self) -> bool { matches!(self.row, Row::Language | Row::Display) }
    fn bar(&self) -> f32 { if self.searches() { BAR } else { 0.0 } }
    fn all(&self) -> f32 { self.items.iter().map(Item::h).sum() }
    fn top(&self, i: usize) -> f32 { self.items[..i].iter().map(Item::h).sum() }
    fn wants(&self) -> f32 { (self.all() + self.bar() + 12.0).min(MOST) }
    /// How much of it does not fit.
    fn over(&self) -> f32 { (self.all() + self.bar() + 12.0 - MOST).max(0.0) }
    /// `row` is where the row is that it belongs to, `h` the height of the window.
    fn place(&self, row: Rect, h: f32) -> Rect {
        let w = match self.row { Row::Theme => 196.0, _ => 308.0 };
        let full = self.wants().max(self.height.now);
        let y = (row.y + row.h - 8.0).min(h - 14.0 - full);
        Rect { x: row.x + row.w - 10.0 - w, y: y - 10.0 * (1.0 - self.open.now), w, h: self.height.now * (0.8 + 0.2 * self.open.now) }
    }
    /// What is there: an item, the line at the top (`None`), or nothing of ours.
    pub fn at(&self, row: Rect, h: f32, x: f32, y: f32) -> Option<Option<usize>> {
        let r = self.place(row, h);
        if !r.has(x, y) { return None; }
        let y = y - r.y - 6.0 - self.bar() + self.scroll.now;
        let mut from = 0.0;
        Some(self.items.iter().position(|i| { from += i.h(); y >= from - i.h() && y < from && i.kind != Kind::Head }).filter(|_| y >= self.scroll.now))
    }
    /// True when that changes the picture.
    pub fn hover(&mut self, i: Option<usize>) -> bool { i.is_some() && std::mem::replace(&mut self.lit, i) != i }
    pub fn lit(&self) -> Option<usize> { self.lit.filter(|i| *i < self.items.len()) }
    pub fn wheel(&mut self, turns: f32) { self.to = (self.to - turns * 90.0).clamp(0.0, self.over()); }
    pub fn step(&mut self, by: i32) {
        let n = self.items.len() as i32;
        let mut i = self.lit.map_or(-1, |i| i as i32);
        for _ in 0..n { i = (i + by).rem_euclid(n.max(1)); if self.items[i as usize].kind != Kind::Head { break; } }
        self.lit = Some(i.max(0) as usize);
        let (y, seen) = (self.top(i.max(0) as usize), self.wants() - self.bar() - 12.0);
        self.to = self.to.min(y - HEAD).max(y + ITEM - seen).clamp(0.0, self.over());
    }
    pub fn search(&mut self, s: &Settings, find: String) {
        if !self.searches() { return; }
        (self.find, self.of, self.to) = (find, None, 0.0);
        self.fill(s);
        self.lit = self.items.iter().position(|i| i.kind != Kind::Head);
    }
    /// Shows the kinds of a language, or all languages again.
    pub fn enter(&mut self, s: &Settings, of: Option<&'static str>) {
        let back = self.of;
        self.of = of;
        self.turn = Spring::at(if of.is_some() { 1.0 } else { -1.0 });
        self.fill(s);
        self.show_chosen();
        if let Some(i) = back.filter(|_| of.is_none()).and_then(|b| self.items.iter().position(|i| language(&i.key) == Some(b))) {
            self.lit = Some(i);
            self.to = (self.top(i) - 80.0).clamp(0.0, self.over());
            (self.scroll, self.glow) = (Spring::at(self.to), Spring::at(self.top(i)));
        }
    }

    /// A step of the movement. None once it has closed, else whether it still moves.
    pub fn go(&mut self, dt: f32, smooth: bool) -> Option<bool> {
        let want = [(!self.closing) as u8 as f32, 0.0, self.wants(), self.lit().map_or(self.glow.now, |i| self.top(i)), self.to];
        let mut moves = false;
        for (v, (to, pull, damp)) in [&mut self.open, &mut self.turn, &mut self.height, &mut self.glow, &mut self.scroll].into_iter().zip([(want[0], if self.closing { 45.0 } else { 26.0 }, if self.closing { 1.0 } else { 0.8 }), (0.0, 24.0, 1.0), (want[2], 26.0, 0.9), (want[3], 38.0, 0.95), (want[4], 26.0, 1.0)]) {
            if smooth { v.go(to, pull, damp, dt); } else { *v = Spring::at(to); }
            moves |= v.now != to;
        }
        if self.closing && self.open.now < 0.03 { None } else { Some(moves) }
    }

    pub fn draw(&self, c: &Canvas, l: &Look, row: Rect, h: f32) -> Result<()> {
        let (r, k) = (self.place(row, h), self.open.now.clamp(0.0, 1.0));
        for i in 1..=6 { let i = i as f32; c.fill(Rect { y: r.y + 4.0, ..r }.grow(i * 1.8), 12.0 + i * 1.8, [0.0, 0.0, 0.0, 0.045 * k]); }
        c.fill(r, 12.0, see(l.list, k));
        c.edge(r, 12.0, 1.0, see(l.text, 0.16 * k));
        let slide = self.turn.now * 26.0;
        let shown = k * (1.0 - self.turn.now.abs()).clamp(0.0, 1.0);
        c.inside(r.grow(-1.0), || {
            if self.bar() > 0.0 {
                let y = r.y + BAR / 2.0 + 1.0;
                if let Some(of) = self.of {
                    for d in [-1.0, 1.0] { c.line((r.x + 16.0, y), (r.x + 20.5, y + 4.5 * d), 1.6, see(l.quiet, k)); }
                    c.say(LANGS.iter().find(|l| l.language() == of).map_or(of, words::language_of), 13.5, 600, r.x + 32.0 + slide, y, see(l.text, shown))?;
                } else {
                    c.line((r.x + 23.5, y + 3.5), (r.x + 26.5, y + 6.5), 1.6, see(l.quiet, k));
                    c.edge(Rect::middle(r.x + 19.5, y - 0.5, 11.0, 11.0), 5.5, 1.5, see(l.quiet, k));
                    let w = if self.find.is_empty() { c.say_in(t("search"), 13.5, 400, r.x + 38.0, y, r.w - 54.0, see(l.quiet, k * 0.8))?; 0.0 } else { c.say(&self.find, 13.5, 400, r.x + 36.0, y, see(l.text, k))? };
                    c.fill(Rect::middle(r.x + 34.8 + if right_to_left(&self.find) == words::rtl() { w } else { 0.0 }, y, 1.5, 16.0), 0.7, see(l.on, k));
                }
                c.line((r.x + 1.0, r.y + BAR), (r.x + r.w - 1.0, r.y + BAR), 1.0, see(l.line, k));
            }
            let area = Rect { x: r.x, y: r.y + self.bar() + 1.0, w: r.w, h: r.h - self.bar() - 2.0 };
            c.inside(area, || {
                let top = r.y + self.bar() + 6.0 - self.scroll.now;
                if self.lit().is_some_and(|i| self.items[i].kind != Kind::Head) { c.fill(Rect { x: r.x + 6.0, y: top + self.glow.now + 1.0, w: r.w - 12.0, h: ITEM - 2.0 }, 8.0, see(l.hover, k * 1.6)); }
                let (mut y, mut n) = (top, 0);
                for i in &self.items {
                    let h = i.h();
                    if y + h > area.y && y < area.y + area.h {
                        // One after the other, quickly.
                        let a = (self.open.now * 1.9 - n as f32 * 0.07).clamp(0.0, 1.0) * shown;
                        n += 1;
                        self.item(c, l, i, Rect { x: r.x + slide, y, w: r.w, h }, a)?;
                    }
                    y += h;
                }
                Ok(())
            })?;
            if self.over() > 0.0 {
                let track = area.h - 12.0;
                let thumb = track * area.h / (self.all() + 12.0);
                c.fill(Rect { x: r.x + r.w - 5.5, y: area.y + 6.0 + (track - thumb) * self.scroll.now.clamp(0.0, self.over()) / self.over(), w: 3.0, h: thumb }, 1.5, see(l.quiet, 0.5 * k));
            }
            Ok(())
        })
    }
    fn item(&self, c: &Canvas, l: &Look, i: &Item, b: Rect, a: f32) -> Result<()> {
        let y = b.y + b.h / 2.0;
        if i.kind == Kind::Head { return c.say_in(&i.name, 11.5, 500, b.x + 16.0, y + 2.0, b.w - 32.0, see(l.quiet, a)).map(drop); }
        let on_way = if self.row != Row::Language { None } else if i.kind == Kind::More { LANGS.iter().filter(|k| Some(k.language()) == language(&i.key)).find_map(|k| fetch::progress(k.code)) } else { fetch::progress(&i.key) };
        let mut right = b.x + b.w - 16.0;
        if i.kind == Kind::More { for d in [-1.0, 1.0] { c.line((right, y), (right - 4.0, y + 4.0 * d), 1.5, see(l.quiet, a)); } right -= 14.0; }
        if i.on { c.check((right - 5.0, y), 10.4, (1.0, 1.0), 1.8, see(l.on, a)); right -= 18.0; }
        let note = on_way.map_or_else(|| i.note.clone(), |p| format!("{:.0}%", p * 100.0));
        if !note.is_empty() {
            let t = c.fit(&note, 12.0, if on_way.is_some() { 600 } else { 400 }, 130.0)?;
            right -= t.w;
            c.put(&t, right, y - t.h / 2.0, see(if on_way.is_some() { l.on } else { l.quiet }, a));
        }
        c.say_in(&i.name, 13.5, if i.on { 600 } else { 400 }, b.x + 16.0, y, right - b.x - 26.0, see(l.text, a))?;
        if let Some(p) = on_way {
            let bar = Rect { x: b.x + 16.0, y: b.y + b.h - 5.0, w: b.w - 32.0, h: 2.5 };
            c.fill(bar, 1.2, see(l.line, a));
            c.fill(Rect { w: bar.w * p.max(0.02), ..bar }, 1.2, see(l.on, a));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn languages_are_found_by_name_or_kind_and_headings_are_skipped() {
        words::choose("en");
        let s = Settings { lang: "ar-MA".into(), ..Default::default() };
        let mut l = List::new(Row::Language, &s, Vec::new());
        let names = |l: &List| l.items.iter().filter(|i| i.kind != Kind::Head).map(|i| i.name.clone()).collect::<Vec<_>>();
        let some = LANGS.iter().any(|l| fetch::path(l.model).is_some());
        assert_eq!(names(&l).len(), 73 + some as usize); // Auto too, once a language is on this PC
        l.search(&s, "moro".into());
        assert_eq!(names(&l), ["Arabic"]);
        assert_eq!(l.items[l.lit().unwrap()].kind, Kind::More);
        l.enter(&s, Some("Arabic"));
        assert!(names(&l).len() == 12 && l.items[l.lit().unwrap()].key == "ar-MA");
        l.enter(&s, None);
        l.search(&s, String::new());
        for by in [1, -1, -1, -1] { l.step(by); assert_ne!(l.items[l.lit().unwrap()].kind, Kind::Head); }
        l.search(&s, "zzz".into());
        l.step(1);
        while l.go(0.016, true) == Some(true) {}
        l.closing = true;
        while l.go(0.016, true).is_some() {}
    }
}
