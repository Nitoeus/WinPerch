//! Screenshots: takes one now or in a few seconds, and lists the last ones to edit, copy or read.

mod recent;
mod view;

use super::files;
use super::frame::{Frame, WM_MOUSELEAVE};
use crate::options::{self, Opt};
use crate::own::Own;
use crate::service::{News, Outbox, WM_NEWS};
use crate::shot::{self, What};
use crate::window::{self, Program, WM_PICTURES};
use crate::{clips, editor, focus, i18n, keys, log, ocr, perch, picker, sides, sys};
use recent::{File, Look, Reader, WM_LOOK};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, channel};
use view::{DELAYS, Part, RECENT, Scene};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

const T_NOTE: usize = 1;
const T_COUNT: usize = 2;
const NOTE_MS: u32 = 2500;

pub struct Snip {
    frame: Frame,
    /// What takes, edits and reads pictures tells its end through this.
    out: Outbox,
    news: Receiver<News>,
    reader: Reader,
    dir: PathBuf,
    all: Vec<(File, Look)>,
    picked: usize,
    screens: usize,
    /// Index in `DELAYS`.
    delay: usize,
    /// What is waited for, and the seconds left.
    count: Option<(What, u32)>,
    /// The screen is being looked at; this window and the perch stay out of the picture.
    busy: bool,
    hover: Option<Part>,
    down: Option<Part>,
    note: Option<String>,
}

impl Snip {
    pub fn new(hwnd: HWND) -> Result<Self> {
        let s = Self::with(Frame::new(hwnd, Own::Snip, |_| view::SIZE, None)?, &shot::folder());
        s.frame.show();
        Ok(s)
    }

    fn with(frame: Frame, dir: &Path) -> Self {
        let (tx, news) = channel();
        let out = Outbox { tx, hwnd: frame.hwnd.0 as isize };
        let reader = Reader::start(frame.hwnd);
        let mut s = Self { frame, out, news, reader, dir: dir.into(), all: Vec::new(), picked: 0, screens: 1, delay: 0, count: None, busy: false, hover: None, down: None, note: None };
        s.refresh();
        s
    }

    /// Looks at the folder and the displays again; pictures already read are kept.
    fn refresh(&mut self) {
        self.screens = sides::sorted().len();
        let chosen = self.chosen().cloned();
        let mut old = std::mem::take(&mut self.all);
        for file in recent::newest(&self.dir, RECENT) {
            // One that could not be read may have been half written.
            let known = old.iter().position(|(f, look)| *f == file && !matches!(look, Look::Failed)).map(|i| old.swap_remove(i));
            self.all.push(known.unwrap_or_else(|| {
                self.reader.read(file.clone());
                (file, Look::Reading)
            }));
        }
        old.iter().for_each(|(_, look)| self.forget(look));
        self.picked = chosen.and_then(|c| self.all.iter().position(|(f, _)| f.path == c)).unwrap_or(0);
        self.frame.dirty = true;
    }

    fn forget(&mut self, look: &Look) {
        if let (Some(g), Look::Ready(p)) = (&mut self.frame.gfx, look) {
            g.forget(p.id);
        }
    }

    /// Small pictures the reader finished.
    fn received(&mut self) {
        while let Ok((file, look)) = self.reader.got.try_recv() {
            // Gone from the list meanwhile, or read twice.
            if let Some(place) = self.all.iter_mut().find(|(f, l)| *f == file && matches!(l, Look::Reading)) {
                place.1 = look;
            }
        }
        self.frame.dirty = true;
    }

    fn chosen(&self) -> Option<&PathBuf> {
        self.all.get(self.picked).map(|(f, _)| &f.path)
    }

    fn say(&mut self, text: &str) {
        self.note = Some(text.into());
        self.frame.dirty = true;
        unsafe { SetTimer(Some(self.frame.hwnd), T_NOTE, NOTE_MS, None) };
    }

    fn stop(&self, timer: usize) {
        unsafe {
            let _ = KillTimer(Some(self.frame.hwnd), timer);
        }
    }

    /// This window and the perch leave the pictures taken of the screen, or come back to them.
    fn in_pictures(&mut self, on: bool) {
        self.busy = !on;
        unsafe {
            let _ = SetWindowDisplayAffinity(self.frame.hwnd, if on { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE });
        }
        window::tell(perch::CLASS, WM_PICTURES, on as usize);
    }

    /// Now, or after the chosen delay.
    fn shoot(&mut self, what: What) {
        match DELAYS[self.delay] {
            0 => self.look(|out| shot::start(what, out)),
            secs => {
                self.count = Some((what, secs));
                unsafe { SetTimer(Some(self.frame.hwnd), T_COUNT, 1000, None) };
            }
        }
    }

    /// `start`: begins something that looks at the screen; false if something else already does.
    fn look(&mut self, start: impl FnOnce(Outbox) -> bool) {
        self.in_pictures(false);
        if !start(self.out.clone()) {
            self.in_pictures(true);
        }
    }

    fn second_passed(&mut self) {
        self.frame.dirty = true;
        match self.count {
            Some((what, left)) if left > 1 => self.count = Some((what, left - 1)),
            Some((what, _)) => {
                self.give_up();
                self.look(|out| shot::start(what, out));
            }
            None => self.stop(T_COUNT),
        }
    }

    fn give_up(&mut self) {
        self.count = None;
        self.stop(T_COUNT);
    }

    fn on_news(&mut self, n: News) {
        if matches!(n, News::Shot(_) | News::Color(_)) {
            self.in_pictures(true);
            focus::bring(self.frame.hwnd);
        }
        match n {
            News::Shot(Ok(Some(s))) => {
                self.refresh();
                self.picked = self.all.iter().position(|(f, _)| f.path == s.path).unwrap_or(0);
                if !s.copied {
                    self.say(i18n::t("perch.news.saved_not_copied"));
                }
            }
            News::Color(Ok(Some(c))) => self.say(&c.words()),
            News::Shot(Err(())) | News::Color(Err(())) => self.say(i18n::t("perch.news.couldnt_take_the_picture")),
            News::Say { title, .. } => self.say(&title),
            _ => {}
        }
    }

    fn copy(&mut self, path: &Path) {
        let done = files::read_opaque(path).map(|(w, h, px)| clips::give(self.out.hwnd, &[clips::picture(w, h, &px)]));
        if let Err(e) = &done {
            log::line(&format!("the screenshot could not be copied: {e}"));
        }
        self.say(if matches!(done, Ok(true)) { i18n::t("tools.calculator.copied") } else { i18n::t("tools.paint.couldnt_copy") });
    }

    fn press(&mut self, p: Part) {
        self.frame.dirty = true;
        match p {
            Part::Shoot(what) => return self.shoot(what),
            Part::Color => return self.look(picker::start),
            Part::Delay(i) => self.delay = i,
            Part::Cancel => self.give_up(),
            Part::Pick(i) => self.picked = i,
            Part::Edit | Part::Copy | Part::Text | Part::Folder => {}
        }
        let Some(path) = self.chosen().cloned() else { return };
        match p {
            Part::Edit => editor::open(path, self.out.clone()),
            Part::Copy => self.copy(&path),
            Part::Text => ocr::start(path, self.out.clone()),
            Part::Folder => sys::open(path.to_string_lossy().into_owned(), true),
            _ => {}
        }
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        let ctrl = keys::ctrl();
        match key {
            VK_ESCAPE if self.count.is_some() => self.press(Part::Cancel),
            VK_ESCAPE => self.frame.close(),
            _ if self.count.is_some() => {}
            VK_LEFT if self.picked > 0 => self.press(Part::Pick(self.picked - 1)),
            VK_RIGHT if self.picked + 1 < self.all.len() => self.press(Part::Pick(self.picked + 1)),
            VK_RETURN => self.press(Part::Edit),
            VK_C if ctrl => self.press(Part::Copy),
            _ => {}
        }
    }

    fn part_at(&self, (x, y): (f32, f32)) -> Option<Part> {
        view::parts(self.screens, self.all.len(), self.count.is_some()).into_iter().find(|(r, _)| r.has(x, y)).map(|(_, p)| p)
    }

    /// An open editor lives in this process: it would go with the window, and what was drawn with it.
    fn leave(&mut self) {
        if editor::is_open() {
            // Brings the open one forward.
            return editor::open(self.chosen().cloned().unwrap_or_default(), self.out.clone());
        }
        window::ask_before_closing(false);
        self.frame.close();
    }
}

impl Program for Snip {
    fn moving(&self) -> bool {
        false
    }

    fn frame(&mut self) {
        if !self.frame.dirty || self.frame.gfx.is_none() {
            return;
        }
        let scene = Scene {
            screens: self.screens,
            delay: self.delay,
            count: self.count.map(|c| c.1),
            recent: self.all.iter().map(|(_, look)| look).collect(),
            picked: self.picked,
            hover: self.hover,
            keys: options::on(Opt::ShotKeys),
            note: self.note.as_deref(),
        };
        self.frame.paint(|g, t, _| view::draw(g, t, &scene));
    }

    fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) {
        let at = self.frame.at(lp);
        if msg == WM_ACTIVATE && wp.0 & 0xffff != WA_INACTIVE as usize && !self.busy {
            // Something may have been taken, deleted or set elsewhere.
            options::load();
            self.refresh();
        }
        let taken = msg == WM_LBUTTONDOWN && self.part_at(at).is_some();
        if self.frame.on(msg, wp, lp, taken) {
            return;
        }
        match msg {
            WM_NEWS => {
                while let Ok(n) = self.news.try_recv() {
                    self.on_news(n);
                }
            }
            WM_LOOK => self.received(),
            WM_MOUSEMOVE => {
                let hover = self.part_at(at);
                self.frame.dirty |= hover != self.hover;
                self.hover = hover;
            }
            WM_MOUSELEAVE => (self.hover, self.frame.dirty) = (None, true),
            WM_LBUTTONDOWN => self.down = self.part_at(at),
            WM_LBUTTONUP => {
                let down = self.down.take();
                if let Some(p) = self.part_at(at).filter(|p| down == Some(*p) && !self.busy) {
                    self.press(p);
                }
            }
            WM_CAPTURECHANGED => self.down = None,
            WM_KEYDOWN if !self.busy => self.key(VIRTUAL_KEY(wp.0 as u16)),
            // Only comes while an editor is open, or was a moment ago.
            WM_CLOSE => return self.leave(),
            WM_DISPLAYCHANGE => self.refresh(),
            WM_TIMER if wp.0 == T_COUNT => self.second_passed(),
            WM_TIMER if wp.0 == T_NOTE => {
                (self.note, self.frame.dirty) = (None, true);
                self.stop(T_NOTE);
            }
            _ => {}
        }
        window::ask_before_closing(editor::is_open());
    }
}

impl Drop for Snip {
    fn drop(&mut self) {
        if self.busy {
            window::tell(perch::CLASS, WM_PICTURES, 1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::glass_queue;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
    use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize};
    use windows::core::w;

    fn mouse(s: &mut Snip, msg: u32, (x, y): (f32, f32)) {
        let k = s.frame.scale;
        s.on_message(msg, WPARAM(0), LPARAM(((x * k).round() as i32 | ((y * k).round() as i32) << 16) as isize));
        s.frame();
    }

    fn click(s: &mut Snip, part: Part) {
        let all = view::parts(s.screens, s.all.len(), s.count.is_some());
        let r = all.into_iter().find(|x| x.1 == part).unwrap().0;
        let at = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        mouse(s, WM_LBUTTONDOWN, at);
        mouse(s, WM_LBUTTONUP, at);
    }

    /// Waits until every picture in the list was read.
    fn wait(s: &mut Snip) {
        for _ in 0..500 {
            s.on_message(WM_LOOK, WPARAM(0), LPARAM(0));
            if !s.all.iter().any(|a| matches!(a.1, Look::Reading)) {
                return s.frame();
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the pictures were not read");
    }

    fn names(s: &Snip) -> Vec<String> {
        s.all.iter().map(|(f, _)| f.path.file_name().unwrap().to_string_lossy().into_owned()).collect()
    }

    /// The real window on its own hidden desktop, with a folder of its own. The screen is not looked at and nothing is
    /// copied.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn lists_picks_and_counts_down() {
        let run = || unsafe {
            let desk = CreateDesktopW(w!("WinPerchSnipTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = glass_queue().unwrap();
            let dir = std::env::temp_dir().join(format!("winperch-snip-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let write = |n: &str| {
                files::write(&dir.join(n), 90, 50, &[120, 120, 120, 255].repeat(90 * 50)).unwrap();
                std::thread::sleep(std::time::Duration::from_millis(30));
            };
            (1..=7).for_each(|i| write(&format!("{i}.png")));
            let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let mut s = Snip::with(Frame::new(hwnd, Own::Snip, |_| view::SIZE, None).unwrap(), &dir);
            wait(&mut s);
            assert_eq!(names(&s), ["7.png", "6.png", "5.png", "4.png", "3.png", "2.png"]);
            assert!(s.all.iter().all(|a| matches!(a.1, Look::Ready(_))));
            // The chosen one stays chosen as new ones come; a broken one is shown as such, and read once it is whole.
            click(&mut s, Part::Pick(2));
            write("8.png");
            std::fs::write(dir.join("9.png"), b"half").unwrap();
            s.refresh();
            wait(&mut s);
            assert!(names(&s)[..2] == ["9.png", "8.png"] && matches!(s.all[0].1, Look::Failed));
            assert_eq!(s.chosen(), Some(&dir.join("5.png")));
            write("9.png");
            s.refresh();
            wait(&mut s);
            assert!(matches!(s.all[0].1, Look::Ready(_)));
            s.on_message(WM_KEYDOWN, WPARAM(VK_LEFT.0 as usize), LPARAM(0));
            assert_eq!(s.chosen(), Some(&dir.join("6.png")));
            // A deleted one leaves the list.
            std::fs::remove_file(dir.join("6.png")).unwrap();
            s.refresh();
            assert!(s.picked == 0 && !names(&s).contains(&"6.png".into()));
            // Counting down, given up by the button and by Esc.
            click(&mut s, Part::Delay(1));
            click(&mut s, Part::Shoot(What::Area));
            assert_eq!(s.count, Some((What::Area, 3)));
            s.on_message(WM_TIMER, WPARAM(T_COUNT), LPARAM(0));
            assert_eq!(s.count, Some((What::Area, 2)));
            click(&mut s, Part::Cancel);
            assert!(s.count.is_none() && !s.busy);
            click(&mut s, Part::Shoot(What::Area));
            s.on_message(WM_KEYDOWN, WPARAM(VK_ESCAPE.0 as usize), LPARAM(0));
            assert!(s.count.is_none() && !s.busy && s.frame.gfx.is_some());
            // What a finished picture brings.
            write("10.png");
            s.busy = true;
            s.on_news(News::Shot(Ok(Some(shot::Shot { path: dir.join("10.png"), look: crate::image::Pixels::new(1, 1, vec![0; 4]), copied: false }))));
            assert!(!s.busy && s.chosen() == Some(&dir.join("10.png")) && s.note.as_deref() == Some(i18n::t("perch.news.saved_not_copied")));
            s.on_news(News::Color(Ok(Some(picker::Picked { color: 0xC8070A, copied: false }))));
            assert!(s.note.as_ref().is_some_and(|n| n.starts_with("#C8070A") && !n.contains("kopyalandı") && !n.contains("copied")));
            wait(&mut s);
            drop(s);
            std::fs::remove_dir_all(&dir).unwrap();
        };
        std::thread::spawn(run).join().unwrap();
    }
}
