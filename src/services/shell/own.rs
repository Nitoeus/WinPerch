//! Programs that come with WinPerch. Each runs from the same exe in a process of its own: while closed it takes no
//! memory, and trouble in one does not reach the dock. The start menu, search and dock show them like any app.

use crate::image::Pixels;
use crate::window::{ASKING, NOT_ASKING, WM_ASKING};
use crate::{commands, editor, focus, i18n, log, packed, sys};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, WAIT_OBJECT_0, WPARAM};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, FindWindowExW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_CLOSE};
use windows::core::{PCWSTR, w};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Own {
    Calculator,
    Paint,
    Notes,
    Pictures,
    Clock,
    Snip,
}

pub const ALL: [Own; 6] = [Own::Calculator, Own::Paint, Own::Notes, Own::Pictures, Own::Clock, Own::Snip];

/// Class of the window of a note that stands on the desktop.
pub const STICKY: PCWSTR = w!("WinPerch.Note");
/// Class of the window of a text file, which belongs to the notes.
pub const TEXT_FILE: PCWSTR = w!("WinPerch.TextFile");
/// What the exe is started with to open only those.
pub const NOTES_ON_DESK: &str = "--notes-on-desk";

impl Own {
    /// What the dock and start menu keep for it, in place of a path.
    pub fn target(self) -> &'static str {
        match self {
            Own::Calculator => "winperch:calculator",
            Own::Paint => "winperch:paint",
            Own::Notes => "winperch:notes",
            Own::Pictures => "winperch:pictures",
            Own::Clock => "winperch:clock",
            Own::Snip => "winperch:snip",
        }
    }

    /// What the exe is started with.
    pub fn option(self) -> &'static str {
        match self {
            Own::Calculator => "--calculator",
            Own::Paint => "--paint",
            // With the id of a note, or a text file from Explorer.
            Own::Notes => "--notes",
            // Explorer starts it so too, with a picture: see installer.iss.
            Own::Pictures => "--pictures",
            Own::Clock => "--clock",
            Own::Snip => "--snip",
        }
    }

    /// Class of its window; also its id in the Windows taskbar.
    pub fn class(self) -> PCWSTR {
        match self {
            Own::Calculator => w!("WinPerch.Calculator"),
            Own::Paint => w!("WinPerch.Paint"),
            Own::Notes => w!("WinPerch.Notes"),
            Own::Pictures => w!("WinPerch.Pictures"),
            Own::Clock => w!("WinPerch.Clock"),
            Own::Snip => w!("WinPerch.Snip"),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Own::Calculator => i18n::t("shell.own.calculator"),
            Own::Paint => i18n::t("shell.own.paint"),
            Own::Notes => i18n::t("shell.own.notes"),
            Own::Pictures => i18n::t("shell.own.pictures"),
            Own::Clock => i18n::t("shell.own.clock"),
            Own::Snip => i18n::t("shell.own.snip"),
        }
    }

    /// Its name where it stands among the others only.
    pub fn short_name(self) -> &'static str {
        self.name().trim_start_matches("WinPerch ")
    }

    /// Everything the search finds it by.
    pub fn words(self) -> String {
        let more = match self {
            Own::Calculator => i18n::t("shell.own.calculator_words"),
            Own::Paint => i18n::t("shell.own.paint_words"),
            Own::Notes => i18n::t("shell.own.notes_words"),
            Own::Pictures => i18n::t("shell.own.pictures_words"),
            Own::Clock => i18n::t("shell.own.clock_words"),
            Own::Snip => i18n::t("shell.own.snip_words"),
        };
        format!("{} {more}", self.name())
    }

    pub fn icon(self, side: u32) -> Option<Arc<Pixels>> {
        let png: &[u8] = match self {
            Own::Calculator => include_bytes!("../../../assets/calculator.png"),
            Own::Paint => include_bytes!("../../../assets/paint.png"),
            Own::Notes => include_bytes!("../../../assets/notes.png"),
            Own::Pictures => include_bytes!("../../../assets/pictures.png"),
            Own::Clock => include_bytes!("../../../assets/clock.png"),
            Own::Snip => include_bytes!("../../../assets/snip.png"),
        };
        packed::decode_square(png, side).inspect_err(|e| log::line(&format!("could not read the icon of {self:?}: {e}"))).ok()
    }

    pub fn of_target(target: &str) -> Option<Self> {
        ALL.into_iter().find(|o| o.target() == target)
    }

    pub fn of_option(option: &str) -> Option<Self> {
        ALL.into_iter().find(|o| o.option() == option)
    }

    pub fn of_class(class: &str) -> Option<Self> {
        let is = |c: PCWSTR| unsafe { c.to_string() }.is_ok_and(|c| c == class);
        ALL.into_iter().find(|o| is(o.class())).or_else(|| is(TEXT_FILE).then_some(Own::Notes))
    }
}

/// Top-level windows of a class.
pub fn windows_of(class: PCWSTR) -> impl Iterator<Item = HWND> {
    let mut last = None;
    std::iter::from_fn(move || {
        last = unsafe { FindWindowExW(None, last, class, None) }.ok();
        last
    })
}

/// Starts this exe once more.
pub fn start(args: &[&str]) {
    if let Err(e) = std::env::current_exe().and_then(|exe| Command::new(exe).args(args).spawn()) {
        log::line(&format!("could not open {args:?}: {e}"));
    }
}

/// Opens this note in the notes.
pub fn open_note(id: u64) {
    start(&[Own::Notes.option(), &id.to_string()]);
}

/// Opens this picture in paint.
pub fn paint(path: &std::path::Path) {
    start(&[Own::Paint.option(), &path.to_string_lossy()]);
}

/// Opens one of these, a command or anything else.
pub fn launch(target: String) {
    if let Some(o) = Own::of_target(&target) {
        return start(&[o.option()]);
    }
    if let (file, Some(options)) = commands::parts(&target) {
        return sys::run(file.into(), options.into(), false);
    }
    sys::open(target, false);
}

/// Closes them all. One with something unsaved asks the user first, and that is waited for. False if one stays open.
pub fn close_all() -> bool {
    let classes: Vec<PCWSTR> = ALL.into_iter().map(Own::class).chain([STICKY, TEXT_FILE]).collect();
    let running: Vec<Running> = classes.iter().flat_map(|c| windows_of(*c)).filter_map(Running::of).collect();
    // A picture being drawn on lives in the program it was opened from: that one closes after it.
    close(&[editor::CLASS]) && close(&classes) && running.iter().all(Running::ended)
}

/// Tells the windows of these classes to close and waits for what the user says. False if one stays.
fn close(classes: &[PCWSTR]) -> bool {
    /// One that was answered closes a moment later.
    const SOON: Duration = Duration::from_secs(1);
    /// One from an older version does not say whether it waits for an answer.
    const UNTOLD: Duration = Duration::from_secs(30);
    let send = |h: HWND, msg: u32| unsafe {
        let mut answer = 0;
        SendMessageTimeoutW(h, msg, WPARAM(0), LPARAM(0), SMTO_ABORTIFHUNG, 3000, Some(&mut answer));
        answer as isize
    };
    let there = || classes.iter().flat_map(|c| windows_of(*c));
    unsafe {
        // The question has to come forward.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    there().collect::<Vec<_>>().into_iter().for_each(|h| _ = send(h, WM_CLOSE));
    let mut since = Instant::now();
    loop {
        let said: Vec<isize> = there().collect::<Vec<_>>().into_iter().map(|h| send(h, WM_ASKING)).collect();
        if said.is_empty() {
            return true;
        }
        if said.contains(&ASKING) {
            since = Instant::now();
        } else if since.elapsed() > if said.contains(&NOT_ASKING) { SOON } else { UNTOLD } {
            return false;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A process of ours. Its file is in use until it has ended, which is a little after its window has closed.
struct Running(HANDLE);

impl Running {
    fn of(h: HWND) -> Option<Self> {
        unsafe { OpenProcess(PROCESS_SYNCHRONIZE, false, focus::process(h)) }.ok().map(Self)
    }

    fn ended(&self) -> bool {
        unsafe { WaitForSingleObject(self.0, 5000) == WAIT_OBJECT_0 }
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_is_found_by_what_names_it() {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
        for o in ALL {
            let class = unsafe { o.class().to_string() }.unwrap();
            assert_eq!([Own::of_target(o.target()), Own::of_option(o.option()), Own::of_class(&class)], [Some(o); 3]);
            let icon = o.icon(48).unwrap();
            // Round corners: see-through at the corner, solid in the middle.
            assert!(icon.bgra[3] == 0 && icon.bgra[(24 * 48 + 24) * 4 + 3] == 255);
        }
        assert_eq!(Own::of_class("WinPerch.TextFile"), Some(Own::Notes));
        assert_eq!((Own::of_target("winperch"), Own::of_option("--ui")), (None, None));
    }

    /// Real windows on a hidden desktop. Each has something unsaved and stands for the user too: some time after the
    /// question it is answered with leaving or staying.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn closing_waits_for_the_answer_of_the_user() {
        use crate::window::{self, Program};
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, HDESK, SetThreadDesktop};
        use windows::Win32::UI::WindowsAndMessaging::{KillTimer, PostMessageW, SetTimer, WM_TIMER};
        const THINKING_MS: u32 = 1500;
        struct Unsaved(HWND, bool);
        impl Program for Unsaved {
            fn moving(&self) -> bool {
                false
            }
            fn frame(&mut self) {}
            fn on_message(&mut self, msg: u32, _: WPARAM, _: LPARAM) {
                match msg {
                    WM_CLOSE => unsafe {
                        window::asking(true);
                        SetTimer(Some(self.0), 1, THINKING_MS, None);
                    },
                    WM_TIMER => unsafe {
                        let _ = KillTimer(Some(self.0), 1);
                        window::asking(false);
                        window::ask_before_closing(!self.1);
                        if self.1 {
                            let _ = PostMessageW(Some(self.0), WM_CLOSE, WPARAM(0), LPARAM(0));
                        }
                    },
                    _ => {}
                }
            }
        }
        let desk = unsafe { CreateDesktopW(w!("WinPerchClosingTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None) }.unwrap().0 as isize;
        let enter = move || unsafe { SetThreadDesktop(HDESK(desk as _)) }.unwrap();
        let open = move |stay: bool, leaves: bool| {
            let (there, go) = std::sync::mpsc::channel();
            std::thread::spawn(move || {
                enter();
                let make = |hwnd: HWND| {
                    window::ask_before_closing(true);
                    there.send(hwnd.0 as isize).unwrap();
                    Ok(Box::new(Unsaved(hwnd, leaves)) as Box<dyn Program>)
                };
                window::run(if stay { w!("WinPerch.StayTest") } else { w!("WinPerch.LeaveTest") }, make).unwrap();
            });
            go.recv().unwrap()
        };
        std::thread::spawn(move || {
            enter();
            let (first, second) = (open(false, true), open(false, true));
            assert_ne!(first, second);
            let t = Instant::now();
            assert!(close(&[w!("WinPerch.LeaveTest")]) && t.elapsed() > Duration::from_millis(THINKING_MS as u64 - 100));
            assert_eq!(windows_of(w!("WinPerch.LeaveTest")).count(), 0);
            // Nothing is open.
            assert!(close(&[w!("WinPerch.LeaveTest")]));
            // The user goes on with it: it is still there, and the one who asked is told.
            let h = open(true, false);
            assert!(!close(&[w!("WinPerch.StayTest")]));
            assert_eq!(windows_of(w!("WinPerch.StayTest")).map(|h| h.0 as isize).collect::<Vec<_>>(), [h]);
        })
        .join()
        .unwrap();
    }
}
