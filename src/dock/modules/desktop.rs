//! Thin line at the far right: click to show the desktop, click again to bring the windows back.
//! Something dragged that waits on it shows the desktop too, so it can be dropped there.

use super::{Facts, Module};
use crate::gfx::{Gfx, Rect};
use crate::log;
use crate::i18n;
use crate::theme::Theme;
use windows::Win32::System::Com::{CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows::Win32::UI::Shell::{IShellDispatch4, Shell};

pub const NAME: &str = "desktop";

pub struct Desktop;

impl Module for Desktop {
    fn name(&self) -> &'static str {
        NAME
    }

    fn width(&self, _: &Facts) -> Option<f32> {
        Some(14.0)
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, _: &Facts, _: bool) {
        g.fill(Rect::new(r.x + (r.w - 3.0) / 2.0, r.y + (r.h - 18.0) / 2.0, 3.0, 18.0), 1.5, t.veil.a(0.35));
    }

    fn label(&self, _: &Facts, _: f32) -> String {
        i18n::t("dock.modules.desktop.show_desktop").into()
    }

    fn click(&self) -> Option<&'static str> {
        show();
        None
    }
}

/// On its own thread so the dock does not freeze if Explorer is busy.
pub fn show() {
    // Tests must not minimise the user's windows.
    if !cfg!(test) {
        std::thread::spawn(toggle);
    }
}

/// Asks Explorer for what Win+D does.
fn toggle() {
    unsafe {
        let ready = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let done = CoCreateInstance::<_, IShellDispatch4>(&Shell, None, CLSCTX_ALL).and_then(|s| s.ToggleDesktop());
        if let Err(e) = done {
            log::line(&format!("could not show the desktop: {e}"));
        }
        if ready {
            CoUninitialize();
        }
    }
}
