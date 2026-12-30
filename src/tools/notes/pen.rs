//! Writing on a page: keys, mouse, clipboard. What was changed is told to the caller, who keeps it.

use crate::gfx::Gfx;
use crate::page::Page;
use crate::popup::{self, Row, Spot};
use crate::{clips, i18n};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;

pub struct Pen {
    hwnd: HWND,
    pub page: Page,
    /// The mouse is selecting.
    held: bool,
    last_click: Option<(Instant, (f32, f32))>,
    /// The last text to be pasted was longer than there is room for.
    pub too_long: bool,
}

impl Pen {
    pub fn new(hwnd: HWND, page: Page) -> Self {
        Self { hwnd, page, held: false, last_click: None, too_long: false }
    }

    /// True if the text changed.
    pub fn key(&mut self, g: &mut Gfx, key: VIRTUAL_KEY, ctrl: bool, shift: bool) -> bool {
        self.too_long = false;
        match key {
            VK_A if ctrl => self.page.select_all(),
            VK_C if ctrl => _ = self.copy(),
            VK_X if ctrl => return self.cut(),
            VK_V if ctrl => return self.paste(),
            VK_L if ctrl => return self.page.turn_boxes(),
            VK_Z if ctrl && !shift => return self.page.undo(),
            VK_Y | VK_Z if ctrl => return self.page.redo(),
            VK_BACK | VK_DELETE => return self.page.erase(key == VK_DELETE, ctrl),
            VK_RETURN => return self.page.new_line(),
            _ => _ = self.page.key(g, key, ctrl, shift),
        }
        false
    }

    /// A typed letter. True if the text changed.
    pub fn typed(&mut self, c: char) -> bool {
        // Enter and the others came as keys.
        (!c.is_control() || c == '\t') && self.page.letter(c)
    }

    fn copy(&mut self) -> bool {
        let text = self.page.selected();
        !text.is_empty() && clips::give_text(self.hwnd.0 as isize, &text.replace('\n', "\r\n"))
    }

    fn cut(&mut self) -> bool {
        // What could not be copied is not deleted.
        self.copy() && self.page.erase(false, false)
    }

    fn paste(&mut self) -> bool {
        let Some(text) = clips::take_text(self.hwnd.0 as isize) else { return false };
        let done = self.page.write(&text);
        self.too_long = !done && !text.trim().is_empty();
        done
    }

    /// True if a box was ticked.
    pub fn down(&mut self, g: &mut Gfx, at: (f32, f32), shift: bool) -> bool {
        if let Some(did) = self.page.tick(g, at) {
            return did;
        }
        let twice = self.last_click.replace((Instant::now(), at)).is_some_and(|(t, p)| t.elapsed() < Duration::from_millis(450) && (p.0 - at.0).hypot(p.1 - at.1) < 4.0);
        if twice {
            self.page.click_twice(g, at);
        } else {
            self.page.click(g, at, shift);
        }
        // Dragging after a double click would undo it.
        self.held = !twice;
        false
    }

    /// True if the mouse is selecting.
    pub fn moved(&mut self, g: &mut Gfx, at: (f32, f32)) -> bool {
        if self.held {
            self.page.click(g, at, true);
        }
        self.held
    }

    pub fn up(&mut self) {
        self.held = false;
    }

    /// Right click. `more`: further rows; their ids start at 10. True if the text changed, and the id of a further row.
    pub fn menu(&mut self, more: Vec<Row>) -> (bool, usize) {
        const CUT: usize = 1;
        const COPY: usize = 2;
        const PASTE: usize = 3;
        const ALL: usize = 4;
        let mut rows = Vec::new();
        if !self.page.selected().is_empty() {
            rows.push(Row::new(CUT, '\u{E8C6}', i18n::t("tools.notes.cut")).note("Ctrl+X"));
            rows.push(Row::new(COPY, '\u{E8C8}', i18n::t("tools.paint.copy")).note("Ctrl+C"));
        }
        rows.push(Row::new(PASTE, '\u{E77F}', i18n::t("tools.paint.paste")).note("Ctrl+V"));
        rows.push(Row::new(ALL, '\u{E8B3}', i18n::t("tools.notes.select_all")).note("Ctrl+A"));
        rows.extend(more);
        let did = match popup::ask(self.hwnd, rows, Spot::cursor()) {
            CUT => self.cut(),
            COPY => {
                self.copy();
                false
            }
            PASTE => self.paste(),
            ALL => {
                self.page.select_all();
                false
            }
            id => return (false, id),
        };
        (did, 0)
    }
}
