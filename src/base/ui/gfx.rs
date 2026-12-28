//! Direct2D + DirectComposition. One drawing surface and plain drawing helpers. If the graphics card resets,
//! `end` returns an error and the caller rebuilds `Gfx`.

use crate::glass::Glass;
use crate::image::Pixels;
use crate::shadow::{self, Cast, DROP, REACH};
use crate::surface::Surface;
use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use windows::Win32::Foundation::{HMODULE, HWND};
use windows::Win32::Graphics::Direct2D::Common::*;
use windows::Win32::Graphics::Direct2D::*;
use windows::Win32::Graphics::Direct3D::*;
use windows::Win32::Graphics::Direct3D11::*;
use windows::Win32::Graphics::DirectComposition::DCompositionWaitForCompositorClock;
use windows::Win32::Graphics::DirectWrite::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::core::{Interface, PCWSTR, Result, w};
use windows_numerics::{Matrix3x2, Vector2};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rect {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Rect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn inset(&self, d: f32) -> Self {
        Self::new(self.x + d, self.y + d, self.w - 2.0 * d, self.h - 2.0 * d)
    }
    fn d2d(&self) -> D2D_RECT_F {
        D2D_RECT_F { left: self.x, top: self.y, right: self.x + self.w, bottom: self.y + self.h }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Color(pub f32, pub f32, pub f32, pub f32);

impl Color {
    pub const fn hex(v: u32) -> Self {
        Self((v >> 16 & 255) as f32 / 255.0, (v >> 8 & 255) as f32 / 255.0, (v & 255) as f32 / 255.0, 1.0)
    }
    pub const fn a(self, a: f32) -> Self {
        Self(self.0, self.1, self.2, self.3 * a)
    }
    /// 0xRRGGBB, without its transparency.
    pub fn rgb(self) -> u32 {
        [self.0, self.1, self.2].iter().fold(0, |v, c| v << 8 | (c.clamp(0.0, 1.0) * 255.0).round() as u32)
    }
    /// Moves towards the colour `to` by `t` (0..1).
    pub fn mix(self, to: Self, t: f32) -> Self {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Self(m(self.0, to.0), m(self.1, to.1), m(self.2, to.2), self.3)
    }
    /// WCAG contrast ratio; ignores transparency.
    pub fn contrast(self, other: Self) -> f32 {
        let light = |c: Self| {
            let f = |v: f32| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) };
            0.2126 * f(c.0) + 0.7152 * f(c.1) + 0.0722 * f(c.2) + 0.05
        };
        let (a, b) = (light(self), light(other));
        a.max(b) / a.min(b)
    }
    /// Lightens (dark background) or darkens (light background) until readable on the background.
    pub fn readable_on(self, ground: Self, light: bool) -> Self {
        let end = if light { Self(0.0, 0.0, 0.0, 1.0) } else { Self(1.0, 1.0, 1.0, 1.0) };
        (0..=25).map(|i| self.mix(end, i as f32 / 25.0)).find(|c| c.contrast(ground) >= 4.6).unwrap_or(end)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub enum Align {
    Left,
    Center,
    Right,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct Font {
    /// Point size in tenths of a dip.
    size10: u32,
    weight: i32,
    align: Align,
    icon: bool,
}

impl Font {
    pub const fn new(size10: u32, weight: i32) -> Self {
        Self { size10, weight, align: Align::Left, icon: false }
    }
    pub const fn icon(size10: u32) -> Self {
        Self { size10, weight: 400, align: Align::Center, icon: true }
    }
    /// Height of the caret in a line of this size.
    pub fn caret(self) -> f32 {
        self.size10 as f32 * 0.13
    }
    pub const fn align(mut self, a: Align) -> Self {
        self.align = a;
        self
    }
}

/// The graphics driver holds ~50 MB per process; the perch and dock share one device.
#[derive(Clone)]
struct Device {
    d3d: ID3D11Device,
    d2d: ID2D1Device,
    factory: ID2D1Factory1,
    /// D2D's own lock: two windows must not touch the device at once.
    lock: ID2D1Multithread,
}

// The D3D11 device and the multithreaded D2D factory can be used from any thread.
unsafe impl Send for Device {}

static DEVICE: Mutex<Option<Device>> = Mutex::new(None);

impl Device {
    fn get() -> Result<Self> {
        let mut shared = DEVICE.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(d) = shared.as_ref().filter(|d| unsafe { d.d3d.GetDeviceRemovedReason() }.is_ok()) {
            return Ok(d.clone());
        }
        let d3d = device(D3D_DRIVER_TYPE_HARDWARE).or_else(|_| device(D3D_DRIVER_TYPE_WARP))?;
        let d = unsafe {
            // The compositor also works on the device, outside D2D's lock.
            let _ = d3d.GetImmediateContext()?.cast::<ID3D11Multithread>()?.SetMultithreadProtected(true);
            let factory: ID2D1Factory1 = D2D1CreateFactory(D2D1_FACTORY_TYPE_MULTI_THREADED, None)?;
            Self { d2d: factory.CreateDevice(&d3d.cast::<IDXGIDevice>()?)?, lock: factory.cast()?, factory, d3d }
        };
        *shared = Some(d.clone());
        Ok(d)
    }

    /// Rebuild the device after a drawing error. Leaves it alone if the other window already built a new one.
    fn forget(&self) {
        let mut shared = DEVICE.lock().unwrap_or_else(PoisonError::into_inner);
        if shared.as_ref().is_some_and(|d| d.d3d == self.d3d) {
            *shared = None;
        }
    }

    fn locked<R>(&self, f: impl FnOnce() -> R) -> R {
        unsafe {
            self.lock.Enter();
            let r = f();
            self.lock.Leave();
            r
        }
    }
}

/// Text wrapped into lines of a width. Places in it are counted in UTF-16 units.
pub struct Layout {
    text: IDWriteTextLayout,
    pub height: f32,
}

impl Layout {
    /// Draws a line through these letters.
    pub fn strike(&self, r: std::ops::Range<u32>) {
        unsafe {
            let _ = self.text.SetStrikethrough(true, DWRITE_TEXT_RANGE { startPosition: r.start, length: r.end - r.start });
        }
    }

    /// Place of the caret before this letter; its width is 0.
    pub fn caret(&self, unit: u32) -> Rect {
        let (mut x, mut y, mut m) = (0.0, 0.0, DWRITE_HIT_TEST_METRICS::default());
        unsafe {
            let _ = self.text.HitTestTextPosition(unit, false, &mut x, &mut y, &mut m);
        }
        Rect::new(x, m.top, 0.0, m.height)
    }

    /// The gap between letters closest to a place.
    pub fn at(&self, x: f32, y: f32) -> u32 {
        let (mut after, mut inside, mut m) = (Default::default(), Default::default(), DWRITE_HIT_TEST_METRICS::default());
        unsafe {
            let _ = self.text.HitTestPoint(x, y, &mut after, &mut inside, &mut m);
        }
        m.textPosition + if after.as_bool() { m.length } else { 0 }
    }

    /// Where these letters stand, line by line.
    pub fn places(&self, r: std::ops::Range<u32>) -> Vec<Rect> {
        if r.is_empty() {
            return Vec::new();
        }
        unsafe {
            let mut n = 0;
            // Asked with no room only to learn how many there are.
            let _ = self.text.HitTestTextRange(r.start, r.end - r.start, 0.0, 0.0, None, &mut n);
            let mut all = vec![DWRITE_HIT_TEST_METRICS::default(); n as usize];
            let done = self.text.HitTestTextRange(r.start, r.end - r.start, 0.0, 0.0, Some(&mut all), &mut n);
            if done.is_err() { Vec::new() } else { all.iter().map(|m| Rect::new(m.left, m.top, m.width, m.height)).collect() }
        }
    }
}

pub struct Gfx {
    device: Device,
    ctx: ID2D1DeviceContext,
    factory: ID2D1Factory1,
    surface: Surface,
    /// Where the surface starts in the pixels given for this frame.
    origin: (f32, f32),
    /// Whether this frame got its pixels.
    begun: Result<()>,
    write: IDWriteFactory,
    brush: ID2D1SolidColorBrush,
    fonts: HashMap<Font, IDWriteTextFormat>,
    images: HashMap<u64, ID2D1Bitmap1>,
    scale: f32,
    /// The wait for the next frame is over; `begin` does not wait again.
    waited: bool,
    /// Everything is drawn this much to the right and below (dip).
    moved: (f32, f32),
    /// Opacity of every drawing from here on.
    pub alpha: f32,
    glass: Glass,
    /// Glass bodies drawn this frame; the blur is limited to them.
    bodies: std::cell::RefCell<Vec<Option<ID2D1Geometry>>>,
}

impl Gfx {
    pub fn new(hwnd: HWND, w: u32, h: u32, scale: f32) -> Result<Self> {
        unsafe {
            let device = Device::get()?;
            let factory = device.factory.clone();
            let ctx = device.d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            // ClearType leaves coloured fringes on a transparent background.
            ctx.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: 1.0, g: 1.0, b: 1.0, a: 1.0 }, None)?;

            let (glass, surface) = device.locked(|| Glass::new(hwnd, &device.d3d, w, h, scale))?;
            let write = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;

            Ok(Self {
                device,
                ctx,
                factory,
                surface,
                origin: (0.0, 0.0),
                begun: Ok(()),
                write,
                brush,
                fonts: HashMap::new(),
                images: HashMap::new(),
                scale,
                waited: false,
                moved: (0.0, 0.0),
                alpha: 1.0,
                glass,
                bodies: Default::default(),
            })
        }
    }

    /// The window changed size; what was drawn is lost.
    pub fn resize(&mut self, w: u32, h: u32) -> Result<()> {
        self.device.locked(|| self.surface.resize(w, h))?;
        self.glass.resize(w, h)
    }

    /// Sound bars; None hides them.
    pub fn bars(&mut self, place: Option<(Rect, Color)>) -> Result<()> {
        self.glass.bars(place)
    }

    /// Moves the sound bars; needs no frame.
    pub fn play(&self, heights: [f32; 4]) {
        self.glass.play(heights);
    }

    /// Waits until the screen is ready for the next frame. Called before a motion is advanced, so that steps follow
    /// the screen; outside the lock, so that the other window does not stall.
    pub fn wait(&mut self) {
        if !std::mem::replace(&mut self.waited, true) {
            unsafe { DCompositionWaitForCompositorClock(None, 100) };
        }
    }

    /// Draws `f` this much to the right and below.
    pub fn shifted(&mut self, x: f32, y: f32, f: impl FnOnce(&mut Self)) {
        let before = self.moved;
        self.shift(before.0 + x, before.1 + y);
        f(self);
        self.shift(before.0, before.1);
    }

    fn shift(&mut self, x: f32, y: f32) {
        self.moved = (x, y);
        let (s, o) = (self.scale, self.origin);
        unsafe { self.ctx.SetTransform(&Matrix3x2 { m11: s, m12: 0.0, m21: 0.0, m22: s, m31: x * s + o.0, m32: y * s + o.1 }) };
    }

    /// The window goes away by fading; needs no more frames.
    pub fn leave(&self, ms: u32) -> Result<()> {
        self.glass.leave(ms)
    }

    pub fn scale(&self) -> f32 {
        self.scale
    }

    pub fn begin(&mut self) {
        self.alpha = 1.0;
        self.wait();
        self.waited = false;
        self.begun = self.aim();
        unsafe {
            self.ctx.BeginDraw();
            self.shift(0.0, 0.0);
            // The pixels around the surface belong to other windows.
            let (w, h) = self.surface.size;
            let whole = Rect::new(0.0, 0.0, w as f32 / self.scale, h as f32 / self.scale);
            self.ctx.PushAxisAlignedClip(&whole.d2d(), D2D1_ANTIALIAS_MODE_ALIASED);
            self.ctx.Clear(Some(&D2D1_COLOR_F::default()));
        }
    }

    /// Drawing goes to the pixels given for this frame from here on.
    fn aim(&mut self) -> Result<()> {
        let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default() };
        let (pixels, at) = self.device.locked(|| self.surface.begin())?;
        self.origin = (at.x as f32, at.y as f32);
        let target = unsafe { self.ctx.CreateBitmapFromDxgiSurface(&pixels, Some(&props)) };
        match target {
            Ok(t) => unsafe { self.ctx.SetTarget(&t) },
            Err(e) => {
                let _ = self.device.locked(|| self.surface.end());
                return Err(e);
            }
        }
        Ok(())
    }

    /// Ends the drawing; the pixels stay the surface's until it ends too.
    fn finish(&mut self) -> Result<()> {
        unsafe {
            self.ctx.PopAxisAlignedClip();
            let drawn = self.ctx.EndDraw(None, None);
            std::mem::replace(&mut self.begun, Ok(())).and(drawn)
        }
    }

    pub fn end(&mut self) -> Result<()> {
        // Icons must not pile up when it stays open for long.
        if self.images.len() > 160 {
            self.images.clear();
        }
        let done = self.present();
        if done.is_err() {
            self.device.forget();
        }
        done
    }

    fn present(&mut self) -> Result<()> {
        let given = self.begun.is_ok();
        let drawn = self.finish();
        unsafe { self.ctx.SetTarget(None) };
        let ended = if given { self.device.locked(|| self.surface.end()) } else { Ok(()) };
        drawn.and(ended)?;
        let bodies = self.bodies.take();
        if !bodies.is_empty() {
            self.glass.shape(&unsafe { self.factory.CreateGeometryGroup(D2D1_FILL_MODE_WINDING, &bodies)? }.cast()?)?;
        }
        Ok(())
    }

    /// Returns the drawn frame as pixels without presenting it (look tests).
    #[cfg(test)]
    pub fn finish_to_pixels(&mut self, w: u32, h: u32) -> Result<Vec<u8>> {
        unsafe {
            self.finish()?;
            let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0, bitmapOptions: D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW, ..Default::default() };
            let copy = self.ctx.CreateBitmap(D2D_SIZE_U { width: w, height: h }, None, 0, &props)?;
            let (x, y) = (self.origin.0 as u32, self.origin.1 as u32);
            let from = D2D_RECT_U { left: x, top: y, right: x + w, bottom: y + h };
            copy.CopyFromBitmap(None, &self.ctx.GetTarget()?.cast::<ID2D1Bitmap>()?, Some(&from))?;
            self.ctx.SetTarget(None);
            self.device.locked(|| self.surface.end())?;
            let map = copy.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut out = Vec::new();
            for y in 0..h {
                out.extend_from_slice(std::slice::from_raw_parts(map.bits.add((y * map.pitch) as usize), w as usize * 4));
            }
            copy.Unmap()?;
            Ok(out)
        }
    }

    fn paint(&self, c: Color) -> &ID2D1SolidColorBrush {
        unsafe { self.brush.SetColor(&D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 * self.alpha }) };
        &self.brush
    }

    pub fn fill(&self, r: Rect, radius: f32, c: Color) {
        if r.w <= 0.0 || r.h <= 0.0 {
            return;
        }
        let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
        unsafe { self.ctx.FillRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, self.paint(c)) };
    }

    /// Glass body of the perch: blurred behind, `tint` on top. If `shoulder` > 0 it joins the top edge with
    /// concave shoulders.
    pub fn body(&self, r: Rect, radius: f32, shoulder: f32, tint: Color) {
        let Ok(path) = self.outline(r, radius, shoulder) else { return };
        self.replace(|| unsafe { self.ctx.FillGeometry(&path, self.paint(tint), None) });
        self.bodies.borrow_mut().push(path.cast().ok());
    }

    /// Thinnest line along the inside of a body's edge. A body joined to the top edge has none there.
    pub fn edge(&self, r: Rect, radius: f32, shoulder: f32, c: Color) {
        let width = self.scale.floor().max(1.0) / self.scale;
        let d = width / 2.0;
        if r.w <= width || r.h <= width || c.3 <= 0.0 {
            return;
        }
        // The shoulders curve the other way: moved up, they stay the same distance from the body's edge.
        let (inner, shoulder) = if shoulder > 0.0 { (Rect::new(r.x + d, r.y - d, r.w - width, r.h), shoulder + d) } else { (r.inset(d), 0.0) };
        let Ok(path) = self.outline(inner, (radius - d).max(0.0), shoulder) else { return };
        unsafe { self.ctx.DrawGeometry(&path, self.paint(c), width, None) };
    }

    /// Replaces instead of blending over: the shadow must not show through the glass and darken it.
    fn replace(&self, draw: impl FnOnce()) {
        unsafe {
            self.ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_COPY);
            draw();
            self.ctx.SetPrimitiveBlend(D2D1_PRIMITIVE_BLEND_SOURCE_OVER);
        }
    }

    /// Soft shadow around the body; the body's own area stays empty.
    pub fn shadow(&self, c: &Cast) {
        if c.strength <= 0.0 || c.body.w <= 0.0 || c.body.h <= 0.0 {
            return;
        }
        // The shadow of a body attached to the top edge does not end at the top either.
        let up = if c.shoulder > 0.0 { 2.0 * REACH } else { 0.0 };
        let r = Rect::new(c.body.x, c.body.y + DROP - up, c.body.w, c.body.h + up);
        let black = |a: f32| Color(0.0, 0.0, 0.0, a * c.strength);
        self.replace(|| {
            // Outside in; each ring writes its own darkness over the previous one.
            for d in shadow::rings() {
                self.fill(r.inset(-d), (c.radius + d).max(0.0), black(shadow::dark_at(d)));
            }
            if let Ok(path) = self.outline(c.body, c.radius, c.shoulder) {
                unsafe { self.ctx.FillGeometry(&path, self.paint(black(0.0)), None) };
            }
        });
    }

    /// Brush running from the top of `r` to its bottom. Stops: place 0..1 and colour.
    fn gradient(&self, r: Rect, stops: &[(f32, Color)]) -> Result<ID2D1LinearGradientBrush> {
        self.gradient_to(r, (0.0, r.h), stops)
    }

    /// Brush running from the top left corner of `r` this much to the right and down.
    fn gradient_to(&self, r: Rect, (dx, dy): (f32, f32), stops: &[(f32, Color)]) -> Result<ID2D1LinearGradientBrush> {
        let stops: Vec<_> = stops.iter().map(|(position, c)| D2D1_GRADIENT_STOP { position: *position, color: D2D1_COLOR_F { r: c.0, g: c.1, b: c.2, a: c.3 * self.alpha } }).collect();
        unsafe {
            let stops = self.ctx.cast::<ID2D1RenderTarget>()?.CreateGradientStopCollection(&stops, D2D1_GAMMA_2_2, D2D1_EXTEND_MODE_CLAMP)?;
            let ends = D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES { startPoint: Vector2 { x: r.x, y: r.y }, endPoint: Vector2 { x: r.x + dx, y: r.y + dy } };
            self.ctx.CreateLinearGradientBrush(&ends, None, &stops)
        }
    }

    pub fn no_blur(&self) {
        let _ = self.glass.clear();
    }

    fn outline(&self, r: Rect, radius: f32, shoulder: f32) -> Result<ID2D1PathGeometry1> {
        let radius = radius.min(r.w / 2.0).min(r.h);
        let sh = shoulder.min(r.h - radius).max(0.0);
        unsafe {
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            let (l, t, rt, b) = (r.x, r.y, r.x + r.w, r.y + r.h);
            let v = |x: f32, y: f32| Vector2 { x, y };
            let arc = |to: Vector2, size: f32, way| {
                sink.AddArc(&D2D1_ARC_SEGMENT { point: to, size: D2D_SIZE_F { width: size, height: size }, rotationAngle: 0.0, sweepDirection: way, arcSize: D2D1_ARC_SIZE_SMALL });
            };
            let (out, inn) = (D2D1_SWEEP_DIRECTION_CLOCKWISE, D2D1_SWEEP_DIRECTION_COUNTER_CLOCKWISE);
            if shoulder > 0.0 {
                // Left open along the top: filled all the same, but `edge` draws no line there.
                sink.BeginFigure(v(rt + sh, t), D2D1_FIGURE_BEGIN_FILLED);
                arc(v(rt, t + sh), sh.max(0.01), inn);
            } else {
                let top = radius.min(r.h / 2.0);
                sink.BeginFigure(v(l, t + top), D2D1_FIGURE_BEGIN_FILLED);
                arc(v(l + top, t), top, out);
                sink.AddLine(v(rt - top, t));
                arc(v(rt, t + top), top, out);
            }
            let low = if shoulder > 0.0 { radius } else { radius.min(r.h / 2.0) };
            sink.AddLine(v(rt, b - low));
            arc(v(rt - low, b), low, out);
            sink.AddLine(v(l + low, b));
            arc(v(l, b - low), low, out);
            if shoulder > 0.0 {
                sink.AddLine(v(l, t + sh));
                arc(v(l - sh, t), sh.max(0.01), inn);
            }
            sink.EndFigure(if shoulder > 0.0 { D2D1_FIGURE_END_OPEN } else { D2D1_FIGURE_END_CLOSED });
            sink.Close()?;
            Ok(path)
        }
    }

    /// Triangle with soft corners; `dir` 1 points right, -1 left.
    pub fn triangle(&self, r: Rect, dir: f32, c: Color) {
        let draw = || -> Result<()> {
            unsafe {
                let path = self.factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                let (mid, half) = (r.x + r.w / 2.0, r.w / 2.0 * dir);
                sink.SetSegmentFlags(D2D1_PATH_SEGMENT_FORCE_ROUND_LINE_JOIN);
                sink.BeginFigure(Vector2 { x: mid - half, y: r.y }, D2D1_FIGURE_BEGIN_FILLED);
                sink.AddLine(Vector2 { x: mid + half, y: r.y + r.h / 2.0 });
                sink.AddLine(Vector2 { x: mid - half, y: r.y + r.h });
                sink.EndFigure(D2D1_FIGURE_END_CLOSED);
                sink.Close()?;
                self.ctx.FillGeometry(&path, self.paint(c), None);
                self.ctx.DrawGeometry(&path, self.paint(c), 2.0, None);
            }
            Ok(())
        };
        let _ = draw();
    }

    /// Filled with a top-to-bottom gradient between two colours.
    pub fn fade(&self, r: Rect, radius: f32, top: Color, bottom: Color) {
        let draw = || -> Result<()> {
            unsafe {
                let brush = self.gradient(r, &[(0.0, top), (1.0, bottom)])?;
                let shape = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
                self.ctx.FillRoundedRectangle(&shape, &brush);
            }
            Ok(())
        };
        let _ = draw();
    }

    /// Filled with colours following each other from left to right.
    pub fn across(&self, r: Rect, radius: f32, stops: &[(f32, Color)]) {
        if let Ok(brush) = self.gradient_to(r, (r.w, 0.0), stops) {
            let shape = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
            unsafe { self.ctx.FillRoundedRectangle(&shape, &brush) };
        }
    }

    /// Wavy line; flat if `height` is 0.
    pub fn wave(&self, from: f32, to: f32, y: f32, height: f32, width: f32, c: Color) {
        if to <= from {
            return;
        }
        let draw = || -> Result<()> {
            unsafe {
                let path = self.factory.CreatePathGeometry()?;
                let sink = path.Open()?;
                sink.BeginFigure(Vector2 { x: from, y }, D2D1_FIGURE_BEGIN_HOLLOW);
                for i in 1..=(to - from) as usize {
                    let x = from + i as f32;
                    sink.AddLine(Vector2 { x, y: y - height * ((x - from) * std::f32::consts::TAU / 18.0).sin() });
                }
                sink.EndFigure(D2D1_FIGURE_END_OPEN);
                sink.Close()?;
                self.ctx.DrawGeometry(&path, self.paint(c), width, None);
            }
            Ok(())
        };
        let _ = draw();
    }

    pub fn stroke(&self, r: Rect, radius: f32, width: f32, c: Color) {
        let r = r.inset(width / 2.0);
        let radius = radius.min(r.w / 2.0).min(r.h / 2.0);
        unsafe { self.ctx.DrawRoundedRectangle(&D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius }, self.paint(c), width, None) };
    }

    /// Blocks drawing outside the rounded rectangle `r` until `pop_clip` is called.
    pub fn push_clip(&self, r: Rect, radius: f32) {
        self.push_layer(r, radius, None);
    }

    /// Blocks drawing outside `r`; the first `top` and the last `bottom` of it fade out. Ends with `pop_clip`.
    pub fn push_soft(&self, r: Rect, top: f32, bottom: f32) {
        let solid = |a: f32| Color(0.0, 0.0, 0.0, a);
        let stops = [(0.0, solid(if top > 0.0 { 0.0 } else { 1.0 })), (top / r.h, solid(1.0)), (1.0 - bottom / r.h, solid(1.0)), (1.0, solid(if bottom > 0.0 { 0.0 } else { 1.0 }))];
        let brush = self.gradient(r, &stops).ok().and_then(|b| b.cast::<ID2D1Brush>().ok());
        self.push_layer(r, 0.0, brush);
    }

    fn push_layer(&self, r: Rect, radius: f32, soft: Option<ID2D1Brush>) {
        unsafe {
            let shape = D2D1_ROUNDED_RECT { rect: r.d2d(), radiusX: radius, radiusY: radius };
            let mask = self.factory.CreateRoundedRectangleGeometry(&shape).ok().and_then(|g| g.cast::<ID2D1Geometry>().ok());
            let layer = D2D1_LAYER_PARAMETERS1 {
                contentBounds: r.d2d(),
                geometricMask: std::mem::ManuallyDrop::new(mask),
                maskAntialiasMode: D2D1_ANTIALIAS_MODE_PER_PRIMITIVE,
                maskTransform: Matrix3x2 { m11: 1.0, m12: 0.0, m21: 0.0, m22: 1.0, m31: 0.0, m32: 0.0 },
                opacity: 1.0,
                opacityBrush: std::mem::ManuallyDrop::new(soft),
                layerOptions: D2D1_LAYER_OPTIONS1_NONE,
            };
            self.ctx.PushLayer(&layer, None);
            drop(std::mem::ManuallyDrop::into_inner(layer.geometricMask));
            drop(std::mem::ManuallyDrop::into_inner(layer.opacityBrush));
        }
    }

    pub fn pop_clip(&self) {
        unsafe { self.ctx.PopLayer() };
    }

    /// Drops a picture that will not be drawn again from the graphics card.
    pub fn forget(&mut self, id: u64) {
        self.images.remove(&id);
    }

    pub fn image(&mut self, p: &Pixels, r: Rect, radius: f32) {
        unsafe {
            if !self.images.contains_key(&p.id) {
                let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
                let size = D2D_SIZE_U { width: p.w, height: p.h };
                let Ok(b) = self.ctx.CreateBitmap(size, Some(p.bgra.as_ptr() as _), p.w * 4, &props) else { return };
                self.images.insert(p.id, b);
            }
            let bitmap = &self.images[&p.id];
            if radius > 0.0 {
                self.push_clip(r, radius);
            }
            self.ctx.DrawBitmap(bitmap, Some(&r.d2d()), self.alpha, D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC, None, None);
            if radius > 0.0 {
                self.pop_clip();
            }
        }
    }

    /// Draws a large opaque picture that keeps changing. `id` stays the same as long as its size does; only the
    /// `changed` part (left, top, right, bottom) is sent to the graphics card again. `sharp`: pixels as squares.
    pub fn canvas(&mut self, id: u64, (w, h): (u32, u32), px: &[u8], changed: Option<[u32; 4]>, r: Rect, sharp: bool) {
        unsafe {
            match (self.images.get(&id), changed) {
                (Some(b), Some([left, top, right, bottom])) => {
                    let from = &px[((top * w + left) * 4) as usize..];
                    let _ = b.CopyFromMemory(Some(&D2D_RECT_U { left, top, right, bottom }), from.as_ptr() as _, w * 4);
                }
                (Some(_), None) => {}
                (None, _) => {
                    let props = D2D1_BITMAP_PROPERTIES1 { pixelFormat: FORMAT, dpiX: 96.0, dpiY: 96.0, ..Default::default() };
                    let Ok(b) = self.ctx.CreateBitmap(D2D_SIZE_U { width: w, height: h }, Some(px.as_ptr() as _), w * 4, &props) else { return };
                    self.images.insert(id, b);
                }
            }
            let how = if sharp { D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR } else { D2D1_INTERPOLATION_MODE_HIGH_QUALITY_CUBIC };
            self.ctx.DrawBitmap(&self.images[&id], Some(&r.d2d()), self.alpha, how, None, None);
        }
    }

    /// Single line of text; shortened with "…" if it does not fit, centred vertically.
    pub fn text(&mut self, s: &str, r: Rect, font: Font, c: Color) {
        let Ok(format) = self.format(font) else { return };
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe { self.ctx.DrawText(&wide, &format, &r.d2d(), self.paint(c), D2D1_DRAW_TEXT_OPTIONS_CLIP | D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT, DWRITE_MEASURING_MODE_NATURAL) };
    }

    /// Draws `f` as if seen in a mirror standing in the middle of `r`.
    pub fn mirrored(&mut self, r: Rect, f: impl FnOnce(&mut Self)) {
        let (s, (x, y), o) = (self.scale, self.moved, self.origin);
        unsafe { self.ctx.SetTransform(&Matrix3x2 { m11: -s, m12: 0.0, m21: 0.0, m22: s, m31: (2.0 * r.x + r.w + x) * s + o.0, m32: y * s + o.1 }) };
        f(self);
        self.shift(x, y);
    }

    pub fn icon(&mut self, glyph: char, r: Rect, size10: u32, c: Color) {
        self.text(glyph.encode_utf8(&mut [0; 4]), r, Font::icon(size10), c);
    }

    pub fn width(&mut self, s: &str, font: Font) -> f32 {
        let Ok(format) = self.format(font) else { return 0.0 };
        let wide: Vec<u16> = s.encode_utf16().collect();
        let mut m = DWRITE_TEXT_METRICS::default();
        unsafe {
            if let Ok(l) = self.write.CreateTextLayout(&wide, &format, 4000.0, 100.0) {
                let _ = l.GetMetrics(&mut m);
            }
        }
        m.widthIncludingTrailingWhitespace
    }

    /// Wraps text into lines; its first `head.0` units are written with the font `head.1`.
    pub fn layout(&mut self, s: &str, width: f32, font: Font, head: (u32, Font)) -> Result<Layout> {
        let format = self.format(font)?;
        let wide: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let text = self.write.CreateTextLayout(&wide, &format, width, f32::MAX)?;
            text.SetWordWrapping(DWRITE_WORD_WRAPPING_WRAP)?;
            text.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_NEAR)?;
            text.SetTrimming(&DWRITE_TRIMMING::default(), None)?;
            let range = DWRITE_TEXT_RANGE { startPosition: 0, length: head.0 };
            text.SetFontSize(head.1.size10 as f32 / 10.0, range)?;
            text.SetFontWeight(DWRITE_FONT_WEIGHT(head.1.weight), range)?;
            let mut m = DWRITE_TEXT_METRICS::default();
            text.GetMetrics(&mut m)?;
            Ok(Layout { text, height: m.height })
        }
    }

    /// `faint`: letters written in the second colour.
    pub fn draw_layout(&self, l: &Layout, x: f32, y: f32, c: Color, faint: (&[std::ops::Range<u32>], Color)) {
        let (parts, f) = faint;
        unsafe {
            if !parts.is_empty()
                && let Ok(brush) = self.ctx.CreateSolidColorBrush(&D2D1_COLOR_F { r: f.0, g: f.1, b: f.2, a: f.3 * self.alpha }, None)
            {
                for r in parts {
                    let _ = l.text.SetDrawingEffect(&brush, DWRITE_TEXT_RANGE { startPosition: r.start, length: r.end - r.start });
                }
            } self.ctx.DrawTextLayout(Vector2 { x, y }, &l.text, self.paint(c), D2D1_DRAW_TEXT_OPTIONS_ENABLE_COLOR_FONT) };
    }

    fn format(&mut self, f: Font) -> Result<IDWriteTextFormat> {
        if let Some(t) = self.fonts.get(&f) {
            return Ok(t.clone());
        }
        let family: PCWSTR = match f {
            Font { icon: true, .. } => w!("Segoe Fluent Icons"),
            Font { size10: 200.., .. } => w!("Segoe UI Variable Display"),
            _ => w!("Segoe UI Variable Text"),
        };
        unsafe {
            let t = self.write.CreateTextFormat(family, None, DWRITE_FONT_WEIGHT(f.weight), DWRITE_FONT_STYLE_NORMAL, DWRITE_FONT_STRETCH_NORMAL, f.size10 as f32 / 10.0, w!(""))?;
            t.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            t.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)?;
            t.SetTextAlignment(match f.align {
                Align::Left => DWRITE_TEXT_ALIGNMENT_LEADING,
                Align::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                Align::Right => DWRITE_TEXT_ALIGNMENT_TRAILING,
            })?;
            if !f.icon {
                let dots = self.write.CreateEllipsisTrimmingSign(&t)?;
                t.SetTrimming(&DWRITE_TRIMMING { granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER, ..Default::default() }, &dots)?;
            }
            self.fonts.insert(f, t.clone());
            Ok(t)
        }
    }
}

const FORMAT: D2D1_PIXEL_FORMAT = D2D1_PIXEL_FORMAT { format: DXGI_FORMAT_B8G8R8A8_UNORM, alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED };

fn device(kind: D3D_DRIVER_TYPE) -> Result<ID3D11Device> {
    let mut d = None;
    // For this little drawing the driver's helper threads only waste memory.
    let flags = D3D11_CREATE_DEVICE_BGRA_SUPPORT | D3D11_CREATE_DEVICE_PREVENT_INTERNAL_THREADING_OPTIMIZATIONS;
    unsafe { D3D11CreateDevice(None, kind, HMODULE::default(), flags, None, D3D11_SDK_VERSION, Some(&mut d), None, None)? };
    d.ok_or_else(|| windows::Win32::Foundation::E_FAIL.into())
}
