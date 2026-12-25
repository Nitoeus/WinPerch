//! Input: mouse, dragging, keyboard and typing on the perch.

use super::*;

impl App {
    pub(super) fn mouse(&self, lp: LPARAM) -> (f32, f32) {
        let (x, y) = (lp.0 as i16 as f32, (lp.0 >> 16) as i16 as f32);
        (x / self.scale, y / self.scale)
    }

    pub(super) fn cursor_inside(&self) -> bool {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
            let _ = ScreenToClient(self.hwnd, &mut p);
        }
        let mut r = view::hot(&self.scene);
        if r.h > 60.0 {
            r = crate::gfx::Rect::new(r.x - 10.0, r.y, r.w + 20.0, r.h + 10.0);
        }
        r.has(p.x as f32 / self.scale, p.y as f32 / self.scale)
    }

    pub(super) fn drag_to(&mut self, act: Act, x: f32) {
        if act == Act::Volume {
            let v = theme::part(view::volume_bar(self.scene.view), x);
            self.scene.volume = Some((v, v <= 0.0));
            let _ = self.audio_tx.send(audio::Cmd::Level(v));
        }
        pages::ALL.iter().for_each(|p| p.drag(self, act, x));
        self.dirty = true;
    }

    pub(super) fn press(&mut self, act: Act, x: f32) {
        if act != Act::Pick(pages::Pick::Hex) {
            self.end_hex();
        }
        if act.drags() {
            self.drag = Some(act);
            unsafe { SetCapture(self.hwnd) };
            return self.drag_to(act, x);
        }
        if pages::ALL.iter().any(|p| p.press(self, act)) {
            return;
        }
        match act {
            Act::Snooze => self.answer_alarm(true),
            Act::StopAlarm => self.answer_alarm(false),
            Act::Mute => drop(self.audio_tx.send(audio::Cmd::Mute)),
            Act::Page(v) => self.open_page(v),
            Act::Field => {
                if let Some(g) = &mut self.gfx {
                    self.scene.query.click(g, view::TYPED, x - view::field_line(self.scene.view).x);
                    self.dirty = true;
                }
            }
            Act::Open(uri) => sys::open(uri.to_string(), false),
            _ => {}
        }
    }

    pub(super) fn end_drag(&mut self) {
        if let Some(act) = self.drag.take() {
            pages::ALL.iter().for_each(|p| p.dropped(self, act));
        }
    }

    pub(super) fn on_key(&mut self, key: VIRTUAL_KEY) {
        let ctrl = unsafe { GetKeyState(VK_CONTROL.0 as i32) } < 0;
        if self.hex_key(key, ctrl) {
            return;
        }
        let n = self.scene.hits.len();
        match key {
            VK_ESCAPE => self.close(true),
            VK_DOWN if n > 0 => self.scene.picked = (self.scene.picked + 1) % n,
            VK_UP if n > 0 => self.scene.picked = (self.scene.picked + n - 1) % n,
            VK_RETURN if self.scene.view == View::Tasks => {
                let text = std::mem::take(&mut self.scene.query);
                if !text.trim().is_empty() {
                    self.scene.tasks.push(tasks::parse(&text, sys::now()));
                    self.tasks_changed();
                }
            }
            VK_RETURN if self.scene.view == View::Apps => self.jot(),
            VK_RETURN => self.launch(self.scene.picked, ctrl),
            VK_V if ctrl => {
                if let Some(t) = crate::clips::take_text(self.hwnd.0 as isize) {
                    self.scene.query.write(t.lines().next().unwrap_or("").chars(), MAX_QUERY);
                    self.typed();
                }
            }
            _ if self.scene.query.key(key, ctrl) => {
                if key == VK_DELETE {
                    self.typed();
                }
            }
            _ => {}
        }
        self.dirty = true;
    }

    pub(super) fn on_char(&mut self, unit: u32) {
        if self.hex_char(unit) {
            return;
        }
        const CTRL_BACKSPACE: char = '\u{7f}';
        match char::from_u32(unit) {
            Some('\u{8}') => drop(self.scene.query.erase()),
            Some(CTRL_BACKSPACE) => self.scene.query.clear(),
            Some(c) if self.scene.query.write([c], MAX_QUERY) => {}
            _ => return,
        }
        self.typed();
    }

    pub(super) fn typed(&mut self) {
        self.dirty = true;
        if self.scene.view == View::Search {
            self.ask();
        }
    }
}

/// Key, and whether it was pressed (true) or released (false). Only checked for Caps Lock.
pub(super) fn raw_key(lp: LPARAM) -> Option<(VIRTUAL_KEY, bool)> {
    unsafe {
        let mut raw = RAWINPUT::default();
        let mut size = size_of::<RAWINPUT>() as u32;
        let got = GetRawInputData(HRAWINPUT(lp.0 as _), RID_INPUT, Some(&mut raw as *mut _ as _), &mut size, size_of::<RAWINPUTHEADER>() as u32);
        let keyboard = got != u32::MAX && raw.header.dwType == RIM_TYPEKEYBOARD.0;
        keyboard.then(|| (VIRTUAL_KEY(raw.data.keyboard.VKey), raw.data.keyboard.Flags & 1 == 0))
    }
}
