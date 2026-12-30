//! The capsule with the live text. It never takes the keyboard, and the mouse goes through it, except for a click to copy.
use windows::{Win32::{Foundation::{HMODULE, HWND, LPARAM, LRESULT, POINT, WPARAM}, Graphics::{Direct2D::{Common::{D2D_RECT_F, D2D1_ALPHA_MODE_PREMULTIPLIED, D2D1_COLOR_F, D2D1_PIXEL_FORMAT}, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE, D2D1_BITMAP_OPTIONS_CANNOT_DRAW, D2D1_BITMAP_OPTIONS_TARGET, D2D1_BITMAP_PROPERTIES1, D2D1_DEVICE_CONTEXT_OPTIONS_NONE, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, D2D1_ELLIPSE, D2D1_ROUNDED_RECT, D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE, D2D1CreateDevice, ID2D1DeviceContext, ID2D1SolidColorBrush}, Direct3D::D3D_DRIVER_TYPE_WARP, Direct3D11::{D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice}, DirectComposition::{DCompositionCreateDevice, IDCompositionDevice, IDCompositionTarget}, DirectWrite::{DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_READING_DIRECTION_LEFT_TO_RIGHT, DWRITE_READING_DIRECTION_RIGHT_TO_LEFT, DWRITE_TEXT_METRICS, DWRITE_TEXT_RANGE, DWriteCreateFactory, IDWriteFactory, IDWriteTextFormat}, Dxgi::{Common::{DXGI_ALPHA_MODE_PREMULTIPLIED, DXGI_FORMAT_B8G8R8A8_UNORM, DXGI_SAMPLE_DESC}, DXGI_PRESENT, DXGI_SWAP_CHAIN_DESC1, DXGI_SWAP_CHAIN_FLAG, DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL, DXGI_USAGE_RENDER_TARGET_OUTPUT, IDXGIAdapter, IDXGIDevice, IDXGIFactory2, IDXGISurface, IDXGISwapChain1}, Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromWindow}}, System::LibraryLoader::GetModuleHandleW, UI::{HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI}, WindowsAndMessaging::*}}, core::{Interface, Result, w}};
use windows_numerics::Vector2;

/// Sizes in units of 1/96 inch. The window is larger than the capsule and otherwise empty.
const WIDTH: f32 = 760.0;
const HEIGHT: f32 = 150.0;
const ABOVE_TASKBAR: f32 = 48.0;
const TEXT_WIDTH: f32 = 640.0;
const LINES: f32 = 3.0;
const PAD: f32 = 22.0;
const DOT: f32 = 34.0;
const SHORTEST: f32 = 52.0;
/// Sent to the window given to `Overlay::new` when the capsule is clicked.
pub const CLICKED: u32 = WM_APP + 10;

#[derive(Default, Clone, PartialEq)]
pub struct Scene { pub sure: String, pub unsure: String, pub level: f32, pub listening: bool, pub warning: bool }

pub struct Overlay { window: HWND, dpi: f32, chain: IDXGISwapChain1, context: ID2D1DeviceContext, _composition: (IDCompositionDevice, IDCompositionTarget), write: IDWriteFactory, format: IDWriteTextFormat, brush: ID2D1SolidColorBrush, dim: ID2D1SolidColorBrush, size: [f32; 2], level: f32, shown: Option<Scene>, clickable: bool }

fn colour(r: f32, g: f32, b: f32, a: f32) -> D2D1_COLOR_F { D2D1_COLOR_F { r, g, b, a } }

/// Arabic, Hebrew and their relatives: the first letter with a direction decides for the whole text.
pub fn right_to_left(s: &str) -> bool {
    s.chars().find(|c| c.is_alphabetic()).is_some_and(|c| matches!(c as u32, 0x590..=0x8ff | 0xfb1d..=0xfdff | 0xfe70..=0xfeff | 0x1e800..=0x1efff))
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
        // SAFETY: the objects are used on this thread only; every pointer is to a local that outlives its call.
        unsafe {
            let me = GetModuleHandleW(None)?;
            let class = w!("TinyDictationCapsule");
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: me.into(), lpszClassName: class, hCursor: LoadCursorW(None, IDC_HAND)?, ..Default::default() });
            let window = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT, class, w!("TinyDictation"), WS_POPUP, 0, 0, 1, 1, None, None, Some(me.into()), None)?;
            match Self::build(window, owner, near) {
                Ok(o) => Ok(o),
                Err(e) => { let _ = DestroyWindow(window); Err(e) }
            }
        }
    }
    unsafe fn build(window: HWND, owner: HWND, near: HWND) -> Result<Overlay> {
        // SAFETY: see `new`.
        unsafe {
            SetWindowLongPtrW(window, GWLP_USERDATA, owner.0 as isize);
            SetLayeredWindowAttributes(window, Default::default(), 255, LWA_ALPHA)?;
            let mut d3d = None;
            // Drawn by the processor: the graphics card needs 200 ms to wake up, this 10, and the capsule is small.
            // shortcut: fine for flat shapes; measure again when the glass shader comes.
            D3D11CreateDevice(None, D3D_DRIVER_TYPE_WARP, HMODULE::default(), D3D11_CREATE_DEVICE_BGRA_SUPPORT, None, D3D11_SDK_VERSION, Some(&mut d3d), None, None)?;
            let dxgi: IDXGIDevice = d3d.ok_or(windows::core::Error::from_thread())?.cast()?;
            let context = D2D1CreateDevice(&dxgi, None)?.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            context.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            context.SetAntialiasMode(D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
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
            let format = write.CreateTextFormat(w!("Segoe UI"), None, DWRITE_FONT_WEIGHT_NORMAL, DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, 18.0, w!("en-us"))?;
            let brush = context.CreateSolidColorBrush(&colour(1.0, 1.0, 1.0, 1.0), None)?;
            let dim = context.CreateSolidColorBrush(&colour(1.0, 1.0, 1.0, 0.62), None)?;
            let mut o = Overlay { window, dpi: 96.0, chain, context, _composition: (composition, target), write, format, brush, dim, size: [SHORTEST; 2], level: 0.0, shown: None, clickable: false };
            o.place(near)?;
            Ok(o)
        }
    }
    /// Moves to the screen of `near` and starts again as a small drop.
    pub fn place(&mut self, near: HWND) -> Result<()> {
        self.set_clickable(false);
        // SAFETY: plain calls with our own objects and locals. No drawing target is set while the buffers change size.
        unsafe {
            let screen = MonitorFromWindow(near, MONITOR_DEFAULTTOPRIMARY);
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            GetMonitorInfoW(screen, &mut info).ok()?;
            let (mut x, mut y) = (96, 96);
            let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut x, &mut y);
            self.dpi = x as f32;
            let (w, h) = (self.px(WIDTH), self.px(HEIGHT));
            self.chain.ResizeBuffers(0, w as u32, h as u32, Default::default(), DXGI_SWAP_CHAIN_FLAG(0))?;
            self.context.SetDpi(self.dpi, self.dpi);
            let area = info.rcWork;
            SetWindowPos(self.window, Some(HWND_TOPMOST), (area.left + area.right - w) / 2, area.bottom - h - self.px(ABOVE_TASKBAR), w, h, SWP_NOACTIVATE)?;
        }
        (self.size, self.level, self.shown) = ([SHORTEST; 2], 0.0, None);
        Ok(())
    }
    fn px(&self, v: f32) -> i32 { (v * self.dpi / 96.0).round() as i32 }

    /// Draws when something changed. `smooth` is off for people who told Windows to show no animations.
    pub fn show(&mut self, s: &Scene, smooth: bool) -> Result<()> {
        let level = if s.listening { s.level.sqrt().min(1.0) } else { 0.0 };
        self.level += (level - self.level) * if level > self.level { 0.6 } else { 0.15 };
        // SAFETY: our own objects on their thread; the layout and the target live until the drawing ends.
        unsafe {
            let text: Vec<u16> = s.sure.encode_utf16().chain(s.unsure.encode_utf16()).collect();
            let rtl = right_to_left(&s.sure) || s.sure.is_empty() && right_to_left(&s.unsure);
            self.format.SetReadingDirection(if rtl { DWRITE_READING_DIRECTION_RIGHT_TO_LEFT } else { DWRITE_READING_DIRECTION_LEFT_TO_RIGHT })?;
            let layout = self.write.CreateTextLayout(&text, &self.format, TEXT_WIDTH, 10_000.0)?;
            let start = s.sure.encode_utf16().count() as u32;
            layout.SetDrawingEffect(&self.dim, DWRITE_TEXT_RANGE { startPosition: start, length: text.len() as u32 - start })?;
            let mut m = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut m)?;
            let line = m.height / m.lineCount.max(1) as f32;
            let (tw, th) = (m.width.ceil(), m.height.min(line * LINES));
            let want = if text.is_empty() { [SHORTEST; 2] } else { [PAD + DOT + tw + PAD, (th + 26.0).max(SHORTEST)] };
            let before = self.size;
            for (now, want) in self.size.iter_mut().zip(want) { *now = if smooth && (want - *now).abs() > 0.5 { *now + (want - *now) * 0.3 } else { want }; }
            if self.shown.as_ref().is_some_and(|o| Scene { level: 0.0, ..o.clone() } == Scene { level: 0.0, ..s.clone() }) && before == self.size && self.level < 0.004 { return Ok(()); }

            let [w, h] = self.size;
            let (left, top) = ((WIDTH - w) / 2.0, HEIGHT - h - 4.0);
            let buffer: IDXGISurface = self.chain.GetBuffer(0)?;
            let target = self.context.CreateBitmapFromDxgiSurface(&buffer, Some(&D2D1_BITMAP_PROPERTIES1 { pixelFormat: D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED }, dpiX: self.dpi, dpiY: self.dpi, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default() }))?;
            let c = &self.context;
            c.SetTarget(&target);
            c.BeginDraw();
            c.Clear(Some(&colour(0.0, 0.0, 0.0, 0.0)));
            let shape = D2D1_ROUNDED_RECT { rect: D2D_RECT_F { left, top, right: left + w, bottom: top + h }, radiusX: SHORTEST / 2.0, radiusY: SHORTEST / 2.0 };
            self.brush.SetColor(&colour(0.07, 0.075, 0.09, 0.94));
            c.FillRoundedRectangle(&shape, &self.brush);
            self.brush.SetColor(&colour(1.0, 1.0, 1.0, 0.16 + 0.3 * self.level));
            c.DrawRoundedRectangle(&shape, &self.brush, 1.2, None);
            // the light that hears you, on the side where the text begins
            let middle = SHORTEST / 2.0;
            let x = if text.is_empty() { left + w / 2.0 } else if rtl { left + w - middle } else { left + middle };
            let y = top + h / 2.0;
            let lamp = |r: f32| D2D1_ELLIPSE { point: Vector2 { X: x, Y: y }, radiusX: r, radiusY: r };
            let (r, g, b) = if s.warning { (1.0, 0.72, 0.3) } else if s.listening { (0.35, 0.86, 0.72) } else { (0.62, 0.66, 0.74) };
            self.brush.SetColor(&colour(r, g, b, 0.22));
            c.FillEllipse(&lamp(6.0 + 9.0 * self.level), &self.brush);
            self.brush.SetColor(&colour(r, g, b, 1.0));
            c.FillEllipse(&lamp(4.5 + 2.5 * self.level), &self.brush);
            if !text.is_empty() {
                // the last lines; older ones have gone up. The text ends where the capsule does while that still grows.
                let from = if rtl { left + PAD } else { left + PAD + DOT - 4.0 };
                let clip = D2D_RECT_F { left: from - 4.0, top: top + (h - th) / 2.0, right: (from + w - PAD * 2.0 - DOT + 8.0).max(from), bottom: top + (h + th) / 2.0 };
                c.PushAxisAlignedClip(&clip, D2D1_ANTIALIAS_MODE_PER_PRIMITIVE);
                self.brush.SetColor(&colour(1.0, 1.0, 1.0, 1.0));
                let x = if rtl { from + w - PAD * 2.0 - DOT - TEXT_WIDTH } else { from };
                c.DrawTextLayout(Vector2 { X: x, Y: clip.bottom - m.height }, &layout, &self.brush, D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT);
                c.PopAxisAlignedClip();
            }
            let drawn = c.EndDraw(None, None);
            c.SetTarget(None);
            drawn?;
            self.chain.Present(0, DXGI_PRESENT(0)).ok()?;
            if self.shown.is_none() { let _ = ShowWindow(self.window, SW_SHOWNOACTIVATE); }
        }
        self.shown = Some(s.clone());
        Ok(())
    }
    pub fn hide(&mut self) {
        self.set_clickable(false);
        self.shown = None;
        // SAFETY: our own window.
        unsafe { let _ = ShowWindow(self.window, SW_HIDE); }
    }
    /// Takes clicks while the mouse is on the capsule itself; the empty rest of the window never does.
    pub fn clickable_under_mouse(&mut self) {
        let mut p = POINT::default();
        let mut r = Default::default();
        // SAFETY: both calls write into locals.
        unsafe { let _ = GetCursorPos(&mut p); let _ = GetWindowRect(self.window, &mut r); }
        let (w, h) = (self.px(self.size[0]), self.px(self.size[1]));
        self.set_clickable((p.x - (r.left + r.right) / 2).abs() <= w / 2 && p.y <= r.bottom && p.y >= r.bottom - h - self.px(4.0));
    }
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
    use super::right_to_left;
    #[test]
    fn the_first_letter_decides_the_direction() {
        for s in ["سلام Claude", "123 سلام", "\"واخا\""] { assert!(right_to_left(s), "{s}"); }
        for s in ["Claude كود", "git", "", "12"] { assert!(!right_to_left(s), "{s}"); }
    }
}
