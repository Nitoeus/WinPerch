//! A note standing on the desktop in a small window of its own. It is not on the taskbar.

use super::store::{Desk, Note};
use super::view::{self, Small, Tab};
use super::writing::{T_SAVE, Writing};
use super::{WM_ALL, WM_CHANGED, WM_JOTTED, open_board, with};
use crate::keys::{self, down};
use crate::reminders::WM_REMINDERS;
use crate::theme::Theme;
use crate::tools::frame::{self, Frame, WM_MOUSELEAVE};
use crate::window::Program;
use crate::{sys, tasks};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

pub struct Sticky {
    frame: Frame,
    writing: Writing,
    hover: Option<Tab>,
    down: Option<Tab>,
    /// The mouse is on it.
    over: bool,
    /// Closing was asked for once already though it could not be saved.
    warned: bool,
}

impl Sticky {
    pub fn new(hwnd: HWND, note: u64, front: bool) -> Result<Self> {
        let desk = with(|s| s.get(note).and_then(|n| n.desk)).ok_or_else(|| windows::core::Error::from(E_FAIL))?;
        let frame = Frame::small(hwnd, desk.place, view::sticky::BAR, view::sticky::LEAST)?;
        frame.keep_on_top(desk.top);
        let mut s = Self { frame, writing: Writing::new(hwnd, note), hover: None, down: None, over: false, warned: false };
        s.look();
        if front {
            s.frame.show();
        } else {
            // While Windows starts, it must not take the keyboard.
            unsafe {
                let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            }
        }
        Ok(s)
    }

    /// None once it was deleted or taken off the desktop.
    fn note<R>(&self, f: impl FnOnce(&Note, Desk) -> R) -> Option<R> {
        with(|s| s.get(self.writing.note).filter(|n| n.deleted.is_none()).and_then(|n| n.desk.map(|d| f(n, d))))
    }

    /// Takes the colour and name of the note.
    fn look(&mut self) {
        if let Some((title, color)) = self.note(|n, _| (n.title().to_string(), n.color)) {
            self.frame.name(&title);
            self.frame.tint = Some(Box::new(move |t: &Theme| view::tint(t, color)));
            self.frame.dirty = true;
        }
    }

    fn press(&mut self, tab: Tab) {
        let id = self.writing.note;
        match tab {
            Tab::Open => open_board(id),
            Tab::Top => {
                let top = !self.note(|_, d| d.top).unwrap_or(false);
                with(|s| s.change(id, |n| n.desk = n.desk.map(|d| Desk { top, ..d })));
                self.frame.keep_on_top(top);
                self.writing.touched();
            }
            Tab::Off => {
                with(|s| {
                    s.change(id, |n| n.desk = None);
                    // A blank one has nothing to keep.
                    s.leave(id);
                });
                self.writing.touched();
                self.close();
            }
        }
        self.frame.dirty = true;
    }

    fn close(&mut self) {
        // Asked a second time, it closes even if it could not be saved.
        if self.writing.save() || std::mem::replace(&mut self.warned, true) {
            crate::window::ask_before_closing(false);
            self.frame.close();
        }
        self.frame.dirty = true;
    }

    /// Remembers where it was moved to.
    fn moved_to(&mut self) {
        let place = self.frame.place();
        if self.note(|_, d| d.place != place) == Some(true) {
            with(|s| s.change(self.writing.note, |n| n.desk = n.desk.map(|d| Desk { place, ..d })));
            self.writing.touched();
        }
    }

    fn tab_at(&self, (x, y): (f32, f32)) -> Option<Tab> {
        view::tabs(self.frame.size).into_iter().find(|(r, _)| r.has(x, y)).map(|(_, t)| t)
    }

    fn mouse_moved(&mut self, at: (f32, f32)) {
        if let Some(g) = &mut self.frame.gfx
            && self.writing.moved(g, at)
        {
            self.frame.dirty = true;
            return;
        }
        let hover = self.tab_at(at);
        self.frame.dirty |= hover != self.hover || !self.over;
        (self.hover, self.over) = (hover, true);
        if at.1 >= view::sticky::BAR
            && let Some(g) = &mut self.frame.gfx
        {
            frame::point(if self.writing.page.tick_at(g, at).is_some() { IDC_HAND } else { IDC_IBEAM });
        }
    }
}

impl Program for Sticky {
    fn moving(&self) -> bool {
        false
    }

    fn frame(&mut self) {
        let writing = self.frame.active;
        let s = Small { size: self.frame.size, hover: self.hover, active: self.over || writing, writing, top: self.note(|_, d| d.top).unwrap_or(false), trouble: self.writing.trouble(), due: self.writing.due().map(|d| tasks::label(d, sys::now())) };
        let page = &mut self.writing.page;
        self.frame.paint(|g, t, _| view::draw_sticky(g, t, &s, page));
    }

    fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) {
        let at = self.frame.at(lp);
        let taken = self.tab_at(at).is_some();
        if self.frame.on(msg, wp, lp, taken) {
            if msg == WM_LBUTTONUP || msg == WM_DPICHANGED {
                self.moved_to();
            }
            return;
        }
        match msg {
            WM_MOUSEMOVE => self.mouse_moved(at),
            WM_MOUSELEAVE => (self.hover, self.over, self.frame.dirty) = (None, false, true),
            WM_LBUTTONDOWN => {
                self.down = self.tab_at(at);
                if let Some(g) = self.frame.gfx.as_mut().filter(|_| !taken) {
                    self.writing.down(g, at, down(VK_SHIFT));
                }
                self.look();
                self.frame.dirty = true;
            }
            WM_LBUTTONUP => {
                self.writing.up();
                let down = self.down.take();
                if let Some(tab) = self.tab_at(at).filter(|t| down == Some(*t)) {
                    self.press(tab);
                }
            }
            WM_CAPTURECHANGED => {
                self.writing.up();
                self.down = None;
            }
            WM_RBUTTONUP => {
                self.writing.menu(false);
                self.look();
            }
            WM_MOUSEWHEEL => {
                self.writing.page.scroll((wp.0 >> 16) as i16 as f32 / 120.0);
                self.frame.dirty = true;
            }
            WM_KEYDOWN => {
                if let Some(g) = &mut self.frame.gfx {
                    self.writing.key(g, VIRTUAL_KEY(wp.0 as u16), keys::ctrl(), down(VK_SHIFT));
                }
                self.look();
            }
            WM_CHAR => {
                if let Some(c) = char::from_u32(wp.0 as u32).filter(|_| !down(VK_CONTROL) || down(VK_MENU)) {
                    self.writing.typed(c);
                    self.look();
                }
            }
            WM_CHANGED => {
                if self.note(|_, _| ()).is_none() {
                    return self.close();
                }
                self.writing.refresh();
                self.look();
            }
            WM_JOTTED => with(|s| s.adopt()),
            WM_REMINDERS => {
                with(|s| s.read_reminders());
                self.frame.dirty = true;
            }
            WM_ALL => {
                with(|s| s.adopt());
                open_board(lp.0 as u64);
            }
            WM_CLOSE => self.close(),
            WM_QUERYENDSESSION => _ = self.writing.save(),
            WM_TIMER if wp.0 == T_SAVE => {
                self.writing.save();
                self.frame.dirty = true;
            }
            _ => {}
        }
    }
}
