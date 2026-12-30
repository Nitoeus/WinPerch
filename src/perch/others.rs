//! Perches of other screens: each is a window on its own thread. Services such as music, sound and clipboard
//! are those of the main perch; the list and timer change on all of them together.
//!
//! The main perch stays on even if not shown on its screen: shortcuts and services are on it.

use super::{App, SIDE};
use crate::service::{News, Outbox};
use crate::sides::{Screen, screens};
use crate::{audio, badges, brightness, clips, log, media, notes, radios, stats, sys, window};
use std::sync::atomic::{AtomicIsize, Ordering::SeqCst};
use std::sync::mpsc::Sender;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, PostMessageW, WM_CLOSE};

/// Channels to the main perch's services.
#[derive(Clone)]
pub struct Wires {
    pub media: Sender<media::Cmd>,
    pub audio: Sender<audio::Cmd>,
    /// That of the main screen; the perches of other screens have their own.
    pub bright: Sender<brightness::Cmd>,
    pub radio: Sender<radios::Cmd>,
    pub clip: Sender<clips::Cmd>,
    pub notes: Sender<notes::Cmd>,
    pub badges: Sender<badges::Cmd>,
    pub stats: Sender<stats::Cmd>,
}

struct Seat {
    /// Name of the screen: `\\.\DISPLAY2`.
    screen: String,
    /// None until its window opens.
    out: Option<Outbox>,
}

struct Hub {
    open: bool,
    main: Option<Outbox>,
    seats: Vec<Seat>,
}

static HUB: Mutex<Hub> = Mutex::new(Hub { open: false, main: None, seats: Vec::new() });

fn hub() -> MutexGuard<'static, Hub> {
    HUB.lock().unwrap_or_else(|e| e.into_inner())
}

fn key(screen: &str) -> String {
    format!("perch-screen:{}", screen.trim_start_matches("\\\\.\\"))
}

pub fn set(screen: &str, on: bool) {
    sys::set_number(&key(screen), on as u32);
}

/// In screen order (is it main, saved choice): which ones have the perch? On the main screen if none.
fn pick(all: &[(bool, Option<u32>)]) -> Vec<bool> {
    let wanted: Vec<bool> = all.iter().map(|(main, saved)| saved.map_or(*main, |v| v != 0)).collect();
    if wanted.contains(&true) { wanted } else { all.iter().map(|s| s.0).collect() }
}

pub fn on_screens(all: &[Screen]) -> Vec<bool> {
    pick(&all.iter().map(|s| (s.main, sys::number(&key(&s.name)))).collect::<Vec<_>>())
}

/// Is the perch shown on this screen (None: main screen)?
pub fn shown(side: Option<&str>) -> bool {
    let all = screens();
    let on = on_screens(&all);
    all.iter().zip(on).find(|(s, _)| side.map_or(s.main, |n| !s.main && s.name == n)).map_or(side.is_none(), |(_, on)| on)
}

/// Opens missing perches. A closed perch leaves by itself when its page closes.
pub fn sync(main: &Outbox, wires: &Wires) {
    let all = screens();
    let on = on_screens(&all);
    let mut hub = hub();
    (hub.open, hub.main) = (true, Some(main.clone()));
    for (s, _) in all.into_iter().zip(on).filter(|(s, on)| *on && !s.main) {
        if !hub.seats.iter().any(|x| x.screen == s.name) {
            hub.seats.push(Seat { screen: s.name.clone(), out: None });
            let wires = wires.clone();
            std::thread::spawn(move || live(s.name, wires));
        }
    }
}

/// Lifetime of a side perch: until its screen is removed or it is turned off.
fn live(screen: String, wires: Wires) {
    let run = || {
        window::run(SIDE, |hwnd| {
            let (mut app, out) = App::side(hwnd, screen.clone(), wires.clone());
            app.start();
            joined(&screen, out);
            Ok(Box::new(app))
        })
    };
    loop {
        {
            // Checking and releasing the slot is a single step: a perch reopened in between must not be
            // left stranded.
            let wanted = shown(Some(&screen));
            let mut hub = hub();
            if !wanted || !hub.open {
                return hub.seats.retain(|s| s.screen != screen);
            }
        }
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(run)) {
            Ok(Ok(())) => {}
            Ok(Err(e)) => {
                log::line(&format!("perch of screen {screen} closed: {e}"));
                std::thread::sleep(Duration::from_secs(5));
            }
            // Do not carry on from a half-done state: the supervisor reopens everything clean.
            Err(_) => std::process::exit(1),
        }
    }
}

/// The side perch's window is ready: it gets news, the main perch sends it what it knows.
fn joined(screen: &str, out: Outbox) {
    let mut hub = hub();
    if !hub.open {
        return post(out.hwnd, WM_CLOSE, 0);
    }
    if let Some(m) = &hub.main {
        m.send(News::Joined(out.clone()));
    }
    if let Some(s) = hub.seats.iter_mut().find(|s| s.screen == screen) {
        s.out = Some(out);
    }
}

/// The side perch's window is closing.
pub fn left(screen: &str) {
    if let Some(s) = hub().seats.iter_mut().find(|s| s.screen == screen) {
        s.out = None;
    }
}

/// Forwards news from services to the side perches too.
pub fn share(n: &News) {
    use News::*;
    if matches!(n, Media(_) | Volume { .. } | Mic(_) | Mixer(_) | Radios { .. } | Clip(_) | Kept(_) | Notes(_) | Counts(_) | Stats(_) | Update(_)) {
        for o in hub().seats.iter().filter_map(|s| s.out.as_ref()) {
            o.send(n.clone());
        }
    }
}

/// Passes a change on one perch to the others.
pub fn pass(from: HWND, n: News) {
    let hub = hub();
    for out in hub.main.iter().chain(hub.seats.iter().filter_map(|s| s.out.as_ref())).filter(|o| o.hwnd != from.0 as isize) {
        out.send(n.clone());
    }
}

pub fn tell(msg: u32, wp: usize) {
    hub().seats.iter().filter_map(|s| s.out.as_ref()).for_each(|o| post(o.hwnd, msg, wp));
}

fn post(hwnd: isize, msg: u32, wp: usize) {
    unsafe {
        let _ = PostMessageW(Some(HWND(hwnd as _)), msg, WPARAM(wp), LPARAM(0));
    }
}

/// Search and settings open on the screen with the cursor. If a side perch is there, sends it the news and
/// returns true. `away`: the main perch is not shown; opens a side perch wherever the cursor is.
pub fn hand_over(msg: u32, wp: usize, away: bool) -> bool {
    let mut p = POINT::default();
    let here = unsafe {
        let _ = GetCursorPos(&mut p);
        MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST)
    };
    let name = screens().into_iter().find(|s| s.handle == here).map(|s| s.name);
    let hub = hub();
    let ready = || hub.seats.iter().filter_map(|s| Some((&s.screen, s.out.as_ref()?.hwnd)));
    let to = ready().find(|(s, _)| Some(*s) == name.as_ref()).or_else(|| ready().next().filter(|_| away));
    to.map(|(_, h)| post(h, msg, wp)).is_some()
}

pub const MIXER: usize = 0;
pub const NOTES: usize = 1;
pub const STATS: usize = 2;

/// The last perch following a shared service. A closing page stops the service only if it is still its own:
/// a page just opened on another screen must not go blind. True if it should be stopped.
pub fn watch(who: HWND, what: usize, on: bool) -> bool {
    static OWNER: [AtomicIsize; 3] = [const { AtomicIsize::new(0) }; 3];
    let me = who.0 as isize;
    if on {
        OWNER[what].store(me, SeqCst);
    }
    !on && OWNER[what].compare_exchange(me, 0, SeqCst, SeqCst).is_ok()
}

/// Closes them all and briefly waits for them to finish.
pub fn close() {
    hub().open = false;
    tell(WM_CLOSE, 0);
    let until = Instant::now() + Duration::from_secs(1);
    while !hub().seats.is_empty() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_perch_is_always_somewhere() {
        assert_eq!(pick(&[(true, None), (false, None)]), [true, false]);
        assert_eq!(pick(&[(true, None), (false, Some(1))]), [true, true]);
        assert_eq!(pick(&[(true, Some(0)), (false, Some(1))]), [false, true]);
        // The second screen was removed or all were turned off.
        assert_eq!(pick(&[(true, Some(0))]), [true]);
        assert_eq!(pick(&[(false, Some(0)), (true, Some(0))]), [false, true]);
    }
}
