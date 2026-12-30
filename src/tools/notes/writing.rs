//! Writing on a note, the same in both kinds of window: what `Pen` writes is saved on its own, and the note can be
//! given a time to be reminded of.

use super::bell::{self, Choice};
use super::pen::Pen;
use super::{tell_others, with};
use crate::gfx::Gfx;
use crate::page::Page;
use crate::popup::Row;
use crate::{i18n, reminders, sys, window};
use std::ops::{Deref, DerefMut};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;
use windows::Win32::UI::WindowsAndMessaging::{KillTimer, SetTimer};

pub const T_SAVE: usize = 1;
/// Saved this long after the last change.
const SAVE_MS: u32 = 500;
/// Next try after a failed save.
const AGAIN_MS: u32 = 5000;

pub struct Writing {
    hwnd: HWND,
    pub note: u64,
    pen: Pen,
    /// The last save did not work.
    pub failed: bool,
}

impl Deref for Writing {
    type Target = Pen;
    fn deref(&self) -> &Pen {
        &self.pen
    }
}

impl DerefMut for Writing {
    fn deref_mut(&mut self) -> &mut Pen {
        &mut self.pen
    }
}

impl Writing {
    pub fn new(hwnd: HWND, note: u64) -> Self {
        let text = with(|s| s.get(note).map(|n| n.text.clone())).unwrap_or_default();
        Self { hwnd, note, pen: Pen::new(hwnd, Page::new(&text)), failed: false }
    }

    /// Takes over what another window wrote.
    pub fn refresh(&mut self) {
        if let Some(text) = with(|s| s.get(self.note).filter(|n| n.text != self.page.text()).map(|n| n.text.clone())) {
            self.page.set(&text);
        }
    }

    /// Something about the notes changed: it will be saved, and the other windows see it.
    pub fn touched(&mut self) {
        // Closing waits until it is on the disk.
        window::ask_before_closing(true);
        unsafe { SetTimer(Some(self.hwnd), T_SAVE, SAVE_MS, None) };
        tell_others(self.hwnd);
    }

    /// What the window has to tell the user, if something did not work.
    pub fn trouble(&self) -> Option<&'static str> {
        let saving = self.failed.then(|| i18n::t("tools.notes.couldnt_save"));
        saving.or_else(|| self.pen.too_long.then(|| i18n::t("tools.notes.paste_too_long")))
    }

    fn written(&mut self, did: bool) {
        if did {
            with(|s| s.write(self.note, self.page.text()));
            self.touched();
        }
    }

    /// True if everything is on the disk.
    pub fn save(&mut self) -> bool {
        let done = with(|s| s.save());
        self.failed = !done;
        window::ask_before_closing(!done);
        unsafe {
            if done {
                let _ = KillTimer(Some(self.hwnd), T_SAVE);
            } else {
                SetTimer(Some(self.hwnd), T_SAVE, AGAIN_MS, None);
            }
        }
        done
    }

    pub fn key(&mut self, g: &mut Gfx, key: VIRTUAL_KEY, ctrl: bool, shift: bool) {
        let did = self.pen.key(g, key, ctrl, shift);
        self.written(did);
    }

    pub fn typed(&mut self, c: char) {
        let did = self.pen.typed(c);
        self.written(did);
    }

    pub fn down(&mut self, g: &mut Gfx, at: (f32, f32), shift: bool) {
        let did = self.pen.down(g, at, shift);
        self.written(did);
    }

    pub fn turn_boxes(&mut self) {
        let did = self.page.turn_boxes();
        self.written(did);
    }

    /// Right click. True if the user wants to type a time; `own`: there is a place for that.
    pub fn menu(&mut self, own: bool) -> bool {
        let times = bell::rows(self.due(), sys::now(), own);
        let (did, id) = self.pen.menu(vec![Row::line(), Row::more('\u{EA8F}', i18n::t("tools.notes.remind"), times)]);
        self.written(did);
        self.remind_at(id)
    }

    pub fn due(&self) -> Option<i64> {
        with(|s| s.get(self.note).and_then(|n| n.due))
    }

    /// Does what was picked among the times. True if the user wants to type one.
    pub fn remind_at(&mut self, id: usize) -> bool {
        match bell::choice(id, sys::now()) {
            Some(Choice::At(at)) => self.remind(Some(at)),
            Some(Choice::Off) => self.remind(None),
            Some(Choice::Own) => return true,
            None => {}
        }
        false
    }

    pub fn remind(&self, due: Option<i64>) {
        with(|s| s.remind(self.note, due));
        reminders::tell();
    }
}