//! Drawing for both windows: a see-through surface with shapes and text, drawn by the processor.
use windows::{Win32::{Foundation::{HMODULE, HWND}, Graphics::{Direct2D::{Common::{D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT}, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_CAP_STYLE_ROUND, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ROUNDED_RECT, D2D1_STROKE_STYLE_PROPERTIES, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateDevice, ID2D1DeviceContext, ID2D1SolidColorBrush, ID2D1StrokeStyle}, Direct3D::D3D_DRIVER_TYPE_WARP, Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice}, DirectComposition::{DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget}, DirectWrite::*, Dxgi::{Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC}, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1}}}, core::{Interface, PCWSTR, Result, w}};
use crate::overlay::right_to_left;
use std::cell::Cell;
use windows_numerics::{Matrix3x2, Vector2};

/// Red, green, blue, opacity, 0 to 1.
pub type Colour = [f32; 4];
pub const INK: Colour = [0.102, 0.102, 0.102, 1.0];
pub const CREAM: Colour = [0.933, 0.922, 0.89, 1.0];
/// The light theme's page, and its green and warning colours, dark enough to read there.
pub const PAPER: Colour = [0.973, 0.965, 0.945, 1.0];
pub const GREEN: Colour = [0.05, 0.48, 0.37, 1.0];
pub const RUST: Colour = [0.64, 0.32, 0.0, 1.0];
pub const MINT: Colour = [0.43, 0.906, 0.745, 1.0];
pub const AMBER: Colour = [1.0, 0.72, 0.3, 1.0];
/// From `a` to `b`, `t` from 0 to 1.
pub fn mix(a: Colour, b: Colour, t: f32) -> Colour { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) }
pub fn see(c: Colour, a: f32) -> Colour { [c[0], c[1], c[2], c[3] * a] }

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rect { pub x: f32, pub y: f32, pub w: f32, pub h: f32 }
impl Rect {
    pub fn middle(x: f32, y: f32, w: f32, h: f32) -> Rect { Rect { x: x - w / 2.0, y: y - h / 2.0, w, h } }
    pub fn grow(self, by: f32) -> Rect { Rect { x: self.x - by, y: self.y - by, w: self.w + by * 2.0, h: self.h + by * 2.0 } }
    pub fn has(self, x: f32, y: f32) -> bool { x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h }
    fn d2d(self) -> D2D_RECT_F { D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h } }
}

const FINE: PCWSTR = w!("thmanyah sans");
/// Text that is laid out, with its size.
pub struct Text { pub layout: IDWriteTextLayout, /// Where it begins in the space it was given, which is not 0 when it runs from the right.
    left: f32, pub w: f32, pub h: f32, pub lines: u32 }

impl Text {
    /// The character nearest to this point, in UTF-16 units: before or behind it, whichever is closer.
    pub fn at(&self, x: f32, y: f32) -> u32 {
        let (mut behind, mut inside, mut m) = (Default::default(), Default::default(), DWRITE_HIT_TEST_METRICS::default());
        // SAFETY: three locals.
        unsafe { let _ = self.layout.HitTestPoint(x, y, &mut behind, &mut inside, &mut m); }
        let end = m.textPosition + m.length;
        // Behind the space that ends a line is already the next line.
        let (mut n, lines) = (0, self.line_lengths());
        let wraps = lines[..lines.len().saturating_sub(1)].iter().any(|l| { n += l.0; n == end && l.1 });
        if behind.as_bool() && !wraps { end } else { m.textPosition }
    }
    /// Where a caret before character `at` stands, how high the line is, and where that character begins and ends.
    pub fn caret(&self, at: u32) -> (f32, f32, f32, u32, u32) {
        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        unsafe { let _ = self.layout.HitTestTextPosition(at, false, &mut x, &mut y, &mut m); }
        (x, m.top, m.height, m.textPosition, m.textPosition + m.length)
    }
    /// The areas these characters cover; several where lines or directions change.
    pub fn areas(&self, from: u32, len: u32) -> Vec<Rect> {
        let (mut all, mut n) = (vec![DWRITE_HIT_TEST_METRICS::default(); 32], 0);
        // SAFETY: the list is given with its length. When it is too short, the call says how long it must be.
        let mut ok = unsafe { self.layout.HitTestTextRange(from, len, 0.0, 0.0, Some(&mut all), &mut n) }.is_ok();
        if !ok && n as usize > all.len() { all.resize(n as usize, Default::default()); ok = unsafe { self.layout.HitTestTextRange(from, len, 0.0, 0.0, Some(&mut all), &mut n) }.is_ok(); }
        all.truncate(if ok { n as usize } else { 0 });
        all.iter().map(|m| Rect { x: m.left, y: m.top, w: m.width, h: m.height }).collect()
    }
    /// How many characters each line has, and whether it ends with a space; Chinese or a long address break without one.
    pub fn line_lengths(&self) -> Vec<(u32, bool)> {
        let (mut all, mut n) = (vec![DWRITE_LINE_METRICS::default(); self.lines as usize], 0);
        unsafe { let _ = self.layout.GetLineMetrics(Some(&mut all), &mut n); }
        all.iter().map(|l| (l.length, l.trailingWhitespaceLength > 0)).collect()
    }
}

pub struct Canvas { pub dpi: f32, /// The width of a window that is drawn as in a mirror, for languages that run from the right.
    pub mirror: Option<f32>, chain: IDXGISwapChain1, pub context: ID2D1DeviceContext, _composition: (IDCompositionDevice, IDCompositionTarget), write: IDWriteFactory, font: PCWSTR, /// Thmanyah's, if it is there, and whether it has all letters of the program's language.
    fine: Option<IDWriteFont>, suits: Cell<(&'static str, bool)>, brush: ID2D1SolidColorBrush, round: ID2D1StrokeStyle }

impl Canvas {
    /// For a window made with WS_EX_NOREDIRECTIONBITMAP. Used on the window's own thread only.
    pub fn new(window: HWND) -> Result<Canvas> {
        // SAFETY: every pointer is to a local that outlives its call; the objects stay on this thread.
        unsafe {
            let mut d3d = None;
            // Drawn by the processor: the graphics card needs 200 ms to wake up, this 10, and our windows are small.
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?;
            let dxgi: IDXGIDevice = d3d.ok_or(windows::core::Error::from_thread())?.cast()?;
            let device = D2D1CreateDevice(&dxgi, None)?;
            let context = device.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE); // on glass, coloured edges would show
            let adapter: IDXGIAdapter = dxgi.GetAdapter()?;
            let factory: IDXGIFactory2 = adapter.GetParent()?;
            let chain = factory.CreateSwapChainForComposition(&dxgi, &DXGI_SWAP_CHAIN_DESC1 { Width: 1, Height: 1, Format: DXGI_FORMAT_B8G8R8A8_UNORM, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT, BufferCount: 2, SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, AlphaMode: DXGI_ALPHA_MODE_PREMULTIPLIED, ..Default::default() }, None)?;
            let composition: IDCompositionDevice = DCompositionCreateDevice(&dxgi)?;
            let target = composition.CreateTargetForHwnd(window, true)?;
            let visual = composition.CreateVisual()?;
            visual.SetContent(&chain)?;
            target.SetRoot(&visual)?;
            composition.Commit()?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            // Thmanyah's font for those who installed it (its licence does not let us pass it on), then Windows 11's own, then its older brother.
            let mut fonts = None;
            write.GetSystemFontCollection(&mut fonts, false)?;
            let there = |name: &PCWSTR| { let (mut at, mut there) = (0, Default::default()); fonts.as_ref().is_some_and(|f| f.FindFamilyName(*name, &mut at, &mut there).is_ok()) && there.as_bool() };
            let font = Some(w!("Segoe UI Variable Text")).filter(there).unwrap_or(w!("Segoe UI"));
            let fine = Some(FINE).filter(there).and_then(|name| {
                let (all, mut at, mut ok) = (fonts.as_ref()?, 0, Default::default());
                all.FindFamilyName(name, &mut at, &mut ok).ok()?;
                all.GetFontFamily(at).ok()?.GetFirstMatchingFont(DWRITE_FONT_WEIGHT(400), DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL).ok()
            });
            let brush = context.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let round = device.GetFactory()?.CreateStrokeStyle(&D2D1_STROKE_STYLE_PROPERTIES { startCap: D2D1_CAP_STYLE_ROUND, endCap: D2D1_CAP_STYLE_ROUND, dashCap: D2D1_CAP_STYLE_ROUND, miterLimit: 1.0, ..Default::default() }, None)?;
            Ok(Canvas { dpi: 96.0, mirror: None, chain, context, _composition: (composition, target), write, font, fine, suits: Cell::new(("", false)), brush, round })
        }
    }
    /// In pixels of the screen.
    pub fn resize(&mut self, w: i32, h: i32, dpi: f32) -> Result<()> {
        self.dpi = dpi;
        // SAFETY: no drawing target is set while the buffers change size.
        unsafe {
            self.chain.ResizeBuffers(0, w.max(1) as u32, h.max(1) as u32, Default::default(), DXGI_SWAP_CHAIN_FLAG(0))?;
            self.context.SetDpi(dpi, dpi);
        }
        Ok(())
    }

    pub fn paint(&self, back: Colour, f: impl FnOnce(&Canvas) -> Result<()>) -> Result<()> {
        // SAFETY: our own objects on their thread; the target lives until the drawing ends, whatever `f` answers.
        unsafe {
            let buffer: IDXGISurface = self.chain.GetBuffer(0)?;
            let target = self.context.CreateBitmapFromDxgiSurface(&buffer, Some(&D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: self.dpi, dpiY: self.dpi, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default() }))?;
            self.context.SetTarget(&target);
            self.context.BeginDraw();
            self.context.Clear(Some(&colour(back)));
            let done = f(self);
            let drawn = self.context.EndDraw(None, None);
            self.context.SetTarget(None);
            done.and(drawn)?;
            self.chain.Present(0, DXGI_PRESENT(0)).ok()
        }
    }
    fn with(&self, c: Colour) -> &ID2D1SolidColorBrush { unsafe { self.brush.SetColor(&colour(c)); } &self.brush }
    fn seen(&self, r: Rect) -> Rect { self.mirror.map_or(r, |w| Rect { x: w - r.x - r.w, ..r }) }
    pub fn fill(&self, r: Rect, radius: f32, c: Colour) {
        if c[3] <= 0.0 { return; }
        let r = self.seen(r);
        unsafe { self.context.FillRoundedRectangle(&rounded(r, radius), self.with(c)); }
    }
    /// A line of `width` along the inside of the edge.
    pub fn edge(&self, r: Rect, radius: f32, width: f32, c: Colour) {
        if c[3] <= 0.0 { return; }
        let r = self.seen(r);
        unsafe { self.context.DrawRoundedRectangle(&rounded(r.grow(-width / 2.0), radius - width / 2.0), self.with(c), width, None); }
    }
    /// Draws only inside `r`.
    pub fn inside(&self, r: Rect, f: impl FnOnce() -> Result<()>) -> Result<()> {
        // SAFETY: the clip ends whatever `f` answers.
        unsafe {
            self.context.PushAxisAlignedClip(&self.seen(r).d2d(), D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
            let done = f();
            self.context.PopAxisAlignedClip();
            done
        }
    }
    /// Draws everything `down` lower.
    pub fn lower(&self, down: f32, f: impl FnOnce() -> Result<()>) -> Result<()> {
        // SAFETY: the shift ends whatever `f` answers.
        unsafe {
            self.context.SetTransform(&Matrix3x2::translation(0.0, down));
            let done = f();
            self.context.SetTransform(&Matrix3x2::identity());
            done
        }
    }
    pub fn line(&self, from: (f32, f32), to: (f32, f32), width: f32, c: Colour) {
        let x = |x: f32| self.mirror.map_or(x, |w| w - x);
        unsafe { self.context.DrawLine(Vector2 { X: x(from.0), Y: from.1 }, Vector2 { X: x(to.0), Y: to.1 }, self.with(c), width, &self.round); }
    }
    /// The two strokes of a check mark around `at`, each a part from 0 to 1 of its length. It looks the same in a mirror.
    pub fn check(&self, at: (f32, f32), size: f32, (short, long): (f32, f32), width: f32, c: Colour) {
        let side = if self.mirror.is_some() { -size } else { size };
        let p = |x: f32, y: f32| (at.0 + x * side, at.1 + y * size);
        if short > 0.0 { self.line(p(-0.44, 0.04), p(-0.44 + 0.32 * short, 0.04 + 0.32 * short), width, c); }
        if long > 0.0 { self.line(p(-0.12, 0.36), p(-0.12 + 0.6 * long, 0.36 - 0.68 * long), width, c); }
    }
    pub fn shade(&self, r: Rect, radius: f32, a: f32) {
        for i in 1..=5 { let i = i as f32; self.fill(Rect { y: r.y + 1.5, ..r }.grow(i * 1.4), radius + i * 1.4, [0.0, 0.0, 0.0, 0.05 * a]); }
    }
    /// Persian or Vietnamese would get some letters from another font, and Arabic letters from two fonts do not join.
    fn font(&self, s: &str) -> PCWSTR {
        let Some(fine) = &self.fine else { return self.font };
        let has = |s: &str| s.chars().filter(|c| c.is_alphabetic()).all(|c| unsafe { fine.HasCharacter(c as u32) }.is_ok_and(|b| b.as_bool()));
        let (code, all) = crate::words::letters();
        if self.suits.get().0 != code { self.suits.set((code, has(all))); }
        if self.suits.get().1 && has(s) { FINE } else { self.font }
    }
    /// `weight` is 400 for text, 600 for titles.
    pub fn text(&self, s: &str, size: f32, weight: i32, width: f32, rtl: bool) -> Result<Text> {
        let font = self.font(s);
        let s: Vec<u16> = s.encode_utf16().collect();
        // SAFETY: static names and a text with its length.
        unsafe {
            let f = self.write.CreateTextFormat(font, None, DWRITE_FONT_WEIGHT(weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, size, w!("en-us"))?;
            f.SetReadingDirection(if rtl { DWRITE_READING_DIRECTION_RIGHT_TO_LEFT } else { DWRITE_READING_DIRECTION_LEFT_TO_RIGHT })?;
            let layout = self.write.CreateTextLayout(&s, &f, width, 100_000.0)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            Ok(Text { layout, left: m.left, w: m.width.ceil(), h: m.height, lines: m.lineCount.max(1) })
        }
    }
    pub fn draw(&self, t: &Text, x: f32, y: f32, c: Colour) {
        unsafe { self.context.DrawTextLayout(Vector2 { X: x, Y: y }, &t.layout, self.with(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT); }
    }
    /// One line in its own direction, smaller or cut short where it is wider than `most`.
    pub fn fit(&self, s: &str, size: f32, weight: i32, most: f32) -> Result<Text> {
        // A Persian sentence may begin with "Windows".
        let rtl = right_to_left(s) || crate::words::rtl() && s.split(' ').any(right_to_left);
        let mut t = self.text(s, size, weight, 10_000.0, rtl)?;
        if t.w <= most { return Ok(t); }
        let size = size * (most / t.w).max(0.82);
        t = self.text(s, size, weight, 10_000.0, rtl)?;
        let mut s = s.to_string();
        while t.w > most + 1.0 && s.pop().is_some() { t = self.text(&format!("{}…", s.trim_end()), size, weight, 10_000.0, rtl)?; }
        Ok(t)
    }
    /// Draws it with its left side at `x`, or in a mirror its right side.
    pub fn put(&self, t: &Text, x: f32, y: f32, c: Colour) { self.draw(t, self.mirror.map_or(x, |w| w - x - t.w) - t.left, y, c); }
    /// One line with its middle at `y`. Gives back its width.
    pub fn say(&self, s: &str, size: f32, weight: i32, x: f32, y: f32, c: Colour) -> Result<f32> { self.say_in(s, size, weight, x, y, f32::MAX, c) }
    pub fn say_in(&self, s: &str, size: f32, weight: i32, x: f32, y: f32, most: f32, c: Colour) -> Result<f32> {
        let t = self.fit(s, size, weight, most)?;
        self.put(&t, x, y - t.h / 2.0, c);
        Ok(t.w)
    }
    /// This part of `t`, in UTF-16 units, gets a colour of its own.
    pub fn tint(&self, t: &Text, from: u32, len: u32, c: Colour) -> Result<()> {
        unsafe { t.layout.SetDrawingEffect(&self.context.CreateSolidColorBrush(&colour(c), None)?, DWRITE_TEXT_RANGE { startPosition: from, length: len }) }
    }
}
fn colour([r, g, b, a]: Colour) -> D2D1_COLOR_F { D2D1_COLOR_F { r, g, b, a } }
fn rounded(r: Rect, radius: f32) -> D2D1_ROUNDED_RECT { let radius = radius.clamp(0.0, r.w.min(r.h).max(0.0) / 2.0); D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius } }

/// A value that swings to where it should be.
#[derive(Clone, Copy, Default)]
pub struct Spring { pub now: f32, speed: f32 }
impl Spring {
    pub fn at(now: f32) -> Spring { Spring { now, speed: 0.0 } }
    /// `pull` is how fast (radians a second), `damp` 1 is without overshoot. Small steps keep it stable after a pause.
    pub fn go(&mut self, to: f32, pull: f32, damp: f32, dt: f32) {
        let steps = (dt / 0.004).ceil().max(1.0);
        let d = dt / steps;
        for _ in 0..steps as u32 {
            self.speed += (pull * pull * (to - self.now) - 2.0 * damp * pull * self.speed) * d;
            self.now += self.speed * d;
        }
        if (to - self.now).abs() < 0.01 && self.speed.abs() < 0.05 { *self = Spring::at(to); }
    }
    #[cfg(test)]
    pub fn still(&self) -> bool { self.speed == 0.0 }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_spring_arrives_and_rests_at_any_frame_rate() {
        for dt in [0.004, 0.016, 0.1] {
            let (mut s, mut most) = (Spring::at(0.0), 0f32);
            for _ in 0..(1.0 / dt) as u32 { s.go(100.0, 24.0, 0.8, dt); most = most.max(s.now); }
            assert!(s.now == 100.0 && s.still() && most < 106.0, "{dt}: {} {most}", s.now);
        }
    }
}
