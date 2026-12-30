//! Which app is in front: its mark on the dock, and its notifications, which count as seen.

use super::*;

impl Dock {
    /// The window that stands for what is in front: that of an app if `front` is one of its dialogs.
    pub(super) fn leader(&self, front: HWND) -> isize {
        let known = |h: &HWND| self.all_apps.iter().flat_map(|a| a.each()).any(|a| a.windows.contains(&(h.0 as isize)));
        let owner = |h: &HWND| unsafe { GetWindow(*h, GW_OWNER) }.ok();
        std::iter::successors(Some(front), owner).take(10).find(known).unwrap_or(front).0 as isize
    }

    /// The foreground app's notifications were seen, whichever screen it is on.
    pub(super) fn saw(&self) {
        let front = self.all_apps.iter().flat_map(|a| a.each()).find(|a| a.windows.contains(&self.scene.front));
        if let (None, Some(a)) = (&self.side, front) {
            let _ = self.wires.badges.send(badges::Cmd::Seen(a.ids.clone()));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};

    fn dock(wires: Wires) -> Dock {
        let (tx, news) = channel();
        Dock::with(HWND::default(), None, Outbox { tx, hwnd: 0 }, news, wires)
    }

    /// Runs on its own hidden desktop.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn a_dialog_counts_as_its_app() {
        let run = || unsafe {
            SetThreadDesktop(CreateDesktopW(w!("WinPerchFrontTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap()).unwrap();
            let make = |owner: Option<HWND>| CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("test"), WS_POPUP, 0, 0, 10, 10, owner, None, None, None).unwrap();
            let main = make(None);
            let dialog = make(Some(main));
            let question = make(Some(dialog));
            let mut d = dock(Wires::unheard());
            let app = |windows: Vec<HWND>| apps::App { target: "a.exe".into(), windows: windows.into_iter().map(|h| h.0 as isize).collect(), ..Default::default() };
            // Unknown yet: it stands for itself.
            assert_eq!(d.leader(question), question.0 as isize);
            d.all_apps = vec![app(vec![main])];
            for h in [question, dialog, main] {
                assert_eq!(d.leader(h), main.0 as isize);
            }
            // A dialog that has a place of its own on the dock.
            d.all_apps = vec![app(vec![dialog, main])];
            assert_eq!(d.leader(question), dialog.0 as isize);
            assert_eq!(d.leader(HWND::default()), 0);
        };
        std::thread::spawn(run).join().unwrap();
    }

    #[test]
    fn what_is_in_front_on_another_screen_is_seen_too() {
        let (badges, heard) = channel();
        let mut d = dock(Wires { badges, ..Wires::unheard() });
        // Each dock shows the windows of its own screen: this one is not on the main dock.
        d.own_windows = true;
        d.all_apps = vec![apps::App { target: "a.exe".into(), windows: vec![7], ids: vec!["A".into()], ..Default::default() }];
        d.scene.front = 7;
        d.saw();
        assert!(matches!(heard.try_recv(), Ok(badges::Cmd::Seen(ids)) if ids == ["A"]));
    }
}
