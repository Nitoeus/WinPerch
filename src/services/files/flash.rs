//! White light that shines in from the edges of what was just taken and fades: tells that the screenshot is done.
//! Clicks pass through it, it never takes the focus and does not appear in screenshots.

use super::shot::Canvas;
use crate::{log, sys};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BLENDFUNCTION};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

const CLASS: PCWSTR = w!("WinPerch.Flash");
/// Seconds it takes to light up and to fade.
const RISE: f32 = 0.06;
const FADE: f32 = 0.5;
/// How long it stays when animations are off.
const STILL: Duration = Duration::from_millis(250);
/// Strength right at the edge.
const PEAK: f32 = 0.85;

/// Lights up the edges of these places. Does not wait for it to end.
pub(super) fn show(places: Vec<RECT>) {
    let run = move || play(&places).unwrap_or_else(|e| log::line(&format!("could not show that the screenshot was taken: {e}")));
    if let Err(e) = std::thread::Builder::new().name("flash".into()).spawn(run) {
        log::line(&format!("could not show that the screenshot was taken: {e}"));
    }
}

/// One lit place; the window goes with it.
struct Light {
    hwnd: HWND,
}

impl Drop for Light {
    fn drop(&mut self) {
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

impl Light {
    fn new(at: RECT) -> Result<Self> {
        let glow = glow(at)?;
        unsafe {
            let module: HINSTANCE = GetModuleHandleW(None)?.into();
            // A second registration fails; the class already exists.
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: CLASS, ..Default::default() });
            let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED | WS_EX_TRANSPARENT;
            let hwnd = CreateWindowExW(style, CLASS, w!(""), WS_POPUP | WS_DISABLED, at.left, at.top, at.right - at.left, at.bottom - at.top, None, None, Some(module), None)?;
            let light = Self { hwnd };
            // Another picture taken right after this one stays clean.
            let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            let (to, size, from) = (POINT { x: at.left, y: at.top }, SIZE { cx: at.right - at.left, cy: at.bottom - at.top }, POINT::default());
            UpdateLayeredWindow(hwnd, None, Some(&to), Some(&size), Some(glow.dc), Some(&from), COLORREF(0), Some(&blend(0.0)), ULW_ALPHA)?;
            let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            Ok(light)
        }
    }

    /// Windows keeps the picture it was given; only the strength changes, which costs next to nothing.
    fn shine(&self, strength: f32) -> Result<()> {
        unsafe { UpdateLayeredWindow(self.hwnd, None, None, None, None, None, COLORREF(0), Some(&blend(strength)), ULW_ALPHA) }
    }
}

fn blend(strength: f32) -> BLENDFUNCTION {
    BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: (strength * 255.0) as u8, AlphaFormat: AC_SRC_ALPHA as u8 }
}

fn play(places: &[RECT]) -> Result<()> {
    let lights = places.iter().map(|r| Light::new(*r)).collect::<Result<Vec<_>>>()?;
    if !sys::animated() {
        lights.iter().try_for_each(|l| l.shine(0.7))?;
        std::thread::sleep(STILL);
        return Ok(());
    }
    let start = Instant::now();
    while let Some(strength) = strength(start.elapsed().as_secs_f32() * sys::tempo()) {
        lights.iter().try_for_each(|l| l.shine(strength))?;
        unsafe {
            let mut msg = MSG::default();
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                DispatchMessageW(&msg);
            }
            // Waits for the next frame; if it cannot, it must not spin.
            if DwmFlush().is_err() {
                std::thread::sleep(Duration::from_millis(15));
            }
        }
    }
    Ok(())
}

/// How strong it is `t` seconds after the start; None once it is over.
fn strength(t: f32) -> Option<f32> {
    if t < RISE {
        return Some(t / RISE);
    }
    let left = 1.0 - (t - RISE) / FADE;
    (left > 0.0).then_some(left * left)
}

/// White, strongest at the edges, gone a little way in.
fn glow(at: RECT) -> Result<Canvas> {
    let (w, h) = ((at.right - at.left) as usize, (at.bottom - at.top) as usize);
    let deep = (w.min(h) as f32 / 9.0).clamp(12.0, 160.0);
    // What is left dark along one direction.
    let dark = |n: usize| -> Vec<f32> {
        let from_edge = |i: usize| i.min(n - 1 - i) as f32;
        (0..n).map(|i| 1.0 - PEAK * (1.0 - from_edge(i) / deep).max(0.0).powi(3)).collect()
    };
    let (across, down) = (dark(w), dark(h));
    let mut c = Canvas::new(at)?;
    for (row, y) in c.pixels_mut().chunks_exact_mut(w * 4).zip(&down) {
        for (p, x) in row.chunks_exact_mut(4).zip(&across) {
            // The colour is already multiplied by the transparency: for white all four are the same.
            p.fill(((1.0 - x * y) * 255.0) as u8);
        }
    }
    Ok(c)
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};

    const AT: RECT = RECT { left: 0, top: 0, right: 960, bottom: 540 };

    #[test]
    fn it_lights_up_fades_and_ends() {
        assert_eq!((strength(0.0), strength(RISE)), (Some(0.0), Some(1.0)));
        assert!(strength(0.2) > strength(0.4) && strength(RISE + FADE).is_none());
    }

    #[test]
    fn only_the_edges_are_lit() {
        let c = glow(AT).unwrap();
        let at = |x: usize, y: usize| c.pixels()[(y * 960 + x) * 4 + 3];
        assert!(at(0, 270) > 200 && at(959, 270) > 200 && at(480, 0) > 200 && at(480, 539) > 200);
        assert_eq!(at(480, 270), 0);
        // A selection may be a single pixel.
        assert!(glow(RECT { left: 5, top: 5, right: 6, bottom: 6 }).is_ok());
    }

    /// The real windows, on their own hidden desktop.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn it_plays_without_taking_the_focus() {
        std::thread::spawn(|| unsafe {
            let desk = CreateDesktopW(w!("WinPerchFlashTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            let light = Light::new(AT).unwrap();
            light.shine(1.0).unwrap();
            assert!(IsWindowVisible(light.hwnd).as_bool() && GetForegroundWindow() != light.hwnd);
            assert!(crate::focus::is_overlay(light.hwnd));
            drop(light);
            let start = Instant::now();
            play(&[AT, RECT { left: 100, top: 100, right: 300, bottom: 200 }]).unwrap();
            assert!(start.elapsed() < Duration::from_secs(2));
            assert!(FindWindowW(CLASS, None).is_err());
        })
        .join()
        .unwrap();
    }

    /// How it looks at its strongest, over a made-up screen: target/screens/flash.png
    #[test]
    #[ignore = "writes images into target/screens"]
    fn flash_screen() {
        let light = glow(AT).unwrap();
        let px: Vec<u8> = light.pixels().chunks_exact(4).enumerate().flat_map(|(i, p)| {
            let (x, y) = (i % 960, i / 960);
            let ground = if (200..760).contains(&x) && (110..430).contains(&y) { [58, 48, 44] } else { [110 - (y / 9) as u8, 60, 30 + (x / 16) as u8] };
            let over = |c: u8| p[3] + (c as u32 * (255 - p[3] as u32) / 255) as u8;
            [over(ground[0]), over(ground[1]), over(ground[2]), 255]
        }).collect();
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
        std::fs::create_dir_all("target/screens").unwrap();
        std::fs::write("target/screens/flash.png", crate::packed::encode_png(960, 540, &px).unwrap()).unwrap();
    }
}
