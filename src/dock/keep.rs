//! Keeps a dock open: if its window goes away while it is still wanted, it is opened again.

use crate::log;
use std::time::Duration;

pub const PAUSE: Duration = Duration::from_secs(5);

/// Runs the window until it is no longer `wanted`. Every run has its own thread: a window that ended leaves
/// nothing behind for the next one.
pub fn open(name: &str, pause: Duration, wanted: impl Fn() -> bool, run: impl Fn() -> windows::core::Result<()> + Sync) {
    while wanted() {
        match std::thread::scope(|s| s.spawn(&run).join()) {
            Ok(Ok(())) if !wanted() => return,
            Ok(Ok(())) => log::line(&format!("{name} closed unexpectedly, reopening")),
            Ok(Err(e)) => log::line(&format!("{name} closed: {e}")),
            // Do not carry on from a half-done state: the supervisor brings the taskbar back and reopens
            // everything.
            Err(_) => std::process::exit(1),
        }
        std::thread::sleep(pause);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::{self, OURS, Program};
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
    use std::time::Instant;
    use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, HDESK, SetThreadDesktop};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::w;

    struct Still;

    impl Program for Still {
        fn moving(&self) -> bool {
            false
        }
        fn frame(&mut self) {}
        fn on_message(&mut self, _: u32, _: WPARAM, _: LPARAM) {}
    }

    /// Runs on its own hidden desktop.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn only_we_can_close_it_and_it_comes_back() {
        static NOW: AtomicIsize = AtomicIsize::new(0);
        static WANTED: AtomicBool = AtomicBool::new(true);
        let desk = unsafe { CreateDesktopW(w!("WinPerchKeepTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None) }.unwrap().0 as isize;
        let keeper = std::thread::spawn(move || {
            open("test window", Duration::from_millis(20), || WANTED.load(SeqCst), || {
                unsafe { SetThreadDesktop(HDESK(desk as _)) }?;
                window::run(w!("WinPerch.KeepTest"), |hwnd| {
                    window::refuse_closing();
                    NOW.store(hwnd.0 as isize, SeqCst);
                    Ok(Box::new(Still))
                })
            })
        });
        let other_than = |old: isize| {
            let until = Instant::now() + Duration::from_secs(10);
            loop {
                let h = NOW.load(SeqCst);
                if h != old {
                    return h;
                }
                assert!(Instant::now() < until, "the window did not open");
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let send = |h: isize, msg, wp| unsafe { SendMessageTimeoutW(HWND(h as _), msg, WPARAM(wp), LPARAM(0), SMTO_ABORTIFHUNG, 3000, None) };
        let there = |h: isize| unsafe { IsWindow(Some(HWND(h as _))) }.as_bool();

        let first = other_than(0);
        send(first, WM_CLOSE, 0);
        // What Alt+F4 becomes.
        send(first, WM_SYSCOMMAND, SC_CLOSE as usize);
        assert!(there(first));
        // It goes away although it is wanted: another one comes.
        send(first, WM_CLOSE, OURS);
        let second = other_than(first);
        assert!(!there(first) && there(second));
        WANTED.store(false, SeqCst);
        send(second, WM_CLOSE, OURS);
        keeper.join().unwrap();
        assert!(!there(second));
    }
}
