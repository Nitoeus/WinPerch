//! Programs launched from the dock: a window that opens behind the others is brought forward.

use super::*;
use std::time::{Duration, SystemTime};
use windows::Win32::System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};

/// How long to wait at most for a launched program's window.
const LAUNCH: Duration = Duration::from_secs(15);
/// From 1601, where Windows counts from, to 1970.
const TO_1970: Duration = Duration::from_secs(11_644_473_600);

pub(super) struct Launched {
    target: String,
    at: Instant,
    when: SystemTime,
    /// The foreground window at that moment.
    front: HWND,
    /// Windows it had already.
    old: Vec<isize>,
    /// Its window that has come; another is awaited only if this one was a splash screen and closed.
    came: Option<HWND>,
}

impl Dock {
    /// `front`: the window the user was in.
    pub(super) fn launch(&mut self, target: String, front: HWND) {
        let (at, when, old) = (Instant::now(), SystemTime::now(), self.windows_of(&target));
        open(&target);
        self.launched = Some(Launched { target, at, when, front, old, came: None });
    }

    /// Windows of a program, whichever screen they are on.
    fn windows_of(&self, target: &str) -> Vec<isize> {
        self.all_apps.iter().flat_map(|a| a.each()).find(|a| a.target == target).map(|a| a.windows.clone()).unwrap_or_default()
    }

    /// The launched program's window arrived. If the user switched elsewhere meanwhile, it is left alone.
    pub(super) fn check_launched(&mut self) {
        let Some(l) = &self.launched else { return };
        if l.at.elapsed() > LAUNCH {
            self.launched = None;
            return;
        }
        let new = self.windows_of(&l.target).into_iter().find(|h| !l.old.contains(h));
        let Some(h) = new.map(|h| HWND(h as _)) else { return };
        if l.came.is_some_and(|c| unsafe { IsWindowVisible(c) }.as_bool()) {
            return;
        }
        let now = unsafe { GetForegroundWindow() };
        // Something is being typed here: looked at again once that is closed.
        if now == self.hwnd && (self.scene.menu.is_some() || self.scene.facts.naming.is_some()) {
            return;
        }
        let waits = now == l.front || now == self.hwnd || now.is_invalid() || self.is_splash(now, h, l);
        if let Some(l) = &mut self.launched {
            l.came = Some(h);
        }
        if waits && now != h {
            focus::bring(h);
        }
    }

    /// Is `now` a window the launched program itself showed before `h`? One of the same process, or of a helper that began
    /// since; not one it had already and not another app on the dock.
    fn is_splash(&self, now: HWND, h: HWND, l: &Launched) -> bool {
        let id = now.0 as isize;
        if l.old.contains(&id) || self.all_apps.iter().flat_map(|a| a.each()).any(|a| a.target != l.target && a.windows.contains(&id)) {
            return false;
        }
        let pid = focus::process(now);
        // All Store apps show their windows through one process.
        let same = pid == focus::process(h) && apps::class_of(now) != "ApplicationFrameWindow";
        same || began(pid).is_some_and(|b| b >= l.when)
    }
}

/// When a process began.
fn began(pid: u32) -> Option<SystemTime> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut start, mut rest) = (FILETIME::default(), [FILETIME::default(); 3]);
        let [end, kernel, user] = &mut rest;
        let got = GetProcessTimes(p, &mut start, end, kernel, user);
        let _ = CloseHandle(p);
        got.ok()?;
        let ticks = (start.dwHighDateTime as u64) << 32 | start.dwLowDateTime as u64;
        SystemTime::UNIX_EPOCH.checked_add(Duration::from_nanos(ticks.checked_mul(100)?).checked_sub(TO_1970)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_process_that_began_since_is_told_apart() {
        let before = SystemTime::now() - Duration::from_secs(1);
        let mut child = std::process::Command::new("ping.exe").args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        let b = began(child.id()).unwrap();
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(b >= before && b <= SystemTime::now() + Duration::from_secs(1));
        assert_eq!(began(0), None);
    }

    fn dock(wires: Wires) -> Dock {
        let (tx, news) = channel();
        Dock::with(HWND::default(), None, Outbox { tx, hwnd: 0 }, news, wires)
    }

    fn app(target: &str, windows: &[HWND]) -> apps::App {
        apps::App { target: target.into(), windows: windows.iter().map(|h| h.0 as isize).collect(), ..Default::default() }
    }

    /// What `launch` leaves behind, without opening anything.
    fn launched(old: &[HWND]) -> Launched {
        Launched { target: "a.exe".into(), at: Instant::now(), when: SystemTime::now(), front: unsafe { GetForegroundWindow() }, old: old.iter().map(|h| h.0 as isize).collect(), came: None }
    }

    /// Runs on its own hidden desktop.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn only_a_new_window_comes_forward_and_not_while_typing_here() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
        let run = || unsafe {
            SetThreadDesktop(CreateDesktopW(w!("WinPerchLaunchTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap()).unwrap();
            let frame = w!("ApplicationFrameWindow");
            extern "system" fn plain(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
                unsafe { DefWindowProcW(h, m, wp, lp) }
            }
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain), lpszClassName: frame, ..Default::default() });
            let make = |class| {
                let h = CreateWindowExW(WINDOW_EX_STYLE(0), class, w!("test"), WS_OVERLAPPEDWINDOW, 100, 100, 400, 300, None, None, None, None).unwrap();
                let _ = ShowWindow(h, SW_SHOWMINNOACTIVE);
                h
            };
            let away = |h| {
                window::settle();
                IsIconic(h).as_bool()
            };
            let (old, new) = (make(w!("STATIC")), make(w!("STATIC")));
            let mut d = dock(Wires::unheard());
            d.launched = Some(launched(&[old]));
            // A fresh list comes whenever any window opens or closes anywhere.
            d.all_apps = vec![app("a.exe", &[old])];
            d.check_launched();
            assert!(away(old) && d.launched.as_ref().unwrap().came.is_none());
            d.all_apps = vec![app("a.exe", &[new, old])];
            d.scene.menu = Some(start::Menu::new(600.0, 1920.0));
            d.check_launched();
            assert!(away(new) && d.launched.as_ref().unwrap().came.is_none());
            d.scene.menu = None;
            d.check_launched();
            assert!(!away(new) && away(old) && d.launched.as_ref().unwrap().came == Some(new));

            // A splash screen of the same process gives way; an old window, another app and another Store app do not.
            let (splash, store, other) = (make(w!("STATIC")), make(frame), make(w!("STATIC")));
            d.all_apps.push(app("b.exe", &[other]));
            let gives_way = |now| d.is_splash(now, new, &launched(&[old]));
            assert!(gives_way(splash));
            assert!([old, store, other].into_iter().all(|now| !gives_way(now)));
        };
        std::thread::spawn(run).join().unwrap();
    }

    /// No window: what is asked of it is lost, only the state is looked at.
    #[test]
    fn a_shaking_hand_still_clicks_and_a_real_drag_does_not() {
        let (apps, heard) = channel();
        let mut d = dock(Wires { apps, ..Wires::unheard() });
        d.width = 1920.0;
        d.scene.apps = ["a", "b"].map(|n| apps::App { target: apps::folder_key(n), name: n.into(), pinned: true, ..Default::default() }).to_vec();
        let at = |d: &Dock, i: usize| d.layout().items.iter().find(|(_, x)| *x == Item::App(i)).unwrap().0;
        let go = |d: &mut Dock, from: f32, to: f32| {
            let y = (d.scene.style.bar_y() + BAR_H / 2.0) as isize;
            let lp = |x: f32| LPARAM(y << 16 | x as isize);
            d.on_message(WM_LBUTTONDOWN, WPARAM(0), lp(from));
            d.on_message(WM_MOUSEMOVE, WPARAM(0), lp(to));
            d.on_message(WM_LBUTTONUP, WPARAM(0), lp(to));
        };
        let (a, b) = (at(&d, 0), at(&d, 1));
        go(&mut d, a.x + 5.0, a.x + 20.0);
        assert!(d.scene.drag.is_none() && d.scene.shows(&apps::folder_key("a")));
        // A list that came during the drag was not taken: it is asked for again.
        assert!(matches!(heard.try_recv(), Ok(apps::Cmd::Refresh)));
        d.open_panel(None);
        go(&mut d, a.x + 5.0, b.x + b.w - 2.0);
        assert!(d.scene.drag.is_none() && d.scene.sheet.is_none());
        assert_eq!(d.scene.apps[1].name, "a");
    }
}
