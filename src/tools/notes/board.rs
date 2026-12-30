//! The window with all the notes: list and search on the left, the chosen note on the right.

use super::store::{Desk, Lost};
use super::view::{self, Card, Part, Scene};
use super::bell;
use super::writing::{T_SAVE, Writing};
use super::{WM_ALL, WM_CHANGED, WM_JOTTED, open_sticky, with};
use crate::input::Input;
use crate::own::Own;
use crate::popup::{self, Row, Spot};
use crate::reminders::{self, WM_REMINDERS};
use crate::tools::frame::{self, Frame, WM_MOUSELEAVE};
use crate::window::Program;
use crate::keys::{self, down};
use crate::{clips, focus, i18n, sys, tasks};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

const T_UNDO: usize = 2;
/// How long the last deletion can be undone at a click; after that it is among the deleted ones.
const UNDO_MS: u32 = 7000;
/// "5 min ago" in the list goes stale.
const T_MINUTE: usize = 3;
const LONGEST_FIND: usize = 60;
const LONGEST_WHEN: usize = 40;
const NOTCH: f32 = 60.0;

pub struct Board {
    frame: Frame,
    writing: Writing,
    find: Input,
    finding: bool,
    /// The deleted notes are listed.
    deleted: bool,
    cards: Vec<Card>,
    top: f32,
    hover: Option<Part>,
    down: Option<Part>,
    /// A time for the reminder is being typed.
    when: Option<Input>,
    /// The note deleted last, and what it lost by that.
    undo: Option<(u64, Lost)>,
    /// The Tab key left the search: the tab it types does not go on the note.
    left: bool,
    /// Closing was asked for once already though it could not be saved.
    warned: bool,
}

impl Board {
    pub fn new(hwnd: HWND, note: u64) -> Result<Self> {
        let size = |s: (f32, f32)| (view::SIZE.0.min(s.0), view::SIZE.1.min(s.1));
        let b = Self::with(Frame::new(hwnd, Own::Notes, size, Some(view::LEAST))?, note);
        unsafe { SetTimer(Some(hwnd), T_MINUTE, 60_000, None) };
        b.frame.show();
        Ok(b)
    }

    fn with(frame: Frame, note: u64) -> Self {
        let writing = Writing::new(frame.hwnd, note);
        let mut b = Self { frame, writing, find: Input::default(), finding: false, deleted: false, cards: Vec::new(), top: 0.0, hover: None, down: None, when: None, undo: None, left: false, warned: false };
        b.list();
        if b.chosen().is_none() {
            match b.cards.first().map(|c| c.id) {
                Some(id) => b.choose(id),
                None => b.start_new(),
            }
        }
        b
    }

    /// The note on the right, if it is there.
    fn chosen(&self) -> Option<u64> {
        with(|s| s.get(self.writing.note).filter(|n| n.deleted.is_some() == self.deleted).map(|n| n.id))
    }

    fn list(&mut self) {
        let now = sys::now();
        self.cards = with(|s| s.shown(&self.find, self.deleted).into_iter().filter_map(|id| s.get(id).map(|n| Card::new(n, now))).collect());
        self.top = self.top.clamp(0.0, view::hidden(self.frame.size, self.cards.len()));
        self.frame.dirty = true;
    }

    fn choose(&mut self, id: u64) {
        if id != self.writing.note {
            let old = self.writing.note;
            with(|s| s.leave(old));
            self.writing = Writing::new(self.frame.hwnd, id);
            self.when = None;
        }
        self.list();
    }

    fn start_new(&mut self) {
        (self.deleted, self.finding) = (false, false);
        self.find.clear();
        // A second blank one is not needed.
        if with(|s| s.get(self.writing.note).is_none_or(|n| !n.is_empty() || n.deleted.is_some())) {
            let id = with(|s| s.add());
            self.choose(id);
        }
        self.top = 0.0;
        self.list();
    }

    /// The first note in the list, if the one on the right is not in it.
    fn choose_near(&mut self) {
        let here = self.writing.note;
        if let Some(first) = self.cards.first().map(|c| c.id).filter(|_| !self.cards.iter().any(|c| c.id == here)) {
            self.choose(first);
        }
    }

    fn delete(&mut self, id: u64) {
        let place = self.cards.iter().position(|c| c.id == id).unwrap_or(0);
        let blank = with(|s| s.get(id).is_none_or(|n| n.is_empty()));
        if blank {
            with(|s| {
                s.change(id, |n| n.desk = None);
                s.leave(id);
            });
        } else {
            let lost = with(|s| s.delete(id));
            if lost.due.is_some() {
                reminders::tell();
            }
            self.undo = Some((id, lost));
            unsafe { SetTimer(Some(self.frame.hwnd), T_UNDO, UNDO_MS, None) };
        }
        self.when = None;
        self.writing.touched();
        self.list();
        if self.writing.note == id
            && let Some(next) = self.cards.get(place.min(self.cards.len().saturating_sub(1))).map(|c| c.id)
        {
            self.choose(next);
        }
    }

    fn bring_back(&mut self, id: u64) {
        let lost = self.undo.take().filter(|u| u.0 == id).map_or(Lost::default(), |u| u.1);
        with(|s| s.bring_back(id, lost));
        if lost.due.is_some() {
            reminders::tell();
        }
        self.writing.touched();
        if lost.desk.is_some() {
            open_sticky(id, false);
        }
        self.deleted = false;
        self.choose(id);
    }

    fn turn_desk(&mut self, id: u64) {
        let on = with(|s| s.get(id).is_some_and(|n| n.desk.is_some()));
        if on {
            with(|s| s.change(id, |n| n.desk = None));
        } else {
            let others = with(|s| s.notes.iter().filter(|n| n.desk.is_some()).count());
            let place = frame::beside(self.frame.hwnd, view::sticky::SIZE, others);
            with(|s| s.change(id, |n| n.desk = Some(Desk { place, top: false })));
            open_sticky(id, true);
        }
        // Its window closes itself when it hears of it.
        self.writing.touched();
        self.list();
    }

    fn press(&mut self, p: Part) {
        match p {
            Part::New => self.start_new(),
            Part::Row(i) => {
                if let Some(id) = self.cards.get(i).map(|c| c.id) {
                    self.finding = false;
                    self.choose(id);
                }
            }
            Part::Deleted => {
                self.deleted = !self.deleted;
                self.top = 0.0;
                self.list();
                self.choose_near();
            }
            Part::Color(i) => {
                with(|s| s.change(self.writing.note, |n| n.color = i));
                self.writing.touched();
                self.list();
            }
            Part::Desk => self.turn_desk(self.writing.note),
            Part::Boxes => {
                self.writing.turn_boxes();
                self.list();
            }
            Part::Bell => {
                let rows = bell::rows(self.writing.due(), sys::now(), true);
                let id = popup::ask(self.frame.hwnd, rows, Spot::cursor());
                self.remind_at(id);
            }
            Part::Set => self.set_when(),
            Part::Delete => self.delete(self.writing.note),
            Part::BringBack => self.bring_back(self.writing.note),
            Part::Undo => {
                if let Some((id, _)) = self.undo {
                    self.bring_back(id);
                }
            }
            Part::Find | Part::Page | Part::When => {}
        }
        self.frame.dirty = true;
    }

    fn remind_at(&mut self, id: usize) {
        if self.writing.remind_at(id) {
            (self.when, self.finding) = (Some(Input::default()), false);
        }
        self.list();
    }

    /// Takes the typed time, if it is one.
    fn set_when(&mut self) {
        if let Some(at) = self.when.as_ref().and_then(|w| bell::read(w, sys::now())) {
            self.writing.remind(Some(at));
            self.when = None;
            self.list();
        }
    }

    fn when_key(&mut self, key: VIRTUAL_KEY, ctrl: bool) {
        let Some(w) = &mut self.when else { return };
        match key {
            VK_ESCAPE => self.when = None,
            VK_RETURN => self.set_when(),
            VK_BACK => _ = w.erase(),
            _ => _ = w.key(key, ctrl),
        }
    }

    /// Right click on a note in the list.
    fn row_menu(&mut self, id: u64) {
        const DESK: usize = 1;
        const DELETE: usize = 2;
        const BACK: usize = 3;
        let on = with(|s| s.get(id).is_some_and(|n| n.desk.is_some()));
        let rows = if self.deleted {
            vec![Row::new(BACK, '\u{E7A7}', i18n::t("tools.notes.bring_back"))]
        } else {
            let desk = if on { i18n::t("tools.notes.off_desk") } else { i18n::t("tools.notes.on_desk") };
            vec![Row::new(DESK, if on { '\u{E77A}' } else { '\u{E718}' }, desk), Row::line(), Row::new(DELETE, '\u{E74D}', i18n::t("tools.notes.delete"))]
        };
        match popup::ask(self.frame.hwnd, rows, Spot::cursor()) {
            DESK => self.turn_desk(id),
            DELETE => self.delete(id),
            BACK => self.bring_back(id),
            _ => {}
        }
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        let (ctrl, shift) = (keys::ctrl(), down(VK_SHIFT));
        (self.frame.dirty, self.left) = (true, false);
        match key {
            VK_N if ctrl => return self.start_new(),
            VK_F if ctrl => return self.finding = true,
            _ => {}
        }
        if self.when.is_some() {
            return self.when_key(key, ctrl);
        }
        if self.finding {
            return self.find_key(key, ctrl);
        }
        let before = self.writing.page.text().len();
        let there = !self.deleted && self.chosen().is_some();
        if let Some(g) = self.frame.gfx.as_mut().filter(|_| there) {
            self.writing.key(g, key, ctrl, shift);
        }
        if self.writing.page.text().len() != before {
            self.list();
        }
    }

    fn find_key(&mut self, key: VIRTUAL_KEY, ctrl: bool) {
        match key {
            VK_ESCAPE => {
                self.find.clear();
                self.finding = false;
            }
            VK_RETURN | VK_TAB => (self.finding, self.left) = (false, key == VK_TAB),
            VK_BACK => _ = self.find.erase(),
            VK_V if ctrl => {
                if let Some(t) = clips::take_line(self.frame.hwnd.0 as isize) {
                    self.find.write(t.chars(), LONGEST_FIND);
                }
            }
            _ => _ = self.find.key(key, ctrl),
        }
        self.found();
    }

    fn found(&mut self) {
        self.top = 0.0;
        self.list();
        self.choose_near();
    }

    fn typed(&mut self, c: char) {
        if std::mem::take(&mut self.left) && c == '\t' {
            return;
        }
        if let Some(w) = &mut self.when {
            w.write([c], LONGEST_WHEN);
            self.frame.dirty = true;
        } else if self.finding {
            if self.find.write([c], LONGEST_FIND) {
                self.found();
            }
        } else if self.chosen().is_some() && !self.deleted {
            self.writing.typed(c);
            self.list();
        }
    }

    /// Runs `f` with what the window looks like now.
    fn scene<R>(&self, f: impl FnOnce(&Scene) -> R) -> R {
        let (color, on_desk, due) = with(|s| s.get(self.writing.note).map_or((0, false, None), |n| (n.color, n.desk.is_some(), n.due)));
        let now = sys::now();
        f(&Scene {
            size: self.frame.size,
            find: &self.find,
            finding: self.finding,
            cards: &self.cards,
            top: self.top,
            chosen: self.chosen(),
            deleted: self.deleted,
            deleted_count: with(|s| s.deleted()),
            color,
            on_desk,
            due: due.map(|d| tasks::label(d, now)),
            when: self.when.as_ref().map(|w| (w, bell::read(w, now).map(|d| tasks::label(d, now)))),
            hover: self.hover,
            undo: self.undo.is_some(),
            trouble: self.writing.trouble(),
        })
    }

    fn part_at(&self, (x, y): (f32, f32)) -> Option<Part> {
        self.scene(view::parts).into_iter().find(|(r, _)| r.has(x, y)).map(|(_, p)| p)
    }

    fn pressed_at(&mut self, at: (f32, f32)) {
        self.down = self.part_at(at);
        if !matches!(self.down, Some(Part::When | Part::Set)) {
            self.when = None;
        }
        self.finding = self.down == Some(Part::Find) || (self.finding && self.down != Some(Part::Page));
        self.frame.dirty = true;
        let Some(g) = &mut self.frame.gfx else { return };
        match self.down {
            Some(Part::Find) => self.find.click(g, view::FIND, at.0 - view::find_line().x),
            Some(Part::When) => {
                if let Some(w) = &mut self.when {
                    w.click(g, view::FIND, at.0 - view::when_line(self.frame.size).x);
                }
            }
            Some(Part::Page) => {
                self.writing.down(g, at, down(VK_SHIFT));
                self.list();
            }
            _ => {}
        }
    }

    fn moved(&mut self, at: (f32, f32)) {
        if let Some(g) = &mut self.frame.gfx
            && self.writing.moved(g, at)
        {
            self.frame.dirty = true;
            return;
        }
        let hover = self.part_at(at);
        self.frame.dirty |= hover != self.hover;
        self.hover = hover;
        let box_at = |b: &mut Self| b.frame.gfx.as_mut().is_some_and(|g| b.writing.page.tick_at(g, at).is_some());
        match hover {
            Some(Part::Page) if box_at(self) => frame::point(IDC_HAND),
            Some(Part::Page | Part::Find | Part::When) => frame::point(IDC_IBEAM),
            _ => {}
        }
    }

    fn close(&mut self) {
        with(|s| s.leave(self.writing.note));
        // Asked a second time, it closes even if it could not be saved.
        if self.writing.save() || std::mem::replace(&mut self.warned, true) {
            crate::window::ask_before_closing(false);
            self.frame.close();
        }
        self.frame.dirty = true;
    }
}

impl Program for Board {
    fn moving(&self) -> bool {
        false
    }

    fn frame(&mut self) {
        if !self.frame.dirty {
            return;
        }
        // The page is drawn last and moves its scroll, so it steps out of the scene.
        let mut page = std::mem::replace(&mut self.writing.page, crate::page::Page::new(""));
        let mut window = std::mem::replace(&mut self.frame, Frame::empty());
        let size = window.size;
        self.scene(|s| window.paint(|g, t, _| view::draw(g, t, &Scene { size, ..s.clone() }, &mut page)));
        (self.writing.page, self.frame) = (page, window);
    }

    fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) {
        let at = self.frame.at(lp);
        let size = self.frame.size;
        let own = self.frame.on(msg, wp, lp, false);
        if self.frame.size != size {
            self.list();
        }
        if own {
            return;
        }
        match msg {
            WM_MOUSEMOVE => self.moved(at),
            WM_MOUSELEAVE => (self.hover, self.frame.dirty) = (None, true),
            WM_LBUTTONDOWN => self.pressed_at(at),
            WM_LBUTTONUP => {
                self.writing.up();
                let down = self.down.take();
                if let Some(p) = self.part_at(at).filter(|p| down == Some(*p)) {
                    self.press(p);
                }
            }
            WM_CAPTURECHANGED => {
                self.writing.up();
                self.down = None;
            }
            WM_RBUTTONUP => {
                match self.part_at(at) {
                    Some(Part::Page) => {
                        self.finding = false;
                        if self.writing.menu(true) {
                            self.when = Some(Input::default());
                        }
                        self.list();
                    }
                    Some(Part::Row(i)) => {
                        if let Some(id) = self.cards.get(i).map(|c| c.id) {
                            self.row_menu(id);
                        }
                    }
                    _ => {}
                }
                self.frame.dirty = true;
            }
            WM_MOUSEWHEEL => {
                let (x, y) = self.frame.at_screen(lp);
                let up = (wp.0 >> 16) as i16 as f32 / 120.0;
                if view::list(self.frame.size).has(x, y) {
                    self.top -= up * NOTCH;
                    self.list();
                } else {
                    self.writing.page.scroll(up);
                }
                self.frame.dirty = true;
            }
            WM_KEYDOWN => self.key(VIRTUAL_KEY(wp.0 as u16)),
            WM_CHAR => {
                if let Some(c) = char::from_u32(wp.0 as u32).filter(|_| !down(VK_CONTROL) || down(VK_MENU)) {
                    self.typed(c);
                }
            }
            WM_CHANGED => {
                self.writing.refresh();
                self.list();
            }
            WM_JOTTED => {
                with(|s| s.adopt());
                self.list();
            }
            WM_REMINDERS => {
                with(|s| s.read_reminders());
                self.list();
            }
            WM_ALL => {
                let id = lp.0 as u64;
                with(|s| s.adopt());
                if with(|s| s.get(id).is_some_and(|n| n.deleted.is_none())) {
                    (self.deleted, self.finding) = (false, false);
                    self.find.clear();
                    self.choose(id);
                }
                focus::bring(self.frame.hwnd);
            }
            WM_CLOSE => self.close(),
            WM_QUERYENDSESSION => _ = self.writing.save(),
            WM_TIMER if wp.0 == T_SAVE => {
                let failed = self.writing.failed;
                self.writing.save();
                self.frame.dirty |= failed != self.writing.failed;
            }
            WM_TIMER if wp.0 == T_MINUTE => self.list(),
            WM_TIMER if wp.0 == T_UNDO => {
                (self.undo, self.frame.dirty) = (None, true);
                unsafe {
                    let _ = KillTimer(Some(self.frame.hwnd), T_UNDO);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tools::notes::sticky::Sticky;
    use crate::tools::notes::store::Store;
    use crate::window::glass_queue;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
    use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize};
    use windows::core::w;

    fn mouse(b: &mut dyn Program, scale: f32, msg: u32, (x, y): (f32, f32)) {
        b.on_message(msg, WPARAM(0), LPARAM(((x * scale) as i32 | ((y * scale) as i32) << 16) as isize));
        b.frame();
    }

    fn click(b: &mut Board, part: Part) {
        let r = b.scene(view::parts).into_iter().find(|p| p.1 == part).unwrap_or_else(|| panic!("{part:?}")).0;
        let (at, scale) = ((r.x + r.w / 2.0, r.y + r.h / 2.0), b.frame.scale);
        [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP].into_iter().for_each(|m| mouse(b, scale, m, at));
    }

    fn typed(p: &mut dyn Program, text: &str) {
        for c in text.chars() {
            if c == '\n' {
                key(p, VK_RETURN);
            } else {
                p.on_message(WM_CHAR, WPARAM(c as usize), LPARAM(0));
            }
        }
        p.frame();
    }

    fn key(p: &mut dyn Program, k: VIRTUAL_KEY) {
        p.on_message(WM_KEYDOWN, WPARAM(k.0 as usize), LPARAM(0));
        p.frame();
    }

    /// The real windows on their own hidden desktop: writing, saving, searching, deleting, and the same note open in
    /// two windows. The user's notes and clipboard are not touched.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn notes_from_start_to_finish() {
        let run = || unsafe {
            let desk = CreateDesktopW(w!("WinPerchNotesTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = glass_queue().unwrap();
            let dir = std::env::temp_dir().join(format!("winperch-notes-window-{}", std::process::id()));
            with(|s| *s = Store::load(&dir, 0));
            let window = || CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let frame = Frame::new(window(), Own::Notes, |_| view::SIZE, Some(view::LEAST)).unwrap();
            let mut b = Board::with(frame, 0);
            b.frame();
            // With no notes there is a blank one to write on.
            typed(&mut b, "Alışveriş\nsüt\nekmek");
            assert_eq!((b.writing.page.text(), b.cards[0].title.as_str(), b.cards[0].more.as_str()), ("Alışveriş\nsüt\nekmek", "Alışveriş", "süt ekmek"));
            // The arrow keys know the lines: up twice and to its end, in the title.
            key(&mut b, VK_UP);
            key(&mut b, VK_UP);
            key(&mut b, VK_END);
            typed(&mut b, "!");
            key(&mut b, VK_DOWN);
            key(&mut b, VK_HOME);
            typed(&mut b, "2 ");
            assert_eq!(b.writing.page.text(), "Alışveriş!\n2 süt\nekmek");
            // A line wrapped by the window has its own start and end, and the end stays on it.
            click(&mut b, Part::New);
            typed(&mut b, "x\n");
            typed(&mut b, &"kelime ".repeat(40));
            key(&mut b, VK_UP);
            key(&mut b, VK_HOME);
            typed(&mut b, "[");
            key(&mut b, VK_END);
            typed(&mut b, "]");
            let text = b.writing.page.text().to_string();
            let (from, to) = (text.find('[').unwrap(), text.find(']').unwrap());
            assert!(from > 2 && to - from > 40 && to < text.len() - 5, "{from} {to}");
            // Clicking far under the text goes to its end.
            click(&mut b, Part::Page);
            typed(&mut b, "son");
            assert!(b.writing.page.text().ends_with("kelime son"));
            assert!(b.writing.save() && std::fs::read_dir(&dir).unwrap().count() == 3);
            // A second blank note is not made; leaving a blank one removes it.
            click(&mut b, Part::New);
            click(&mut b, Part::New);
            assert_eq!(b.cards.len(), 3);
            click(&mut b, Part::Row(2));
            assert_eq!((b.cards.len(), b.writing.page.text().starts_with("Alışveriş")), (2, true));
            // Searching goes to what it finds and leaves the note alone.
            click(&mut b, Part::Find);
            typed(&mut b, "kelime");
            assert!(b.cards.len() == 1 && b.writing.page.text().starts_with('x') && b.finding);
            key(&mut b, VK_ESCAPE);
            assert!(b.cards.len() == 2 && !b.finding);
            // Deleted, undone, deleted again, brought back from the deleted ones.
            let long = b.writing.note;
            click(&mut b, Part::Delete);
            assert!(b.cards.len() == 1 && b.writing.note != long);
            click(&mut b, Part::Undo);
            assert!(b.cards.len() == 2 && b.writing.note == long);
            click(&mut b, Part::Delete);
            click(&mut b, Part::Deleted);
            assert!(b.cards.len() == 1 && b.writing.note == long);
            typed(&mut b, "olmaz");
            assert!(!b.writing.page.text().contains("olmaz"));
            click(&mut b, Part::BringBack);
            assert!(!b.deleted && b.cards.len() == 2 && b.writing.note == long);
            click(&mut b, Part::Color(2));
            // The same note on the desktop: what is written in one is seen in the other.
            with(|s| s.change(long, |n| n.desk = Some(Desk { place: [30, 40, 300, 260], top: false })));
            let mut s = Sticky::new(window(), long, false).unwrap();
            s.frame();
            typed(&mut s, " DAHA");
            b.on_message(WM_CHANGED, WPARAM(0), LPARAM(0));
            b.frame();
            assert!(b.writing.page.text().ends_with("son DAHA") && b.scene(|s| s.on_desk && s.color == 2));
            assert!(b.writing.save());
            let back = Store::load(&dir, sys::now());
            assert!(back.get(long).is_some_and(|n| n.text == b.writing.page.text() && n.color == 2 && n.desk.is_some()));
            assert!(b.frame.gfx.is_some());
            // Things to do: brackets become a box, Enter begins the next one, a click ticks it.
            click(&mut b, Part::New);
            typed(&mut b, "Liste\n[] süt\nekmek");
            assert_eq!(b.writing.page.text(), "Liste\n☐ süt\n☐ ekmek");
            let page = b.scene(view::parts).into_iter().find(|p| p.1 == Part::Page).unwrap().0;
            let scale = b.frame.scale;
            let hit = (0..60).map(|i| (page.x + 8.0 + 2.0 * (i % 12) as f32, page.y + 10.0 + 10.0 * (i / 12) as f32)).find(|at| {
                let Board { writing, frame, .. } = &mut b;
                writing.page.tick_at(frame.gfx.as_mut().unwrap(), *at).is_some()
            });
            [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP].into_iter().for_each(|m| mouse(&mut b, scale, m, hit.unwrap()));
            assert_eq!(b.writing.page.text(), "Liste\n☑ süt\n☐ ekmek");
            assert_eq!(b.cards[0].more, "süt ekmek");
            // The button takes the box of the line off and puts it back.
            click(&mut b, Part::Boxes);
            assert_eq!(b.writing.page.text(), "Liste\n☑ süt\nekmek");
            click(&mut b, Part::Boxes);
            // A reminder typed by hand: what is not a time is not taken.
            b.when = Some(Input::default());
            typed(&mut b, "olmaz");
            click(&mut b, Part::Set);
            assert!(b.when.is_some() && b.writing.due().is_none());
            b.when = Some(Input::default());
            typed(&mut b, "yarın 15:00");
            click(&mut b, Part::Set);
            let due = b.writing.due().unwrap();
            assert!(b.when.is_none() && due.rem_euclid(86_400) == 15 * 3600 && due > sys::now());
            let kept = || crate::reminders::load(&dir).unwrap();
            assert!(kept().len() == 1 && kept()[0].due == due && kept()[0].note == b.writing.note);
            assert!(b.writing.save());
            assert_eq!(crate::tools::note_title(&dir, b.writing.note).as_deref(), Some("Liste"));
            // Taken off by the perch once told, and with the note when that is deleted.
            crate::reminders::put(&dir, b.writing.note, None);
            b.on_message(crate::reminders::WM_REMINDERS, WPARAM(0), LPARAM(0));
            assert!(b.writing.due().is_none());
            b.writing.remind(Some(due));
            click(&mut b, Part::Delete);
            assert!(kept().is_empty());
            // Undone, the reminder is there again.
            let list = b.undo.unwrap().0;
            click(&mut b, Part::Undo);
            assert!(b.writing.note == list && kept().len() == 1);
            // Tab leaves the search and writes nothing.
            click(&mut b, Part::Find);
            key(&mut b, VK_TAB);
            typed(&mut b, "\t");
            assert!(!b.finding && !b.writing.page.text().contains('\t'));
            typed(&mut b, "\t");
            assert!(b.writing.page.text().contains('\t'));
            // With AltGr a letter is typed, nothing is cut or undone.
            let text = b.writing.page.text().to_string();
            keys::hold(&[VK_CONTROL, VK_MENU]);
            [VK_Z, VK_A, VK_BACK].into_iter().for_each(|k| key(&mut b, k));
            keys::hold(&[]);
            assert_eq!(b.writing.page.text().len(), text.len() - 1);
            // With the last note gone there is nothing to write on.
            while b.chosen().is_some() {
                click(&mut b, Part::Delete);
            }
            let text = b.writing.page.text().to_string();
            [VK_BACK, VK_RETURN, VK_DELETE].into_iter().for_each(|k| key(&mut b, k));
            typed(&mut b, "olmaz");
            assert!(b.cards.is_empty() && b.writing.page.text() == text);
            drop((b, s));
            std::fs::remove_dir_all(&dir).unwrap();
        };
        std::thread::spawn(run).join().unwrap();
    }
}
