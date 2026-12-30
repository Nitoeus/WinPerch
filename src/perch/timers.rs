//! Timers: clock, progress, reminders and the chime.

use super::*;
use crate::disk;

/// Tests keep away from the notes of the user.
pub(super) fn notes_dir() -> std::path::PathBuf {
    if cfg!(test) { std::env::temp_dir().join(format!("winperch-perch-notes-{}", std::process::id())) } else { tools::notes_dir() }
}

impl App {
    pub(super) fn on_timer(&mut self, id: usize) {
        match id {
            T_CLOCK => {
                self.clock_timer();
                self.dirty = self.scene.view != View::Hidden;
            }
            T_OPEN => {
                self.stop_timer(T_OPEN);
                if matches!(self.scene.view, View::Rest | View::Slim | View::Popup) && self.cursor_inside() {
                    let v = self.page_under_cursor();
                    self.show(v);
                }
            }
            T_BACK => self.sum_up(),
            T_FRONT => {
                self.front_changed(false);
                self.settle = self.settle.saturating_sub(1);
                match window::look_again(self.settle, self.full) {
                    Some(ms) => self.timer(T_FRONT, ms),
                    None => self.stop_timer(T_FRONT),
                }
            }
            T_CLOSE if self.hold > 0 => self.hold = if self.cursor_inside() { 0 } else { self.hold - 1 },
            T_CLOSE => {
                self.outside = if (if self.scene.typing() { unsafe { GetForegroundWindow() == self.hwnd } } else { self.cursor_inside() || self.drag.is_some() }) || self.pinned { 0 } else { self.outside + 1 };
                // Even if focus could not be taken, the typing view does not stay stuck open.
                if self.outside >= if self.scene.view.types() { 6 } else { 2 } {
                    self.close(false);
                } else if self.outside > 0 && self.scene.hover.take().is_some() {
                    self.dirty = true;
                }
            }
            T_POPUP => {
                self.stop_timer(T_POPUP);
                if self.scene.view == View::Popup {
                    self.show(self.base);
                }
            }
            T_PROGRESS => self.dirty = true,
            T_DUE => self.ring(),
            T_ALARM => self.look_at_alarms(),
            T_WAIT => self.tell_waiting(),
            T_WAVE => self.play_preview(),
            T_TIMER => {
                // Windows timers fire late and stop during sleep: seconds are counted from the clock.
                let past = self.ticked.elapsed().as_secs();
                self.ticked += std::time::Duration::from_secs(past);
                self.timer(T_TIMER, 1005 - self.ticked.elapsed().as_millis().min(1000) as u32);
                if pages::timer_tick(&mut self.scene.timer, past as u32) {
                    self.stop_timer(T_TIMER);
                    // The timer counts on every perch; the sound comes from one.
                    if self.side.is_none() {
                        unsafe {
                            let _ = MessageBeep(MB_ICONASTERISK);
                        }
                    }
                    self.popup(Popup { icon: '\u{E916}', title: i18n::t("perch.timers.times_up").into(), level: None, track: false, ms: 8000, target: Some(Goal::Page(View::Timer)) });
                }
                self.dirty = true;
            }
            T_LAYOUT => {
                self.stop_timer(T_LAYOUT);
                self.lay_out();
                self.scene.top = 0;
                let _ = self.bright_tx.send(brightness::Cmd::Find);
                self.options_changed();
            }
            _ => {}
        }
    }

    /// Shows due reminders and sets the clock for the next one. The main perch keeps the order.
    pub(super) fn ring(&mut self) {
        if self.side.is_some() {
            return self.stop_timer(T_DUE);
        }
        self.read_missed();
        let now = sys::now();
        let resting = (self.off || self.free()) && !self.reminding();
        if let Some(i) = self.scene.tasks.iter().position(|t| !t.done && !t.rang && t.due.is_some_and(|d| d <= now)) {
            let due = self.scene.tasks[i].due.unwrap_or(0);
            if self.beeped < due {
                self.beeped = now;
                unsafe {
                    let _ = MessageBeep(MB_ICONASTERISK);
                }
            }
            if !resting {
                return self.timer(T_DUE, 2000);
            }
            self.scene.tasks[i].rang = true;
            let title = self.scene.tasks[i].text.clone();
            tasks::save(&mut self.scene.tasks);
            others::pass(self.hwnd, News::Tasks(self.scene.tasks.clone()));
            self.announce('\u{EA8F}', title, REMINDER_MS, Some(Goal::Page(View::Tasks)));
        } else if let Some(r) = reminders::next(&self.reminders).filter(|r| r.due <= now) {
            if self.beeped < r.due {
                self.beeped = now;
                unsafe {
                    let _ = MessageBeep(MB_ICONASTERISK);
                }
            }
            if !resting {
                return self.timer(T_DUE, 2000);
            }
            self.reminders.retain(|o| *o != r);
            reminders::put(&notes_dir(), r.note, None);
            reminders::tell();
            // Meanwhile the note may have been deleted.
            if let Some(name) = tools::note_title(&notes_dir(), r.note) {
                let title = if now - r.due > reminders::LATE { i18n::tf("perch.timers.missed", &[("name", &name)]) } else { name };
                self.announce('\u{E70B}', title, REMINDER_MS, Some(Goal::Note(r.note)));
            }
        }
        let next = [tasks::next_due(&self.scene.tasks), reminders::next(&self.reminders).map(|r| r.due)].into_iter().flatten().min();
        match next {
            _ if disk::stuck(&tasks::path()) || disk::stuck(&reminders::path(&notes_dir())) => self.timer(T_DUE, 5000),
            // At most a minute per step: corrects itself after sleep or a clock change.
            Some(d) => self.timer(T_DUE, ((d - now).clamp(0, 60) * 1000).max(500) as u32),
            None => self.stop_timer(T_DUE),
        }
    }

    /// Files that could not be read before are looked at again.
    fn read_missed(&mut self) {
        if disk::stuck(&tasks::path()) && tasks::join_missed(&mut self.scene.tasks) {
            others::pass(self.hwnd, News::Tasks(self.scene.tasks.clone()));
            self.dirty = true;
        }
        if disk::stuck(&reminders::path(&notes_dir()))
            && let Some(all) = reminders::load(&notes_dir())
        {
            self.reminders = all;
        }
    }

    /// The notes changed them, or the perch has just started.
    pub(super) fn read_reminders(&mut self) {
        if self.side.is_none() {
            if let Some(all) = reminders::load(&notes_dir()) {
                self.reminders = all;
            }
            self.ring();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The perch itself on a hidden desktop, without its services, without sound, with notes of its own.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn it_reminds_of_notes() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
        let run = || unsafe {
            let desk = CreateDesktopW(w!("WinPerchReminderTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            let hwnd = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let (tx, news) = channel();
            let wires = Wires { media: channel().0, audio: channel().0, bright: channel().0, radio: channel().0, clip: channel().0, notes: channel().0, badges: channel().0, stats: channel().0 };
            let mut app = App::with(hwnd, None, Outbox { tx, hwnd: hwnd.0 as isize }, news, wires);
            app.beeped = i64::MAX;
            app.scene.tasks.clear();
            (app.full, app.scene.view, app.base) = (false, View::Rest, View::Rest);
            let (dir, now) = (notes_dir(), sys::now());
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("5.txt"), "☐ Dişçiyi ara\nsaat sor").unwrap();
            std::fs::write(dir.join("6.txt"), "Kira").unwrap();
            // 6 was missed, 7 is no longer there, 5 is due, 8 is still to come.
            for (note, due) in [(6, now - 7200), (7, now - 60), (5, now - 1), (8, now + 3000)] {
                reminders::put(&dir, note, Some(due));
            }
            let shown = |app: &App| app.scene.popup.as_ref().map(|p| (p.title.clone(), p.target));
            let left = || reminders::load(&dir).unwrap().iter().map(|r| r.note).collect::<Vec<_>>();
            app.on_message(reminders::WM_REMINDERS, WPARAM(0), LPARAM(0));
            assert_eq!(shown(&app), Some((i18n::tf("perch.timers.missed", &[("name", &"Kira")]), Some(Goal::Note(6)))));
            assert_eq!(left(), [7, 5, 8]);
            // The next one waits until that bubble is gone; the one without a note says nothing.
            app.on_message(WM_TIMER, WPARAM(T_DUE), LPARAM(0));
            assert_eq!(left(), [7, 5, 8]);
            for _ in 0..2 {
                (app.scene.view, app.scene.popup) = (View::Rest, None);
                app.on_message(WM_TIMER, WPARAM(T_DUE), LPARAM(0));
            }
            assert_eq!(shown(&app), Some(("Dişçiyi ara".into(), Some(Goal::Note(5)))));
            assert_eq!(left(), [8]);
            std::fs::remove_dir_all(&dir).unwrap();
            // Its end belongs to a real perch: tray icon, conversions.
            std::mem::forget(app);
        };
        std::thread::spawn(run).join().unwrap();
    }
}
