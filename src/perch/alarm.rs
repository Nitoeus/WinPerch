//! Ringing alarms: the sound, and the bubble that stays until it is answered.

use super::*;
use crate::alarms::{self, Alarm};
use crate::gfx::{Align, Font, Gfx, Rect};
use crate::measure::{R_MEDIUM, SMALL, STRONG};
use crate::own::Own;
use crate::{disk, plate};
use std::time::Duration;
use view::{CANVAS_W, TOP};
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_LOOP, SND_NODEFAULT};
use windows::core::HSTRING;

/// How long it sounds if nobody answers.
const SOUND: Duration = Duration::from_secs(60);
/// In a full-screen game there is nothing to click to silence it.
const SHORT: Duration = Duration::from_secs(20);
/// The file could not be read: how long until the next try.
const AGAIN_MS: u32 = 5000;
pub(super) const SIZE: (f32, f32) = (340.0, 104.0);
const LABEL: Font = Font::new(120, 500);

/// The alarm the bubble tells about.
pub struct Ringing {
    pub alarm: Alarm,
    /// Found too late to ring.
    pub missed: bool,
    /// When the sound ends; None: silent.
    pub until: Option<Instant>,
}

fn sound(on: bool) {
    if cfg!(test) {
        return;
    }
    let windows = std::env::var("windir").unwrap_or_else(|_| "C:\\Windows".into());
    let file = HSTRING::from(format!("{windows}\\Media\\Alarm01.wav"));
    unsafe {
        if !on {
            let _ = PlaySoundW(PCWSTR::null(), None, Default::default());
        } else if !PlaySoundW(&file, None, SND_FILENAME | SND_ASYNC | SND_LOOP | SND_NODEFAULT).as_bool() {
            let _ = MessageBeep(MB_ICONASTERISK);
        }
    }
}

/// Tests keep away from the alarms of the user.
fn file() -> std::path::PathBuf {
    if cfg!(test) { std::env::temp_dir().join(format!("winperch-alarms-{}", std::process::id())) } else { alarms::path() }
}

impl App {
    /// The clock changed them, or the perch has just started.
    pub(super) fn read_alarms(&mut self) {
        if self.side.is_none() {
            // Those known before stay if they cannot be read right now.
            if let Some(all) = alarms::load(&file()) {
                self.alarms = all;
            }
            self.look_at_alarms();
        }
    }

    /// Rings what is due and sets the clock for the next look.
    pub(super) fn look_at_alarms(&mut self) {
        if self.side.is_some() {
            return;
        }
        if disk::stuck(&file())
            && let Some(all) = alarms::load(&file())
        {
            self.alarms = all;
        }
        self.ring_alarms();
        if let Some(r) = &mut self.scene.ringing {
            if r.until.take_if(|u| *u <= Instant::now()).is_some() {
                sound(false);
            }
            if self.off && r.until.is_none() {
                self.scene.ringing = None;
            } else if self.free() && !self.alarm_shown() {
                self.set_bubble_aside();
                self.show(View::Popup);
            }
            return self.timer(T_ALARM, 1000);
        }
        match alarms::next(&self.alarms) {
            _ if disk::stuck(&file()) => self.timer(T_ALARM, AGAIN_MS),
            // At most a minute per step: corrects itself after sleep or a clock change.
            Some(a) => self.timer(T_ALARM, ((a.next - sys::now()).clamp(0, 60) * 1000).max(500) as u32),
            None => self.stop_timer(T_ALARM),
        }
    }

    /// One sounds at a time. One whose sound has ended holds nothing back: it is told again after those that ring.
    fn ring_alarms(&mut self) {
        let now = sys::now();
        let sounds = self.scene.ringing.as_ref().is_some_and(|r| r.until.is_some());
        if !sounds && alarms::next(&self.alarms).is_some_and(|a| a.next <= now) {
            let mut late = Vec::new();
            let due = alarms::change(&file(), &mut self.alarms, Own::Clock.class(), |all| {
                std::iter::from_fn(|| alarms::take_due(all, now)).find_map(|(a, missed)| if missed { late.push(a); None } else { Some(a) })
            });
            self.unheard.extend(late);
            if let Some(alarm) = due {
                self.unheard.extend(self.scene.ringing.take().map(|r| r.alarm));
                sound(true);
                self.tell_alarm(Ringing { alarm, missed: false, until: Some(Instant::now() + if self.full || self.off { SHORT } else { SOUND }) });
            }
        }
        if self.scene.ringing.is_none() && !self.unheard.is_empty() {
            let alarm = self.unheard.remove(0);
            self.tell_alarm(Ringing { alarm, missed: true, until: None });
        }
    }

    fn tell_alarm(&mut self, r: Ringing) {
        if self.off {
            others::pass(self.hwnd, News::Say { icon: '\u{E823}', title: title(&r.alarm, r.missed), ms: REMINDER_MS, target: None });
        }
        self.scene.ringing = Some(r);
        self.dirty = true;
    }

    pub(super) fn alarm_shown(&self) -> bool {
        self.scene.alarm_shown()
    }

    pub(super) fn answer_alarm(&mut self, again: bool) {
        let Some(r) = self.scene.ringing.take() else { return };
        sound(false);
        if again {
            alarms::change(&file(), &mut self.alarms, Own::Clock.class(), |all| alarms::snooze(all, r.alarm.id, sys::now()));
        }
        self.show(self.base);
        self.look_at_alarms();
    }
}

fn title(a: &Alarm, missed: bool) -> String {
    let name = if a.name.is_empty() { i18n::t("perch.alarm.alarm") } else { &a.name };
    if missed { i18n::tf("perch.alarm.missed", &[("name", &name)]) } else { name.into() }
}

fn body() -> Rect {
    Rect::new((CANVAS_W - SIZE.0) / 2.0, TOP, SIZE.0, SIZE.1)
}

pub(super) fn zones(r: &Ringing) -> Vec<(Rect, Act)> {
    let b = body();
    let (w, y) = ((b.w - 38.0) / 2.0, b.y + 58.0);
    if r.missed {
        return vec![(Rect::new(b.x + 14.0, y, b.w - 28.0, 34.0), Act::StopAlarm)];
    }
    vec![(Rect::new(b.x + 14.0, y, w, 34.0), Act::Snooze), (Rect::new(b.x + 24.0 + w, y, w, 34.0), Act::StopAlarm)]
}

pub(super) fn draw(g: &mut Gfx, s: &Scene, r: &Ringing) {
    let (t, b) = (&s.theme(), body());
    g.icon('\u{E823}', Rect::new(b.x + 16.0, b.y + 8.0, 28.0, 42.0), 200, s.accent());
    let time = sys::time_text(r.alarm.at);
    let clock = Font::new(200, 600);
    let w = g.width(&time, clock) + 4.0;
    g.text(&time, Rect::new(b.x + b.w - 18.0 - w, b.y + 8.0, w, 42.0), clock, t.ink);
    g.text(&title(&r.alarm, r.missed), Rect::new(b.x + 56.0, b.y + 8.0, b.w - 84.0 - w, 42.0), STRONG, t.ink);
    for (at, act) in zones(r) {
        let main = act == Act::StopAlarm;
        plate::filled(g, t, at, R_MEDIUM, main.then(|| s.accent()));
        plate::hover(g, t, at, R_MEDIUM, s.hover == Some(act));
        let text = match act {
            Act::Snooze => i18n::tf("perch.alarm.snooze", &[("n", &alarms::SNOOZE_MIN)]),
            _ if r.missed => i18n::t("perch.alarm.ok").into(),
            _ => i18n::t("perch.alarm.stop").into(),
        };
        g.text(&text, at, if main { LABEL } else { SMALL }.align(Align::Center), if main { t.surface } else { t.ink });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::snapshot;

    fn ringing(missed: bool) -> Scene {
        let alarm = Alarm { id: 1, at: 450, days: 0, on: true, next: 0, name: "Fırındaki kek".into() };
        let ringing = Some(Ringing { alarm, missed, until: None });
        Scene { ringing, popup: None, ..view::tests::scene(View::Popup) }
    }

    #[test]
    fn the_answers_fit_the_bubble() {
        for missed in [false, true] {
            let s = ringing(missed);
            let (area, all) = (view::hot(&s), view::zones(&s));
            assert_eq!(all.len(), if missed { 1 } else { 2 });
            for (r, _) in &all {
                assert!(area.has(r.x, r.y) && area.has(r.x + r.w - 1.0, r.y + r.h - 1.0));
                assert!(view::act_at(&s, r.x + 5.0, r.y + 5.0).is_some());
            }
            // Another bubble or an open page is not the alarm's.
            assert!(!Scene { view: View::Home, ..ringing(missed) }.alarm_shown());
        }
    }

    /// The perch itself on a hidden desktop, without its services and without sound.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn it_rings_until_it_is_answered() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
        let run = || unsafe {
            let desk = CreateDesktopW(w!("WinPerchAlarmTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            let hwnd = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let (tx, news) = channel();
            let wires = Wires { media: channel().0, audio: channel().0, bright: channel().0, radio: channel().0, clip: channel().0, notes: channel().0, badges: channel().0, stats: channel().0 };
            let mut app = App::with(hwnd, None, Outbox { tx, hwnd: hwnd.0 as isize }, news, wires);
            let now = sys::now();
            let due = |id, late: i64| Alarm { id, at: 450, days: 0, on: true, next: now - late, name: format!("a{id}") };
            alarms::change(&file(), &mut Vec::new(), w!("WinPerch.Nobody"), |all| all.extend([due(1, 1), due(2, 0), due(3, 7200)]));
            // In a game it sounds, but the bubble waits. One too late to ring does not keep it from that.
            (app.full, app.scene.view, app.base) = (true, View::Hidden, View::Hidden);
            app.on_message(WM_ALARMS, WPARAM(0), LPARAM(0));
            let rings = |app: &App| app.scene.ringing.as_ref().map(|r| (r.alarm.id, r.missed, r.until.is_some()));
            assert!(rings(&app) == Some((1, false, true)) && !app.alarm_shown());
            // A reminder on the screen comes back after the alarms.
            (app.full, app.scene.view, app.base) = (false, View::Rest, View::Rest);
            app.popup(Popup { icon: ' ', title: "reminder".into(), level: None, track: false, ms: REMINDER_MS, target: None });
            app.on_message(WM_TIMER, WPARAM(T_ALARM), LPARAM(0));
            assert!(app.alarm_shown());
            let click = |app: &mut App, act: Act| {
                let r = view::zones(&app.scene).into_iter().find(|z| z.1 == act).unwrap().0;
                let (x, y) = (((r.x + 9.0) * app.scale) as i32, ((r.y + 9.0) * app.scale) as i32);
                app.on_message(WM_LBUTTONDOWN, WPARAM(0), LPARAM((x | y << 16) as isize));
            };
            // A volume bubble does not push it away. It is put off for five minutes; the next one was waiting.
            app.say(' ', "x");
            assert!(app.alarm_shown());
            click(&mut app, Act::Snooze);
            assert_eq!(rings(&app), Some((2, false, true)));
            app.on_message(WM_TIMER, WPARAM(T_ALARM), LPARAM(0));
            // Nobody answers. When its sound has ended the next one rings all the same.
            app.scene.ringing.as_mut().unwrap().until = Some(Instant::now());
            alarms::change(&file(), &mut Vec::new(), w!("WinPerch.Nobody"), |all| all.push(due(4, 0)));
            app.on_message(WM_ALARMS, WPARAM(0), LPARAM(0));
            assert_eq!(rings(&app), Some((2, false, false)));
            app.on_message(WM_TIMER, WPARAM(T_ALARM), LPARAM(0));
            assert_eq!(rings(&app), Some((4, false, true)));
            // Those nobody heard are told one after another.
            for id in [3, 2] {
                click(&mut app, Act::StopAlarm);
                assert_eq!(rings(&app), Some((id, true, false)));
                app.on_message(WM_TIMER, WPARAM(T_ALARM), LPARAM(0));
            }
            click(&mut app, Act::StopAlarm);
            assert!(app.scene.ringing.is_none() && app.scene.view == View::Rest);
            app.on_timer(T_WAIT);
            assert_eq!(app.scene.popup.as_ref().map(|p| p.title.as_str()), Some("reminder"));
            let kept = alarms::load(&file()).unwrap();
            assert_eq!(kept.iter().map(|a| a.on).collect::<Vec<_>>(), [true, false, false, false]);
            assert!((299..=305).contains(&(kept[0].next - now)));
            std::fs::remove_file(file()).unwrap();
            // Its end belongs to a real perch: tray icon, conversions.
            std::mem::forget(app);
        };
        std::thread::spawn(run).join().unwrap();
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn alarm_screens() {
        for (missed, dark) in [(false, true), (false, false), (true, true), (true, false)] {
            let s = Scene { dark, ..ringing(missed) };
            let name = format!("alarm-{}{}", if missed { "missed" } else { "rings" }, if dark { "-dark" } else { "-light" });
            snapshot(&name, view::CANVAS_W, view::CANVAS_H, |g| view::draw(g, &s, &view::shape(&s), 1.0));
        }
    }
}
