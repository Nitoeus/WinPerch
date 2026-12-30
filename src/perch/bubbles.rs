//! Bubbles: short messages on the closed perch. One worth telling a little later waits until there is room for it.

use super::*;

pub(super) const REMINDER_MS: u32 = 10_000;
/// A summary after full screen and other news that takes a moment to read.
pub(super) const SUMMARY_MS: u32 = 5000;
pub(super) const BATTERY: char = '\u{E945}';

/// A volume or a track is old news in a moment, and notifications are counted anyway.
fn waits(p: &Popup) -> bool {
    matches!(p.ms, REMINDER_MS | SUMMARY_MS) || !p.track && p.target.is_some_and(|t| t != Goal::Page(View::Notes))
}

impl App {
    /// Can a bubble come up? It still shows the perch hidden by the option; not in full screen.
    pub(super) fn free(&self) -> bool {
        match self.scene.view {
            View::Rest | View::Slim | View::Popup => true,
            View::Hidden => !self.full && !self.off,
            _ => false,
        }
    }

    /// The bubble on the screen, unless it is that of an alarm.
    fn bubble(&self) -> Option<&Popup> {
        self.scene.popup.as_ref().filter(|_| self.scene.view == View::Popup)
    }

    /// Something is being read that nothing else may ride over.
    pub(super) fn reminding(&self) -> bool {
        self.alarm_shown() || self.bubble().is_some_and(|p| matches!(p.ms, REMINDER_MS | SUMMARY_MS))
    }

    /// Bubble shown on this and the other perches together.
    pub(super) fn announce(&mut self, icon: char, title: String, ms: u32, target: Option<Goal>) {
        others::pass(self.hwnd, News::Say { icon, title: title.clone(), ms, target });
        self.popup(Popup { icon, title, level: None, track: false, ms, target });
    }

    pub(super) fn say(&mut self, icon: char, title: &str) {
        self.popup(Popup { icon, title: title.into(), level: None, track: false, ms: 1500, target: None });
    }

    pub(super) fn popup(&mut self, p: Popup) {
        // The open page tells it itself; a perch not shown here leaves it to the others.
        if p.target == Some(Goal::Page(self.scene.view)) {
            return;
        }
        if !self.free() {
            // Notifications are counted separately; volume and track bubbles are not summarised.
            if let (Some(a), Some(to)) = (&mut self.away, p.target) {
                if !p.track && to != Goal::Page(View::Notes) {
                    a.missed(p.title);
                }
                return;
            }
            if self.off {
                return;
            }
        }
        // An alarm stays until it is answered; over a reminder only the next one may come.
        if !self.free() || self.alarm_shown() || self.reminding() && p.ms != REMINDER_MS {
            if waits(&p) {
                self.waiting.retain(|o| o.title != p.title);
                self.waiting.push(p);
            }
            return;
        }
        // A bubble of the same kind (volume scrolling) is updated without fading.
        let same = self.bubble().is_some_and(|o| o.level.is_some() && p.level.is_some());
        // Reminders and summaries stay long enough to read; the others' duration is chosen.
        let ms = if matches!(p.ms, REMINDER_MS | SUMMARY_MS) { p.ms } else { p.ms * [60, 100, 180][options::get(Opt::SayTime).min(2) as usize] / 100 };
        self.scene.popup = Some(p);
        if self.scene.view == View::Popup && !same {
            self.fade.snap(0.0);
        }
        self.show(View::Popup);
        self.timer(T_POPUP, ms);
    }

    /// Makes room for the bubble of an alarm; what was being read comes again after it.
    pub(super) fn set_bubble_aside(&mut self) {
        self.stop_timer(T_POPUP);
        let shown = self.scene.view == View::Popup;
        if let Some(p) = self.scene.popup.take().filter(|p| shown && waits(p)) {
            self.waiting.insert(0, p);
        }
    }

    /// The view has changed: what waits may have its room now, or needs no telling any more.
    pub(super) fn call_waiting(&mut self) {
        let v = self.scene.view;
        self.waiting.retain(|p| p.target != Some(Goal::Page(v)));
        if !self.waiting.is_empty() && self.free() && v != View::Popup {
            self.timer(T_WAIT, 400);
        }
    }

    /// The first bubble that waits; the next one follows when it is gone.
    pub(super) fn tell_waiting(&mut self) {
        self.stop_timer(T_WAIT);
        if self.free() && self.scene.view != View::Popup && !self.waiting.is_empty() {
            let p = self.waiting.remove(0);
            self.popup(p);
        }
    }

    /// Page to open when the cursor stays on the closed perch: that of the bubble there, unless it wants the keyboard.
    pub(super) fn page_under_cursor(&mut self) -> View {
        match self.bubble().and_then(|p| p.target) {
            Some(Goal::Page(v)) if !v.types() => v,
            _ => self.first_page(),
        }
    }

    /// A click on the closed perch; on a bubble it goes where that leads.
    pub(super) fn tapped(&mut self) {
        match self.bubble().and_then(|p| p.target) {
            Some(Goal::Note(id)) => {
                own::open_note(id);
                self.show(self.base);
            }
            Some(Goal::Page(v)) => self.open_page(v),
            // It was only there to be read.
            None if self.reminding() => self.show(self.base),
            None => {
                let v = self.first_page();
                self.show(v);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::input::tests::on_a_hidden_desktop;
    use super::*;

    fn bubble(title: &str, ms: u32, target: Option<Goal>) -> Popup {
        Popup { icon: ' ', title: title.into(), level: None, track: false, ms, target }
    }

    fn shown(app: &App) -> Option<&str> {
        app.bubble().map(|p| p.title.as_str())
    }

    /// Clicks in the middle of the closed perch.
    fn click(app: &mut App) {
        let (x, y) = ((view::CANVAS_W / 2.0 * app.scale) as i32, (8.0 * app.scale) as i32);
        app.on_message(WM_LBUTTONDOWN, WPARAM(0), LPARAM((x | y << 16) as isize));
    }

    #[test]
    #[ignore = "opens a hidden desktop"]
    fn a_bubble_opens_its_own_page() {
        on_a_hidden_desktop("WinPerchBubbleTest", |app| {
            app.popup(bubble("1.5.0", SUMMARY_MS, Some(Goal::Page(View::Update))));
            click(app);
            assert!(app.scene.view == View::Update);
            app.close(false);
            // One that leads nowhere is only read.
            app.popup(bubble("battery", SUMMARY_MS, None));
            click(app);
            assert!(app.scene.view == View::Rest);
            // The cursor stays on it: the timer, not the music.
            app.popup(bubble("time", 8000, Some(Goal::Page(View::Timer))));
            assert!(app.page_under_cursor() == View::Timer);
            app.popup(bubble("tasks", 3000, Some(Goal::Page(View::Tasks))));
            assert!(app.page_under_cursor() == View::Home);
        });
    }

    #[test]
    #[ignore = "opens a hidden desktop"]
    fn what_comes_while_a_page_is_open_is_told_after_it() {
        on_a_hidden_desktop("WinPerchWaitTest", |app| {
            app.show(View::Controls);
            app.popup(bubble("time", 8000, Some(Goal::Page(View::Timer))));
            app.popup(bubble("time", 8000, Some(Goal::Page(View::Timer))));
            app.popup(bubble("1.5.0", SUMMARY_MS, Some(Goal::Page(View::Update))));
            app.say(' ', "volume");
            assert!(app.scene.view == View::Controls && app.waiting.len() == 2);
            // Seen on its own page: no need to tell it.
            app.show(View::Update);
            app.close(false);
            app.on_timer(T_WAIT);
            assert_eq!(shown(app), Some("time"));
            // Nothing rides over a reminder; what is worth it comes after.
            app.popup(bubble("reminder", REMINDER_MS, None));
            app.say(' ', "volume");
            app.popup(bubble("made", 3500, Some(Goal::Page(View::Convert))));
            assert_eq!(shown(app), Some("reminder"));
            app.on_timer(T_POPUP);
            app.on_timer(T_WAIT);
            assert_eq!(shown(app), Some("made"));
            app.on_timer(T_POPUP);
            app.on_timer(T_WAIT);
            assert!(app.scene.view == View::Rest && app.waiting.is_empty());
            // In a game they are summed up instead.
            (app.full, app.away) = (true, Some(Away::new(0)));
            app.show(View::Hidden);
            app.popup(bubble("made", 3500, Some(Goal::Page(View::Convert))));
            assert!(app.waiting.is_empty() && app.away.as_ref().unwrap().summary(0).as_deref() == Some("made"));
        });
    }
}
