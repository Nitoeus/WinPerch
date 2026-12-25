//! Bars standing on the dock that move with the sound. A separate window like the shadow, so clicks pass to what
//! is below; Windows' compositor stretches the bars and the dock itself is not drawn again.

pub mod look;

use crate::bands::Levels;
use crate::gfx::{Color, Rect};
use crate::shadow;
use crate::theme::Theme;
use look::{Look, Paint, TALLEST};
use windows::UI::Composition::Desktop::DesktopWindowTarget;
use windows::UI::Composition::*;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::WinRT::Composition::ICompositorDesktopInterop;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Interface, Result};
use windows_numerics::{Vector2, Vector3};

/// A bar's colour from its foot to its top.
struct Tint {
    foot: CompositionColorGradientStop,
    top: CompositionColorGradientStop,
    brush: CompositionLinearGradientBrush,
}

struct Stage {
    compositor: Compositor,
    group: ContainerVisual,
    bars: Vec<SpriteVisual>,
    /// One for all bars, or one for each in the rainbow.
    tints: Vec<Tint>,
    _target: DesktopWindowTarget,
}

pub struct Wave {
    hwnd: HWND,
    stage: Option<Stage>,
    scale: f32,
    look: Look,
    /// The dock bar the bars were made for.
    fitted: Option<(Rect, f32)>,
    /// Their colour and that of text they were painted for.
    painted: Option<(Color, Color)>,
    still: bool,
}

impl Wave {
    pub fn new() -> Self {
        Self { hwnd: shadow::ghost(), stage: None, scale: 1.0, look: Look::now(), fitted: None, painted: None, still: true }
    }

    /// `foot`: screen line the bars stand on; `above`: the dock, which stays over them.
    pub fn place(&mut self, above: HWND, x: i32, foot: i32, w: i32, scale: f32) {
        (self.stage, self.fitted, self.painted, self.still, self.scale) = (None, None, None, true, scale);
        if self.hwnd.is_invalid() {
            return;
        }
        let h = (TALLEST * scale).ceil() as i32;
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(above), x, foot - h, w, h, SWP_NOACTIVATE);
        }
        // If it cannot be set up, only the bars are missing.
        self.stage = Stage::new(self.hwnd).inspect_err(|e| crate::log::line(&format!("could not set up the sound bars: {e}"))).ok();
    }

    pub fn under(&self, above: HWND) {
        shadow::put_under(self.hwnd, above);
    }

    pub fn show(&self, on: bool) {
        shadow::reveal(self.hwnd, on);
    }

    /// Follows the dock bar's width, the theme and the user's choices.
    pub fn fit(&mut self, bar: Rect, radius: f32, t: &Theme) {
        let Some(s) = &mut self.stage else { return };
        let look = Look::now();
        if self.fitted != Some((bar, radius)) || self.look != look {
            (self.fitted, self.look, self.painted, self.still) = (Some((bar, radius)), look, None, true);
            let _ = s.build(&look, &look.places(bar, radius), self.scale);
        }
        let colors = (look.color(t, 0, 1), t.ink);
        if self.painted != Some(colors) {
            self.painted = Some(colors);
            let _ = s.paint(&look, t);
        }
    }

    pub fn play(&mut self, levels: &Levels) {
        let Some(s) = &self.stage else { return };
        let still = levels.iter().all(|v| *v < 0.01);
        if still && self.still {
            return;
        }
        if still != self.still {
            let _ = s.group.SetIsVisible(!still);
            self.still = still;
        }
        for (i, b) in s.bars.iter().enumerate() {
            let _ = b.SetScale(Vector3 { x: 1.0, y: self.look.level(levels, i, s.bars.len()), z: 1.0 });
        }
    }
}

impl Drop for Wave {
    fn drop(&mut self) {
        self.stage = None;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

impl Tint {
    fn new(compositor: &Compositor) -> Result<Self> {
        let brush = compositor.CreateLinearGradientBrush()?;
        brush.SetStartPoint(Vector2 { x: 0.0, y: 1.0 })?;
        brush.SetEndPoint(Vector2 { x: 0.0, y: 0.0 })?;
        let (foot, top) = (compositor.CreateColorGradientStop()?, compositor.CreateColorGradientStop()?);
        top.SetOffset(1.0)?;
        brush.ColorStops()?.Append(&foot)?;
        brush.ColorStops()?.Append(&top)?;
        Ok(Self { foot, top, brush })
    }
}

impl Stage {
    fn new(hwnd: HWND) -> Result<Self> {
        let compositor = Compositor::new()?;
        let target = unsafe { compositor.cast::<ICompositorDesktopInterop>()?.CreateDesktopWindowTarget(hwnd, true)? };
        let group = compositor.CreateContainerVisual()?;
        group.SetIsVisible(false)?;
        target.SetRoot(&group)?;
        Ok(Self { compositor, group, bars: Vec::new(), tints: Vec::new(), _target: target })
    }

    fn paint(&self, look: &Look, t: &Theme) -> Result<()> {
        let byte = |v: f32| (v * 255.0).round() as u8;
        let with = |c: Color, a: f32| windows::UI::Color { A: byte(a), R: byte(c.0), G: byte(c.1), B: byte(c.2) };
        for (i, tint) in self.tints.iter().enumerate() {
            let c = look.color(t, i, self.tints.len());
            tint.foot.SetColor(with(c, look.solid.0))?;
            tint.top.SetColor(with(c, look.solid.1))?;
        }
        Ok(())
    }

    fn build(&mut self, look: &Look, places: &[f32], k: f32) -> Result<()> {
        self.group.SetIsVisible(false)?;
        let all = self.group.Children()?;
        all.RemoveAll()?;
        self.bars.clear();
        let tints = if look.paint == Paint::Rainbow { places.len() } else { 1 };
        self.tints = (0..tints).map(|_| Tint::new(&self.compositor)).collect::<Result<_>>()?;
        let (h, floor) = (look.height * k, (TALLEST * k).ceil());
        for (x, tint) in places.iter().zip(self.tints.iter().cycle()) {
            let bar = self.compositor.CreateSpriteVisual()?;
            bar.SetBrush(&tint.brush)?;
            // Whole pixels, or some bars would look thicker than others.
            bar.SetSize(Vector2 { x: (look.width * k).round().max(1.0), y: h })?;
            bar.SetOffset(Vector3 { x: (x * k).round(), y: floor - h, z: 0.0 })?;
            bar.SetCenterPoint(Vector3 { x: 0.0, y: h, z: 0.0 })?;
            bar.SetScale(Vector3 { x: 1.0, y: 0.0, z: 1.0 })?;
            all.InsertAtTop(&bar)?;
            self.bars.push(bar);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bands::BANDS;

    /// Runs on a window that is never shown.
    #[test]
    #[ignore]
    fn the_compositor_takes_the_bars() {
        let _ = unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED) };
        let _queue = crate::window::glass_queue().unwrap();
        let (t, bar) = (crate::theme::theme(true), Rect::new(0.0, 0.0, 600.0, 48.0));
        let mut w = Wave::new();
        w.place(HWND::default(), 0, 200, 900, 1.5);
        let s = w.stage.as_mut().unwrap();
        for paint in [Paint::Rainbow, Paint::Plain, Paint::Own, Paint::Accent] {
            let look = Look { paint, ..Look::now() };
            s.build(&look, &look.places(bar, 14.0), 1.5).unwrap();
            s.paint(&look, &t).unwrap();
            assert_eq!(s.tints.len(), if paint == Paint::Rainbow { s.bars.len() } else { 1 });
        }
        w.fit(bar, 14.0, &t);
        w.play(&[0.5; BANDS]);
        assert!(!w.still && w.stage.as_ref().unwrap().bars[3].Scale().unwrap().y == 0.5);
        let began = std::time::Instant::now();
        (0..100).for_each(|i| w.play(&[0.2 + i as f32 / 200.0; BANDS]));
        println!("one picture of {} bars: {:?}", w.stage.as_ref().unwrap().bars.len(), began.elapsed() / 100);
        w.play(&[0.0; BANDS]);
        assert!(w.still);
    }
}
