//! Input: mouse, dragging, keyboard and typing on the perch.

use super::*;

impl App {
    pub(super) fn mouse(&self, lp: LPARAM) -> (f32, f32) {
        let (x, y) = (lp.0 as i16 as f32, (lp.0 >> 16) as i16 as f32);
        (x / self.scale, y / self.scale)
    }

    pub(super) fn cursor_inside(&self) -> bool {
        self.cursor_over(&view::shape(&self.scene))
    }

    /// Is the cursor over a body of this shape?
    pub(super) fn cursor_over(&self, k: &Shape) -> bool {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
            let _ = ScreenToClient(self.hwnd, &mut p);
        }
        let mut r = view::hot_of(k);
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

#[cfg(test)]
mod tests {
    use super::*;
    use view::{CANVAS_H, CANVAS_W};

    /// The perch itself on a hidden desktop, opening and closing for real, without its services.
    fn on_a_hidden_desktop(name: &'static str, test: impl FnOnce(&mut App) + Send + 'static) {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
        use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize};
        let run = move || unsafe {
            let desk = CreateDesktopW(&windows::core::HSTRING::from(name), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = window::glass_queue().unwrap();
            let hwnd = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let (tx, news) = channel();
            let wires = Wires { media: channel().0, audio: channel().0, bright: channel().0, radio: channel().0, clip: channel().0, notes: channel().0, badges: channel().0, stats: channel().0 };
            let mut app = App::with(hwnd, None, Outbox { tx, hwnd: hwnd.0 as isize }, news, wires);
            (app.off, app.scene.view, app.base) = (false, View::Rest, View::Rest);
            app.lay_out();
            assert!(app.gfx.is_some());
            test(&mut app);
            // Its end belongs to a real perch: tray icon, conversions.
            std::mem::forget(app);
        };
        std::thread::spawn(run).join().unwrap();
    }

    #[test]
    #[ignore = "opens a hidden desktop"]
    fn a_page_opened_away_from_the_cursor_waits_for_it() {
        on_a_hidden_desktop("WinPerchPageTest", |app| {
            // The window moves instead of the user's cursor.
            let put = |app: &App, x: f32, y: f32| unsafe {
                let mut p = POINT::default();
                let _ = GetCursorPos(&mut p);
                SetWindowPos(app.hwnd, None, p.x - (x * app.scale) as i32, p.y - (y * app.scale) as i32, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
            };
            // `low`: on the first page, but below the end of the update page.
            let (inside, low, outside) = ((CANVAS_W / 2.0, 60.0), (CANVAS_W / 2.0, 250.0), (CANVAS_W / 2.0, CANVAS_H + 200.0));
            let open = |app: &mut App, at: (f32, f32)| {
                app.show(View::Controls);
                put(app, at.0, at.1);
                app.press(Act::Page(View::Update), 0.0);
            };
            let ticks = |app: &mut App, n: u8| (0..n).for_each(|_| app.on_timer(T_CLOSE));

            open(app, low);
            ticks(app, HOLD);
            assert!(app.scene.view == View::Update);
            // The cursor never came.
            ticks(app, 2);
            assert!(app.scene.view == View::Rest);

            // It came and left again.
            open(app, low);
            ticks(app, 5);
            put(app, inside.0, inside.1);
            ticks(app, 5);
            assert!(app.scene.view == View::Update);
            put(app, outside.0, outside.1);
            ticks(app, 2);
            assert!(app.scene.view == View::Rest);

            // Opened under the cursor: closes at once when it leaves.
            open(app, inside);
            put(app, outside.0, outside.1);
            ticks(app, 2);
            assert!(app.scene.view == View::Rest);

            // The last row is deleted: the list ends above the cursor, but it stays a while.
            app.scene.clips = (0..view::ROWS).map(|i| crate::clips::tests::note(&i.to_string())).collect();
            app.show(View::Clips);
            put(app, CANVAS_W / 2.0, view::shape(&app.scene).h - 6.0);
            app.scene.clips.pop();
            app.list_changed();
            assert!(!app.cursor_inside());
            ticks(app, SHRUNK);
            assert!(app.scene.view == View::Clips);
            ticks(app, 2);
            assert!(app.scene.view == View::Rest);

            // Alt+F4 closes the page; with none open it does nothing.
            open(app, inside);
            for _ in 0..2 {
                app.on_message(WM_SYSCOMMAND, WPARAM(SC_CLOSE as usize), LPARAM(0));
                assert!(app.scene.view == View::Rest);
            }
        });
    }

    #[test]
    #[ignore = "opens a hidden desktop"]
    fn clicks_beside_a_moving_perch_are_not_its_own() {
        on_a_hidden_desktop("WinPerchClickTest", |app| unsafe {
            let caught = |app: &App, x: f32, y: f32| {
                let region = CreateRectRgn(0, 0, 0, 0);
                assert_ne!(GetWindowRgn(app.hwnd, region), RGN_ERROR);
                let inside = PtInRegion(region, (x * app.scale) as i32, (y * app.scale) as i32).as_bool();
                let _ = DeleteObject(region.into());
                inside
            };
            let click = |app: &mut App, x: f32, y: f32| {
                let (x, y) = ((x * app.scale) as i32, (y * app.scale) as i32);
                app.on_message(WM_LBUTTONDOWN, WPARAM(0), LPARAM((x | y << 16) as isize));
            };
            // Runs the motion to its end; the body must be inside the region on every frame.
            let settle = |app: &mut App, each: &dyn Fn(&mut App)| {
                let mut frames = 0;
                while app.moving && frames < 2000 {
                    app.frame();
                    let r = view::reach(&[app.body()]);
                    assert!(caught(app, r.x + 1.0, 0.0) && caught(app, r.x + r.w - 1.0, 0.0) && caught(app, CANVAS_W / 2.0, r.h - 1.0));
                    assert!(!caught(app, CANVAS_W / 2.0, CANVAS_H - 2.0) && !caught(app, 2.0, 2.0));
                    each(app);
                    frames += 1;
                }
                assert!(!app.moving);
                frames
            };
            let middle = CANVAS_W / 2.0;
            app.show(View::Home);
            let opening = settle(app, &|_| {});
            assert!(caught(app, middle, 150.0));
            app.close(false);
            let closing = settle(app, &|app| {
                click(app, middle, 150.0);
                assert!(app.scene.view == View::Rest);
            });
            assert!(!sys::animated() || opening > 5 && closing > 5, "{opening} {closing}");
            assert!(!caught(app, middle, 60.0) && caught(app, middle, 10.0));
            click(app, middle, 10.0);
            assert!(app.scene.view.is_page());
        });
    }
}
