//! A text file in a window of its own. It is no note: nothing is saved until the user says so.

use super::ends::Mixed;
use super::pen::Pen;
use super::text::{self, NEW, Stamp, Way};
use crate::gfx::{Align, Gfx, Rect};
use crate::keys::{self, down};
use crate::measure::{R_LARGE, R_MEDIUM, SMALL};
use crate::own::Own;
use crate::page::{Look, Page};
use crate::theme::Theme;
use crate::tools::frame::{self, BAR, BUTTONS, Frame, WM_MOUSELEAVE};
use crate::tools::parts::{LABEL, answers, pill, question};
use crate::window::{self, Program};
use crate::{i18n, log, plate};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result};

const T_SAID: usize = 1;
const SAID_MS: u32 = 2500;
const LEAST: (f32, f32) = (460.0, 320.0);
const SIZE: (f32, f32) = (820.0, 640.0);
const PAD: f32 = 12.0;
const SIDE: f32 = 34.0;
const FOOT: f32 = 26.0;

/// What was asked for while there was unsaved work.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Then {
    Close,
    Open,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Part {
    Open,
    SaveAs,
    Save,
    /// Answers to the question about unsaved work: save, do not save, stay.
    Answer(usize),
}

struct Scene<'a> {
    size: (f32, f32),
    hover: Option<Part>,
    asks: bool,
    /// Why nothing is shown.
    trouble: Option<&'a str>,
    said: Option<&'a str>,
    letters: &'a str,
    writing: bool,
}

pub struct Paper {
    frame: Frame,
    pen: Pen,
    path: Option<PathBuf>,
    way: Way,
    /// Its lines do not all end the same way.
    mixed: Option<Mixed>,
    /// The file as we last read or wrote it.
    stamp: Option<Stamp>,
    edited: bool,
    trouble: Option<&'static str>,
    said: Option<&'static str>,
    asks: Option<Then>,
    hover: Option<Part>,
    down: Option<Part>,
}

impl Paper {
    pub fn new(hwnd: HWND, path: &Path) -> Result<Self> {
        let size = |s: (f32, f32)| (SIZE.0.min(s.0), SIZE.1.min(s.1));
        let p = Self::with(Frame::new(hwnd, Own::Notes, size, Some(LEAST))?, path);
        p.frame.show();
        Ok(p)
    }

    fn with(frame: Frame, path: &Path) -> Self {
        let pen = Pen::new(frame.hwnd, Page::plain(""));
        let mut p = Self { frame, pen, path: None, way: NEW, mixed: None, stamp: None, edited: false, trouble: None, said: None, asks: None, hover: None, down: None };
        p.read(path);
        p
    }

    fn read(&mut self, path: &Path) {
        // Asked first: if it is written to meanwhile, that is noticed.
        let stamp = text::stamp(path);
        match text::read(path) {
            Ok((all, way, mixed)) => {
                self.pen = Pen::new(self.frame.hwnd, Page::plain(&all));
                (self.path, self.way, self.mixed, self.stamp, self.edited, self.trouble) = (Some(path.into()), way, mixed, stamp, false, None);
            }
            // Something already open stays.
            Err(t) if self.path.is_some() => self.say(t.text()),
            Err(t) => self.trouble = Some(t.text()),
        }
        self.settle();
    }

    /// Follows a change of the text or the file.
    fn settle(&mut self) {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map_or_else(|| Own::Notes.name().into(), |n| n.to_string_lossy().into_owned());
        self.frame.name(&if self.edited { format!("• {name}") } else { name });
        self.frame.dirty = true;
        window::ask_before_closing(self.edited);
    }

    fn say(&mut self, what: &'static str) {
        (self.said, self.frame.dirty) = (Some(what), true);
        unsafe { SetTimer(Some(self.frame.hwnd), T_SAID, SAID_MS, None) };
    }

    /// Another program has written to the file since.
    fn changed_outside(&self) -> bool {
        self.path.as_deref().is_some_and(|p| text::stamp(p).is_some_and(|s| self.stamp != Some(s)))
    }

    /// True if it is on the disk now.
    fn save(&mut self, elsewhere: bool) -> bool {
        if self.trouble.is_some() {
            return false;
        }
        let known = self.path.clone().filter(|_| !elsewhere);
        if known.is_some() && self.changed_outside() && !self.may_replace() {
            return false;
        }
        let Some(path) = known.or_else(|| text::ask_save(self.frame.hwnd, self.path.as_deref())) else { return false };
        match text::write(&path, self.pen.page.text(), self.way, self.mixed.as_ref()) {
            Ok((way, mixed)) => {
                self.stamp = text::stamp(&path);
                (self.path, self.way, self.mixed, self.edited) = (Some(path), way, mixed, false);
                self.say(i18n::t("tools.paint.saved"));
            }
            Err(e) => {
                log::line(&format!("could not save a text file: {e}"));
                self.say(i18n::t("tools.file.couldnt_save"));
                return false;
            }
        }
        self.settle();
        true
    }

    fn may_replace(&self) -> bool {
        let (text, name) = (HSTRING::from(i18n::t("tools.file.changed")), HSTRING::from(Own::Notes.name()));
        unsafe { MessageBoxW(Some(self.frame.hwnd), &text, &name, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES }
    }

    /// Asks first if something would be lost.
    fn leave_for(&mut self, then: Then) {
        if self.edited {
            (self.asks, self.frame.dirty) = (Some(then), true);
            self.frame.come();
        } else {
            self.go(then);
        }
    }

    fn go(&mut self, then: Then) {
        self.asks = None;
        match then {
            Then::Close => {
                self.edited = false;
                window::ask_before_closing(false);
                self.frame.close();
            }
            Then::Open => {
                if let Some(path) = text::ask_open(self.frame.hwnd) {
                    self.read(&path);
                }
            }
        }
        self.frame.dirty = true;
    }

    fn press(&mut self, p: Part) {
        match p {
            Part::Open => self.leave_for(Then::Open),
            Part::Save => _ = self.save(false),
            Part::SaveAs => _ = self.save(true),
            Part::Answer(i) => {
                let Some(then) = self.asks.take() else { return };
                self.frame.dirty = true;
                if i == 1 || i == 0 && self.save(false) {
                    self.go(then);
                }
            }
        }
    }

    fn wrote(&mut self, did: bool) {
        if did && !self.edited {
            self.edited = true;
            self.settle();
        }
        self.frame.dirty = true;
        if std::mem::take(&mut self.pen.too_long) {
            self.say(i18n::t("tools.notes.paste_too_long"));
        }
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        let (ctrl, shift) = (keys::ctrl(), down(VK_SHIFT));
        if self.asks.is_some() {
            match key {
                VK_ESCAPE => self.press(Part::Answer(2)),
                VK_RETURN => self.press(Part::Answer(0)),
                _ => {}
            }
            return;
        }
        match key {
            VK_S if ctrl => _ = self.save(shift),
            VK_O if ctrl => self.leave_for(Then::Open),
            _ if self.trouble.is_some() => {}
            _ => {
                if let Some(g) = &mut self.frame.gfx {
                    let did = self.pen.key(g, key, ctrl, shift);
                    self.wrote(did);
                }
            }
        }
    }

    fn part_at(&self, (x, y): (f32, f32)) -> Option<Part> {
        parts(self.frame.size, self.asks.is_some()).into_iter().find(|(r, _)| r.has(x, y)).map(|(_, p)| p)
    }

    /// The page can be written on.
    fn free(&self) -> bool {
        self.asks.is_none() && self.trouble.is_none()
    }

    fn moved(&mut self, at: (f32, f32)) {
        if let Some(g) = &mut self.frame.gfx
            && self.pen.moved(g, at)
        {
            self.frame.dirty = true;
            return;
        }
        let hover = self.part_at(at);
        self.frame.dirty |= hover != self.hover;
        self.hover = hover;
        if self.free() && card(self.frame.size).has(at.0, at.1) {
            frame::point(IDC_IBEAM);
        }
    }
}

fn card(size: (f32, f32)) -> Rect {
    Rect::new(PAD, BAR, size.0 - 2.0 * PAD, size.1 - BAR - PAD)
}

fn parts(size: (f32, f32), asks: bool) -> Vec<(Rect, Part)> {
    if asks {
        return answers(size).into_iter().enumerate().map(|(i, r)| (r, Part::Answer(i))).collect();
    }
    let y = (BAR - SIDE) / 2.0;
    let right = size.0 - BUTTONS - 6.0;
    [Part::Save, Part::SaveAs, Part::Open].into_iter().enumerate().map(|(i, p)| (Rect::new(right - (i + 1) as f32 * (SIDE + 2.0), y, SIDE, SIDE), p)).collect()
}

fn draw(g: &mut Gfx, t: &Theme, s: &Scene, page: &mut Page) {
    let c = card(s.size);
    plate::card(g, t, c, R_LARGE);
    match s.trouble {
        Some(why) => g.text(why, c, LABEL.align(Align::Center), t.dim),
        None => {
            let look = Look { ink: t.ink, caret: s.writing.then(|| t.accent()), marked: t.accent().a(0.3), ticked: (t.accent(), t.surface) };
            page.draw(g, Rect::new(c.x + 20.0, c.y + 14.0, c.w - 40.0, c.h - 14.0 - FOOT - 6.0), &look);
            g.text(s.letters, Rect::new(c.x + 20.0, c.y + c.h - FOOT - 2.0, c.w - 40.0, FOOT), SMALL.align(Align::Right), t.dim);
        }
    }
    let room = Rect::new(4.0, 0.0, s.size.0 - 8.0, s.size.1);
    let all = parts(s.size, false);
    for (r, p) in &all {
        let (over, main) = (s.hover == Some(*p), *p == Part::Save);
        if main {
            g.fill(*r, R_MEDIUM, t.accent().a(if over { 1.0 } else { 0.9 }));
        } else if over {
            g.fill(*r, R_MEDIUM, t.hover());
        }
        let icon = match p {
            Part::Open => '\u{E8E5}',
            Part::SaveAs => '\u{E792}',
            _ => '\u{E74E}',
        };
        g.icon(icon, *r, 145, if main { t.surface } else { t.ink });
    }
    if let Some(said) = s.said {
        pill(g, t, said, (s.size.0 / 2.0, s.size.1 - 62.0), room, LABEL);
    } else if let Some((r, p)) = all.iter().find(|(_, p)| s.hover == Some(*p)) {
        let name = match p {
            Part::Open => i18n::t("tools.file.open"),
            Part::SaveAs => i18n::t("tools.file.save_as"),
            _ => i18n::t("tools.file.save"),
        };
        pill(g, t, name, (r.x + r.w / 2.0, r.y + r.h + 5.0), room, SMALL);
    }
    if s.asks {
        question(g, t, s.size, if let Some(Part::Answer(i)) = s.hover { Some(i) } else { None });
    }
}

impl Program for Paper {
    fn moving(&self) -> bool {
        false
    }

    fn frame(&mut self) {
        let s = Scene { size: self.frame.size, hover: self.hover, asks: self.asks.is_some(), trouble: self.trouble, said: self.said, letters: self.way.letters.name(), writing: self.asks.is_none() };
        let page = &mut self.pen.page;
        self.frame.paint(|g, t, _| draw(g, t, &s, page));
    }

    fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) {
        // Coming back to it after another program has written to the file: with nothing of ours to lose, take that over.
        if msg == WM_ACTIVATE
            && wp.0 & 0xffff != WA_INACTIVE as usize
            && !self.edited
            && self.changed_outside()
            && let Some(path) = self.path.clone()
        {
            self.read(&path);
        }
        let at = self.frame.at(lp);
        let taken = msg == WM_LBUTTONDOWN && self.part_at(at).is_some();
        if self.frame.on(msg, wp, lp, taken) {
            return;
        }
        match msg {
            WM_MOUSEMOVE => self.moved(at),
            WM_MOUSELEAVE => (self.hover, self.frame.dirty) = (None, true),
            WM_LBUTTONDOWN => {
                self.down = self.part_at(at);
                if self.free()
                    && self.down.is_none()
                    && let Some(g) = &mut self.frame.gfx
                {
                    self.pen.down(g, at, down(VK_SHIFT));
                }
                self.frame.dirty = true;
            }
            WM_LBUTTONUP => {
                self.pen.up();
                let down = self.down.take();
                if let Some(p) = self.part_at(at).filter(|p| down == Some(*p)) {
                    self.press(p);
                }
            }
            WM_CAPTURECHANGED => {
                self.pen.up();
                self.down = None;
            }
            WM_RBUTTONUP if self.free() && card(self.frame.size).has(at.0, at.1) => {
                let did = self.pen.menu(Vec::new()).0;
                self.wrote(did);
            }
            WM_MOUSEWHEEL if self.free() => {
                self.pen.page.scroll((wp.0 >> 16) as i16 as f32 / 120.0);
                self.frame.dirty = true;
            }
            WM_KEYDOWN => self.key(VIRTUAL_KEY(wp.0 as u16)),
            WM_CHAR if self.free() => {
                if let Some(c) = char::from_u32(wp.0 as u32).filter(|_| !down(VK_CONTROL) || down(VK_MENU)) {
                    let did = self.pen.typed(c);
                    self.wrote(did);
                }
            }
            // Only comes while there is something unsaved.
            WM_CLOSE => self.leave_for(Then::Close),
            WM_TIMER if wp.0 == T_SAID => {
                (self.said, self.frame.dirty) = (None, true);
                unsafe {
                    let _ = KillTimer(Some(self.frame.hwnd), T_SAID);
                }
            }
            _ => {}
        }
        window::asking(self.asks.is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{snapshot, theme};
    use crate::window::glass_queue;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
    use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize};
    use windows::core::w;

    fn click(p: &mut Paper, part: Part) {
        let r = parts(p.frame.size, p.asks.is_some()).into_iter().find(|x| x.1 == part).unwrap().0;
        let s = p.frame.scale;
        let lp = LPARAM((((r.x + r.w / 2.0) * s) as i32 | (((r.y + r.h / 2.0) * s) as i32) << 16) as isize);
        for m in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP] {
            p.on_message(m, WPARAM(0), lp);
            p.frame();
        }
    }

    fn typed(p: &mut Paper, text: &str) {
        text.chars().for_each(|c| p.on_message(WM_CHAR, WPARAM(c as usize), LPARAM(0)));
        p.frame();
    }

    /// The real window on its own hidden desktop, with a file of its own.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn a_file_from_opening_to_closing() {
        let run = || unsafe {
            let desk = CreateDesktopW(w!("WinPerchTextTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = glass_queue().unwrap();
            let dir = std::env::temp_dir().join(format!("winperch-paper-{}", std::process::id()));
            std::fs::create_dir_all(&dir).unwrap();
            let file = dir.join("liste.txt");
            std::fs::write(&file, "[ ] süt\nekmek\n").unwrap();
            let open = |path: &Path| {
                let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
                let mut p = Paper::with(Frame::new(hwnd, Own::Notes, |_| SIZE, Some(LEAST)).unwrap(), path);
                p.frame();
                p
            };
            let mut p = open(&file);
            // Opened at its beginning; brackets stay brackets.
            typed(&mut p, "[] ");
            assert!(p.edited && p.pen.page.text() == "[] [ ] süt\nekmek\n");
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "[ ] süt\nekmek\n");
            // Closing asks; staying keeps everything, saving goes on to close.
            p.on_message(WM_CLOSE, WPARAM(0), LPARAM(0));
            p.frame();
            assert!(p.asks == Some(Then::Close));
            typed(&mut p, "olmaz");
            click(&mut p, Part::Answer(2));
            assert!(p.asks.is_none() && p.edited && !p.pen.page.text().contains("olmaz"));
            click(&mut p, Part::Save);
            assert!(!p.edited && p.said.is_some());
            assert_eq!(std::fs::read_to_string(&file).unwrap(), "[] [ ] süt\nekmek\n");
            // Written to by another program: shown on coming back.
            std::fs::write(&file, "başkasından gelen\n").unwrap();
            p.on_message(WM_ACTIVATE, WPARAM(1), LPARAM(0));
            assert_eq!((p.pen.page.text(), p.edited), ("başkasından gelen\n", false));
            typed(&mut p, "x");
            p.on_message(WM_CLOSE, WPARAM(0), LPARAM(0));
            click(&mut p, Part::Answer(1));
            assert!(!p.edited && std::fs::read_to_string(&file).unwrap() == "başkasından gelen\n");
            // What is not text is told, not shown, and cannot be saved over.
            let zip = dir.join("arşiv.txt");
            std::fs::write(&zip, b"PK\x03\x04\0\0").unwrap();
            let mut p = open(&zip);
            typed(&mut p, "x");
            assert!(p.trouble.is_some() && !p.edited && !p.save(false) && std::fs::read(&zip).unwrap().starts_with(b"PK"));
            // A long file: a letter must appear at once.
            let long = dir.join("uzun.log");
            std::fs::write(&long, "2026-12-23 01:28:51 bir şeyler oldu ve yazıldı\n".repeat(38_000)).unwrap();
            let began = std::time::Instant::now();
            let mut p = open(&long);
            let opened = began.elapsed();
            let began = std::time::Instant::now();
            (0..3).for_each(|_| typed(&mut p, "a"));
            println!("{} KB: opened in {opened:?}, a letter in {:?}", p.pen.page.text().len() / 1000, began.elapsed() / 3);
            // To the end and back up line by line, over the edges of the pieces it is laid out in.
            let press = |p: &mut Paper, k, ctrl| {
                let Paper { pen, frame, .. } = p;
                pen.key(frame.gfx.as_mut().unwrap(), k, ctrl, false);
                p.frame.dirty = true;
                p.frame();
            };
            press(&mut p, VK_END, true);
            typed(&mut p, "SON");
            assert!(p.pen.page.text().ends_with("yazıldı\nSON"));
            let lines = |p: &Paper| p.pen.page.text()[..p.pen.page.marked().start].matches('\n').count();
            let last = lines(&p);
            for n in 1..=250 {
                press(&mut p, VK_UP, false);
                assert_eq!(lines(&p), last - n);
            }
            press(&mut p, VK_DOWN, false);
            press(&mut p, VK_PRIOR, false);
            press(&mut p, VK_NEXT, false);
            assert!(lines(&p).abs_diff(last - 249) <= 1, "{} {}", lines(&p), last - 249);
            press(&mut p, VK_HOME, true);
            assert_eq!(p.pen.page.marked(), 0..0);
            drop(p);
            std::fs::remove_dir_all(&dir).unwrap();
        };
        std::thread::spawn(run).join().unwrap();
    }

    #[test]
    fn buttons_leave_room_for_the_name() {
        let all = parts(LEAST, false);
        assert!(all.iter().all(|(r, _)| r.x > 180.0 && r.x + r.w <= LEAST.0 - BUTTONS));
        assert!(answers(LEAST).iter().all(|r| r.x > 0.0 && r.x + r.w < LEAST.0));
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn text_file_screens() {
        unsafe { RoInitialize(RO_INIT_SINGLETHREADED) }.unwrap();
        let text = "Kurulum notları\n\n1. Klasörü aç\n2. Ayar dosyasında kullanıcı adını değiştir\n3. Programı yeniden başlat\n\nSorun çıkarsa: günlük dosyasına bak, son satır nedenini yazar.\n";
        for dark in [true, false] {
            for name in ["text", "text-unsaved", "text-trouble"] {
                let (asks, bad) = (name == "text-unsaved", name == "text-trouble");
                let s = Scene { size: SIZE, hover: Some(if asks { Part::Answer(1) } else { Part::SaveAs }), asks, trouble: bad.then(|| text::Trouble::NotText.text()), said: None, letters: "UTF-8", writing: !asks };
                snapshot(&format!("{name}{}", if dark { "" } else { "-light" }), SIZE.0, SIZE.1, |g| {
                    let t = theme(dark);
                    frame::look(g, &t, SIZE, if asks { "• kurulum.txt" } else { "kurulum.txt" }, true);
                    draw(g, &t, &s, &mut Page::plain(text));
                });
            }
        }
    }
}