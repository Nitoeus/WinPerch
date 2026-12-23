//! Tray icon: the icon in the notification area and its context menu.

use super::*;

impl App {
    pub(super) fn tray(&self, what: NOTIFY_ICON_MESSAGE) {
        unsafe {
            let mut d = NOTIFYICONDATAW { cbSize: size_of::<NOTIFYICONDATAW>() as u32, hWnd: self.hwnd, uID: 1, uFlags: NIF_ICON | NIF_MESSAGE | NIF_TIP, uCallbackMessage: WM_TRAY, ..Default::default() };
            if let Ok(m) = GetModuleHandleW(None) {
                d.hIcon = LoadIconW(Some(m.into()), PCWSTR(1 as _)).unwrap_or_default();
            }
            for (to, c) in d.szTip.iter_mut().zip("WinPerch".encode_utf16()) {
                *to = c;
            }
            let _ = Shell_NotifyIconW(what, &d);
        }
    }

    pub(super) fn tray_menu(&mut self) {
        let auto = sys::autostart();
        let rows = vec![
            Row::new(1, '\u{E721}', i18n::t("perch.tray_icon.search")).note(self.scene.hotkey),
            Row::new(5, '\u{E713}', i18n::t("perch.tray_icon.settings")),
            Row::line(),
            Row::new(2, '\u{E768}', i18n::t("perch.tray_icon.start_with_windows")).on(auto),
            Row::new(4, '\u{E90E}', i18n::t("perch.tray_icon.dock_replaces_the_windows")).on(sys::setting(dock::SETTING)),
            Row::line(),
            Row::new(3, '\u{E7E8}', i18n::t("perch.tray_icon.exit")),
        ];
        let picked = popup::ask(self.hwnd, rows, Spot::cursor());
        unsafe {
            match picked {
                1 => self.post(WM_HOTKEY, K_SEARCH as usize),
                2 => {
                    sys::set_autostart(!auto);
                    self.scene.autostart = sys::autostart();
                }
                4 => self.switch_dock(),
                5 => self.post(WM_SETTINGS, 0),
                3 => {
                    let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                }
                _ => {}
            }
        }
    }
}
