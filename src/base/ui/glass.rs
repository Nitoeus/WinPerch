//! Glass background: a layer that blurs what is behind the window, with a drawing surface on top.

use crate::gfx::{Color, Rect};
use crate::surface::Surface;
use windows::Graphics::{IGeometrySource2D, IGeometrySource2D_Impl};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows::Win32::Foundation::{E_NOTIMPL, HWND};
use windows::Win32::Graphics::Direct2D::{ID2D1Factory, ID2D1Geometry};
use windows::Win32::Graphics::Dwm::{DWMWA_USE_HOSTBACKDROPBRUSH, DwmSetWindowAttribute};
use windows::Win32::Graphics::Direct3D11::ID3D11Device;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::System::WinRT::Graphics::Direct2D::{IGeometrySource2DInterop, IGeometrySource2DInterop_Impl};
use windows::Foundation::TimeSpan;
use windows::core::{BOOL, Interface, Ref, Result, h, implement};
use windows_numerics::{Vector2, Vector3};

/// Heights of the sound bars until sound comes, and while animation is off.
const STILL: [f32; 4] = [0.5, 0.95, 0.65, 0.8];
/// Height of a sound bar in silence.
const LOW: f32 = 0.2;

pub struct Glass {
    compositor: Compositor,
    blur: SpriteVisual,
    drawing: SpriteVisual,
    scale: f32,
    root: ContainerVisual,
    bars: Option<ContainerVisual>,
    beats: Vec<SpriteVisual>,
    shown: Option<(Rect, Color)>,
    _target: DesktopWindowTarget,
}

impl Glass {
    /// Also gives the surface to draw on.
    pub fn new(hwnd: HWND, d3d: &ID3D11Device, w: u32, h: u32, scale: f32) -> Result<(Self, Surface)> {
        unsafe {
            let on = BOOL(1);
            let _ = DwmSetWindowAttribute(hwnd, DWMWA_USE_HOSTBACKDROPBRUSH, &on as *const _ as _, size_of::<BOOL>() as u32);
            let compositor = Compositor::new()?;
            let target = compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, true)?;
            let size = Vector2 { x: w as f32, y: h as f32 };
            let root = compositor.CreateContainerVisual()?;
            let blur = compositor.CreateSpriteVisual()?;
            blur.SetSize(size)?;
            blur.SetBrush(&compositor.CreateHostBackdropBrush()?)?;
            let drawing = compositor.CreateSpriteVisual()?;
            drawing.SetSize(size)?;
            let surface = Surface::new(&compositor, d3d, w, h)?;
            drawing.SetBrush(&compositor.CreateSurfaceBrushWithSurface(&surface.shown)?)?;
            root.Children()?.InsertAtTop(&blur)?;
            root.Children()?.InsertAtTop(&drawing)?;
            target.SetRoot(&root)?;
            Ok((Self { compositor, blur, drawing, scale, root, bars: None, beats: Vec::new(), shown: None, _target: target }, surface))
        }
    }

    pub fn resize(&self, w: u32, h: u32) -> Result<()> {
        let size = Vector2 { x: w as f32, y: h as f32 };
        self.blur.SetSize(size)?;
        self.drawing.SetSize(size)
    }

    /// For a window whose background is not blurred.
    pub fn clear(&self) -> Result<()> {
        self.blur.SetIsVisible(false)
    }

    /// Fades everything out. Goes on by itself, even while the program is busy.
    pub fn leave(&self, ms: u32) -> Result<()> {
        let fade = self.compositor.CreateScalarKeyFrameAnimation()?;
        fade.InsertKeyFrame(1.0, 0.0)?;
        fade.SetDuration(TimeSpan { duration: ms as i64 * 10_000 })?;
        self.root.StartAnimation(h!("Opacity"), &fade)?;
        self.compositor.RequestCommitAsync().map(drop)
    }

    /// Limits the blur to the given shape (dip).
    pub fn shape(&self, path: &ID2D1Geometry) -> Result<()> {
        let source: IGeometrySource2D = Source(path.clone()).into();
        let geometry = self.compositor.CreatePathGeometryWithPath(&CompositionPath::Create(&source)?)?;
        let clip = self.compositor.CreateGeometricClipWithGeometry(&geometry)?;
        clip.SetScale(Vector2 { x: self.scale, y: self.scale })?;
        self.blur.SetClip(&clip)
    }

    /// Sound bars. `play` moves them without drawing a frame.
    pub fn bars(&mut self, place: Option<(Rect, Color)>) -> Result<()> {
        if self.shown == place {
            return Ok(());
        }
        self.shown = place;
        if let Some(old) = self.bars.take() {
            self.beats.clear();
            self.root.Children()?.Remove(&old)?;
        }
        let Some((r, c)) = place else { return Ok(()) };
        let (compositor, k) = (&self.compositor, self.scale);
        let group = compositor.CreateContainerVisual()?;
        group.SetOffset(Vector3 { x: r.x * k, y: r.y * k, z: 0.0 })?;
        let byte = |v: f32| (v * 255.0) as u8;
        let brush = compositor.CreateColorBrushWithColor(windows::UI::Color { A: 255, R: byte(c.0), G: byte(c.1), B: byte(c.2) })?;
        for (i, still) in STILL.into_iter().enumerate() {
            let bar = compositor.CreateSpriteVisual()?;
            bar.SetBrush(&brush)?;
            bar.SetSize(Vector2 { x: 3.0 * k, y: r.h * k })?;
            bar.SetOffset(Vector3 { x: i as f32 * 5.5 * k, y: 0.0, z: 0.0 })?;
            bar.SetCenterPoint(Vector3 { x: 0.0, y: r.h * k / 2.0, z: 0.0 })?;
            bar.SetScale(Vector3 { x: 1.0, y: still, z: 1.0 })?;
            group.Children()?.InsertAtTop(&bar)?;
            self.beats.push(bar);
        }
        self.root.Children()?.InsertAtTop(&group)?;
        self.bars = Some(group);
        Ok(())
    }

    /// Moves the sound bars, if there are any, to these heights: 0..1, deep notes first.
    pub fn play(&self, heights: [f32; 4]) {
        for (bar, h) in self.beats.iter().zip(heights) {
            // Never quite gone, so the place does not look empty in a quiet moment.
            let _ = bar.SetScale(Vector3 { x: 1.0, y: LOW + (1.0 - LOW) * h.clamp(0.0, 1.0), z: 1.0 });
        }
    }
}

#[implement(IGeometrySource2D, IGeometrySource2DInterop)]
struct Source(ID2D1Geometry);

impl IGeometrySource2D_Impl for Source_Impl {}

impl IGeometrySource2DInterop_Impl for Source_Impl {
    fn GetGeometry(&self) -> Result<ID2D1Geometry> {
        Ok(self.0.clone())
    }
    fn TryGetGeometryUsingFactory(&self, _: Ref<ID2D1Factory>) -> Result<ID2D1Geometry> {
        Err(E_NOTIMPL.into())
    }
}
