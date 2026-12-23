//! Soft shadow of the perch and the dock bar. A separate window: passes clicks to what is below.

use crate::gfx::{Gfx, Rect};
use windows::Win32::Foundation::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// How far the shadow spreads beyond the body.
pub const REACH: f32 = 36.0;
/// Light comes from above: the shadow falls this far down.
pub const DROP: f32 = 8.0;
/// Darkness and softness: a wide faint one, and a tight one that seats the body on what is behind.
const LAYERS: [(f32, f32); 2] = [(0.22, 14.0), (0.14, 5.0)];

/// The body casting the shadow.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Cast {
    pub body: Rect,
    pub radius: f32,
    /// Shoulders joining the top edge; 0 means the body stands free.
    pub shoulder: f32,
    /// 0..1
    pub strength: f32,
}

/// Darkness at distance `d` from the body's edge; negative inside. The curve of a blurred edge.
pub fn dark_at(d: f32) -> f32 {
    // A cheap approximation of the cumulative normal distribution.
    let tail = |d: f32, soft: f32| 1.0 / (1.0 + (1.702 * d / soft).exp());
    LAYERS.iter().map(|(dark, soft)| {
        // Reaches exactly zero at REACH so the shadow does not end in a line.
        let end = tail(REACH, *soft);
        dark * ((tail(d, *soft) - end) / (1.0 - end)).max(0.0)
    }).sum()
}

/// Distances of the rings a shadow is drawn with, outside in. Closer together near the edge, where it darkens
/// fastest; far out fewer are enough.
pub fn rings() -> impl Iterator<Item = f32> {
    const NEAR: i32 = 10;
    let (far, deep) = (REACH as i32, (DROP + 12.0) as i32);
    let whole = |from: i32, to: i32| (to..from).rev().map(|d| d as f32);
    whole(far + 1, NEAR + 1).chain((-2 * NEAR..=2 * NEAR).rev().map(|d| d as f32 / 2.0)).chain(whole(-NEAR, 1 - deep))
}

const CLASS: PCWSTR = w!("WinPerch.Shadow");

pub struct Shadow {
    hwnd: HWND,
    gfx: Option<Gfx>,
    last: Option<Cast>,
}

/// A window that is only seen: clicks pass to what is below it. Not valid if it could not be made.
pub fn ghost() -> HWND {
    let make = || unsafe {
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        // A second registration fails; the class already exists.
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: CLASS, ..Default::default() });
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP | WS_EX_LAYERED | WS_EX_TRANSPARENT;
        let hwnd = CreateWindowExW(style, CLASS, w!(""), WS_POPUP | WS_DISABLED, 0, 0, 10, 10, None, None, Some(module), None)?;
        SetLayeredWindowAttributes(hwnd, COLORREF(0), 255, LWA_ALPHA)?;
        windows::core::Result::Ok(hwnd)
    };
    make().unwrap_or_default()
}

/// Puts such a window right below its owner.
pub fn put_under(ghost: HWND, above: HWND) {
    if !ghost.is_invalid() {
        unsafe {
            let _ = SetWindowPos(ghost, Some(above), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

pub fn reveal(ghost: HWND, on: bool) {
    if !ghost.is_invalid() {
        unsafe {
            let _ = ShowWindow(ghost, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
    }
}

impl Shadow {
    pub fn new() -> Self {
        Self { hwnd: ghost(), gfx: None, last: None }
    }

    pub fn window(&self) -> HWND {
        self.hwnd
    }

    /// `above`: the shadow's owner; the shadow always stays below it.
    pub fn place(&mut self, above: HWND, x: i32, y: i32, w: i32, h: i32, scale: f32) {
        self.gfx = None;
        self.last = None;
        if self.hwnd.is_invalid() {
            return;
        }
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(above), x, y, w, h, SWP_NOACTIVATE);
        }
        // If it cannot be set up, only the shadow is missing.
        self.gfx = Gfx::new(self.hwnd, w as u32, h as u32, scale).ok();
        if let Some(g) = &self.gfx {
            g.no_blur();
        }
    }

    pub fn under(&self, above: HWND) {
        put_under(self.hwnd, above);
    }

    pub fn show(&self, on: bool) {
        reveal(self.hwnd, on);
    }

    /// Draws nothing if the body has not changed.
    pub fn draw(&mut self, c: Cast) {
        if self.last == Some(c) {
            return;
        }
        let Some(g) = &mut self.gfx else { return };
        g.begin();
        g.shadow(&c);
        if g.end().is_err() {
            // The graphics card was lost: the owner gets the same error and rebuilds both.
            self.gfx = None;
        }
        self.last = Some(c);
    }
}

impl Drop for Shadow {
    fn drop(&mut self) {
        self.gfx = None;
        unsafe {
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shadow_fades_smoothly_to_nothing() {
        assert_eq!(dark_at(REACH), 0.0);
        let steps: Vec<f32> = rings().map(dark_at).collect();
        // Always decreasing, and no step has a visible jump.
        assert!(steps.windows(2).all(|p| p[1] > p[0] && p[1] - p[0] < 0.012));
        assert!((0.12..0.20).contains(&dark_at(0.0)) && (0.22..0.30).contains(&dark_at(-DROP)));
    }
}
