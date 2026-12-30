//! Background services: each runs on its own thread. A service that fails or panics restarts with growing
//! back-off; the perch is not affected.

use crate::log;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::mpsc::Sender;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RO_INIT_SINGLETHREADED, RO_INIT_TYPE, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_NEWS: u32 = WM_APP + 1;

#[derive(Clone)]
pub enum News {
    Media(Option<crate::media::Media>),
    Volume { level: f32, muted: bool },
    Mic(Option<bool>),
    Mixer(crate::mixer::Mixer),
    /// How loud each pitch of the playing sound is.
    Spectrum(crate::bands::Levels),
    Brightness(Option<f32>),
    /// `network`: the Wi-Fi network this computer is on.
    Radios { wifi: Option<bool>, network: Option<String>, bluetooth: Option<bool> },
    Clip(crate::clips::Clip),
    /// Clipboard items pinned earlier, read from disk.
    Kept(Vec<crate::clips::Clip>),
    Apps(Vec<crate::apps::App>),
    Tray(Vec<crate::tray::Icon>),
    Net(crate::net::Net),
    Desktops(crate::desks::State),
    Wifi(crate::wifi::State),
    Notes(crate::notes::State),
    /// Unseen notification counts of apps.
    Counts(crate::badges::Counts),
    /// A file is dragged over the perch: can it be converted? None: it left.
    Dragged(Option<bool>),
    Dropped(Vec<std::path::PathBuf>),
    /// Something is dragged over the dock: the cursor's position on screen, can it be pinned? None: it left.
    Pinning(Option<((i32, i32), bool)>),
    /// Shell paths of what was dropped on the dock.
    Pinned(Vec<String>),
    Converting { job: u64, part: f32 },
    Converted { job: u64, outcome: crate::convert::Outcome },
    /// Screenshot ready; None if cancelled, an error if it could not be taken.
    Shot(Result<Option<crate::shot::Shot>, ()>),
    /// Colour picked from the screen.
    Color(Result<Option<crate::picker::Picked>, ()>),
    Stats(crate::stats::Snapshot),
    /// Is there a newer WinPerch, how far is its download?
    Update(crate::update::State),
    /// Between perches: a side perch opened, the list, clipboard or timer changed, a reminder fired.
    Joined(Outbox),
    Tasks(Vec<crate::tasks::Task>),
    Clips(Vec<crate::clips::Clip>),
    Timer(crate::perch::view::TimerState),
    Say { icon: char, title: String, ms: u32, target: Option<crate::perch::view::Goal> },
    /// more: nothing sure among them yet; the files are still being listed.
    Hits { query: u64, hits: Vec<crate::search::Hit>, more: bool },
    /// Programs and recent files of the start menu.
    Catalog { query: u64, all: crate::search::Catalog },
}

/// One-way channel from services to the UI. Sending wakes the UI.
#[derive(Clone)]
pub struct Outbox {
    pub tx: Sender<News>,
    pub hwnd: isize,
}

impl Outbox {
    /// False if the receiving window has closed.
    pub fn send(&self, n: News) -> bool {
        let heard = self.tx.send(n).is_ok();
        if heard {
            unsafe {
                let _ = PostMessageW(Some(HWND(self.hwnd as _)), WM_NEWS, WPARAM(0), LPARAM(0));
            }
        }
        heard
    }
}

/// If `body` returns Ok the service is done; on error or panic it is called again.
pub fn spawn(name: &'static str, body: impl FnMut() -> windows::core::Result<()> + Send + 'static) {
    start(name, RO_INIT_MULTITHREADED, body);
}

/// Like `spawn`, for a service that asks the shell for icons: Windows reads those of web shortcuts, such as Steam
/// games, only on a single-threaded apartment and gives a blank page elsewhere.
pub fn spawn_single(name: &'static str, body: impl FnMut() -> windows::core::Result<()> + Send + 'static) {
    start(name, RO_INIT_SINGLETHREADED, body);
}

fn start(name: &'static str, apartment: RO_INIT_TYPE, mut body: impl FnMut() -> windows::core::Result<()> + Send + 'static) {
    let run = move || {
        unsafe {
            let _ = RoInitialize(apartment);
        }
        let mut wait = Duration::from_millis(500);
        loop {
            let began = Instant::now();
            match catch_unwind(AssertUnwindSafe(&mut body)) {
                Ok(Ok(())) => return,
                Ok(Err(e)) => log::line(&format!("{name}: {e}")),
                Err(_) => log::line(&format!("{name}: panicked, restarting")),
            }
            if began.elapsed() > Duration::from_secs(60) {
                wait = Duration::from_millis(500);
            }
            std::thread::sleep(wait);
            wait = (wait * 2).min(Duration::from_secs(60));
        }
    };
    if let Err(e) = std::thread::Builder::new().name(name.into()).stack_size(512 * 1024).spawn(run) {
        log::line(&format!("{name}: could not start thread: {e}"));
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn restarts_after_panic_and_error() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut n = 0;
        super::spawn("test", move || {
            n += 1;
            tx.send(n).unwrap();
            match n {
                1 => panic!("on purpose"),
                2 => Err(windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL)),
                _ => Ok(()),
            }
        });
        let got: Vec<i32> = rx.iter().collect();
        assert_eq!(got, [1, 2, 3]);
    }
}
