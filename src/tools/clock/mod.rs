//! The clock's window: alarms, a stopwatch and the time in other cities. The perch rings the alarms.

mod cities;
mod view;
mod watch;

use super::frame::{Frame, WM_MOUSELEAVE};
use crate::alarms::{self, Alarm, WM_ALARMS};
use crate::input::Input;
use crate::own::{self, Own};
use crate::window::Program;
use crate::{clips, i18n, keys, log, perch, sys};
use std::path::{Path, PathBuf};
use view::{Edit, Field, Part, Scene, Tab};
use watch::Watch;
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

const T_TICK: usize = 1;
/// While the stopwatch is seen running.
const FAST_MS: u32 = 33;
const SLOW_MS: u32 = 1000;
const NAME_MAX: usize = 60;

pub struct Clock {
    frame: Frame,
    /// Folder everything is kept in.
    home: PathBuf,
    tab: Tab,
    alarms: Vec<Alarm>,
    edit: Option<Edit>,
    watch: Watch,
    world: Vec<usize>,
    /// Search for a city and what it found.
    search: Option<(Input, Vec<usize>)>,
    top: usize,
    hover: Option<Part>,
    down: Option<Part>,
    /// When the next alarm rings.
    next: String,
    /// The minute on the screen.
    minute: i64,
}

impl Clock {
    pub fn new(hwnd: HWND) -> Result<Self> {
        let c = Self::with(Frame::new(hwnd, Own::Clock, |_| view::SIZE, None)?, &log::dir());
        c.frame.show();
        Ok(c)
    }

    fn with(frame: Frame, home: &Path) -> Self {
        let watch = Watch::load(&home.join("stopwatch.txt"));
        let mut c = Self {
            frame,
            home: home.into(),
            // A running stopwatch is what one comes back for.
            tab: if watch.running() { Tab::Watch } else { Tab::Alarms },
            alarms: Vec::new(),
            edit: None,
            watch,
            world: cities::load(&home.join("cities.txt")),
            search: None,
            top: 0,
            hover: None,
            down: None,
            next: String::new(),
            minute: 0,
        };
        c.read_alarms();
        c.tick();
        c
    }

    fn scene(&self) -> Scene<'_> {
        Scene {
            tab: self.tab,
            alarms: &self.alarms,
            edit: self.edit.as_ref(),
            watch: &self.watch,
            now: watch::now(),
            world: &self.world,
            search: self.search.as_ref().map(|(t, f)| (t, &f[..])),
            top: self.top,
            hover: self.hover,
            next: &self.next,
        }
    }

    fn read_alarms(&mut self) {
        if let Some(all) = alarms::load(&self.home.join("alarms.txt")) {
            self.alarms = all;
        }
        self.alarms.sort_by_key(|a| a.at);
        self.alarms_changed();
    }

    /// The perch may have rung one of them since they were read.
    fn change_alarms(&mut self, f: impl FnOnce(&mut Vec<Alarm>)) {
        alarms::change(&self.home.join("alarms.txt"), &mut self.alarms, perch::CLASS, f);
        self.alarms.sort_by_key(|a| a.at);
        self.alarms_changed();
    }

    fn alarms_changed(&mut self) {
        self.top = self.top.min(self.last_top());
        self.next = match alarms::next(&self.alarms) {
            None => String::new(),
            // Nobody is there to ring it.
            Some(_) if own::windows_of(perch::CLASS).next().is_none() => i18n::t("tools.clock.nobody_rings").into(),
            Some(a) => match (a.next - sys::now() + 59) / 60 {
                m if m < 1440 => i18n::tf("tools.clock.rings_in", &[("time", &cities::span(m.max(1)))]),
                m if m < 2880 => i18n::t("tools.clock.rings_in_day").into(),
                m => i18n::tf("tools.clock.rings_in_days", &[("n", &(m / 1440))]),
            },
        };
        self.frame.dirty = true;
    }

    /// Redraws what the passing time changes and sets the clock for the next time.
    fn tick(&mut self) {
        let hidden = unsafe { IsIconic(self.frame.hwnd) }.as_bool();
        let fast = self.tab == Tab::Watch && self.watch.running() && !hidden;
        self.frame.dirty |= fast;
        let minute = sys::now() / 60;
        if minute != self.minute {
            self.minute = minute;
            self.alarms_changed();
        }
        unsafe { SetTimer(Some(self.frame.hwnd), T_TICK, if fast { FAST_MS } else { SLOW_MS }, None) };
    }

    /// Rows the open list can be scrolled by.
    fn last_top(&self) -> usize {
        let (n, seen) = match (&self.search, self.tab) {
            (Some((_, found)), _) => (found.len(), view::SLIM_ROWS),
            (_, Tab::Alarms) => (self.alarms.len(), view::ROWS),
            (_, Tab::Watch) => (self.watch.laps.len(), view::LAPS),
            (_, Tab::World) => (self.world.len(), view::ROWS),
        };
        n.saturating_sub(seen)
    }

    fn part_at(&self, (x, y): (f32, f32)) -> Option<Part> {
        view::parts(&self.scene()).into_iter().find(|(r, _)| r.has(x, y)).map(|(_, p)| p)
    }

    fn press(&mut self, p: Part, x: f32) {
        match p {
            Part::Tab(t) => (self.tab, self.top) = (t, 0),
            Part::Add if self.tab == Tab::World => {
                self.search = Some((Input::default(), cities::found("")));
                self.top = 0;
            }
            Part::Add => {
                let at = sys::now().rem_euclid(86_400) / 60;
                self.edit = Some(Edit { id: None, hour: (at / 60 + 1) % 24, minute: 0, days: 0, name: Input::default(), field: Field::Hour, typed: 0 });
            }
            Part::Alarm(i) => {
                let a = &self.alarms[i];
                self.edit = Some(Edit { id: Some(a.id), hour: a.at / 60, minute: a.at % 60, days: a.days, name: a.name.clone().into(), field: Field::Hour, typed: 0 });
            }
            Part::Switch(i) => {
                let (id, on) = (self.alarms[i].id, self.alarms[i].on);
                self.change_alarms(|all| {
                    if let Some(a) = all.iter_mut().find(|a| a.id == id) {
                        if on { a.on = false } else { a.set(sys::now()) }
                    }
                });
            }
            Part::Remove(usize::MAX) => {
                if let Some(id) = self.edit.take().and_then(|e| e.id) {
                    self.change_alarms(|all| all.retain(|a| a.id != id));
                }
            }
            Part::Remove(i) => {
                self.world.remove(i);
                self.save_world();
            }
            Part::Field(f) => {
                if let Some(e) = &mut self.edit {
                    (e.field, e.typed) = (f, 0);
                    if let (Field::Name, Some(g)) = (f, &mut self.frame.gfx) {
                        e.name.click(g, crate::measure::TYPED, x - view::inside(view::name_line()).x);
                    }
                }
            }
            Part::Step(f, up) => self.step(f, up),
            Part::Day(d) => {
                if let Some(e) = &mut self.edit {
                    e.days ^= 1 << d;
                }
            }
            Part::Save => self.keep(),
            Part::Back => (self.edit, self.search, self.top) = (None, None, 0),
            Part::Turn => self.with_watch(|w, now| w.turn(now)),
            Part::Lap => self.with_watch(Watch::lap),
            Part::Clear => self.with_watch(|w, _| *w = Watch::default()),
            Part::Pick(i) => {
                if let Some(city) = self.search.take().and_then(|(_, found)| found.get(i).copied()) {
                    if !self.world.contains(&city) {
                        self.world.push(city);
                    }
                    self.save_world();
                    self.top = self.last_top();
                }
            }
        }
        self.frame.dirty = true;
        self.tick();
    }

    fn save_world(&mut self) {
        cities::save(&self.home.join("cities.txt"), &self.world);
        self.top = self.top.min(self.last_top());
    }

    fn with_watch(&mut self, f: impl FnOnce(&mut Watch, i64)) {
        f(&mut self.watch, watch::now());
        self.watch.save(&self.home.join("stopwatch.txt"));
        self.top = 0;
    }

    fn step(&mut self, f: Field, up: bool) {
        let Some(e) = &mut self.edit else { return };
        let by = if up { 1 } else { -1 };
        match f {
            Field::Hour => e.hour = (e.hour + by).rem_euclid(24),
            Field::Minute => e.minute = (e.minute + by).rem_euclid(60),
            Field::Name => return,
        }
        e.typed = 0;
        self.frame.dirty = true;
    }

    /// The alarm that was being set is ready.
    fn keep(&mut self) {
        let Some(e) = self.edit.take() else { return };
        let id = e.id.unwrap_or(watch::now() as u64);
        let mut a = Alarm { id, at: e.hour * 60 + e.minute, days: e.days, on: true, next: 0, name: e.name.trim().into() };
        a.set(sys::now());
        self.change_alarms(|all| match all.iter_mut().find(|o| o.id == id) {
            Some(old) => *old = a,
            None => all.push(a),
        });
    }

    /// `held`: it was already down and is only repeated.
    fn key(&mut self, key: VIRTUAL_KEY, held: bool) {
        let ctrl = keys::ctrl();
        if ctrl && key == VK_V {
            // Written as if it was typed.
            let copied = clips::take_line(self.frame.hwnd.0 as isize).unwrap_or_default();
            return copied.chars().take(NAME_MAX).for_each(|c| self.typed(c));
        }
        if let Some(e) = &mut self.edit {
            match (key, e.field) {
                (VK_ESCAPE, _) => return self.press(Part::Back, 0.0),
                (VK_RETURN, _) => return self.press(Part::Save, 0.0),
                (VK_TAB, f) => {
                    e.field = match f {
                        Field::Hour => Field::Minute,
                        Field::Minute => Field::Name,
                        Field::Name => Field::Hour,
                    };
                    e.typed = 0;
                }
                (VK_BACK, Field::Name) => drop(e.name.erase()),
                (_, Field::Name) => drop(e.name.key(key, ctrl)),
                (VK_UP | VK_DOWN, f) => self.step(f, key == VK_UP),
                (VK_LEFT, _) => (e.field, e.typed) = (Field::Hour, 0),
                (VK_RIGHT, _) => (e.field, e.typed) = (Field::Minute, 0),
                _ => {}
            }
        } else if let Some((typed, _)) = &mut self.search {
            match key {
                VK_ESCAPE => return self.press(Part::Back, 0.0),
                VK_RETURN => return self.press(Part::Pick(0), 0.0),
                VK_BACK => {
                    typed.erase();
                    self.look_up();
                }
                VK_DELETE => {
                    typed.key(key, ctrl);
                    self.look_up();
                }
                _ => drop(typed.key(key, ctrl)),
            }
        } else {
            match key {
                VK_ESCAPE => self.frame.close(),
                VK_SPACE | VK_RETURN | VK_L if held => {}
                VK_SPACE | VK_RETURN if self.tab == Tab::Watch => return self.press(Part::Turn, 0.0),
                VK_L if self.tab == Tab::Watch => return self.press(Part::Lap, 0.0),
                _ => {}
            }
        }
        self.frame.dirty = true;
    }

    fn typed(&mut self, c: char) {
        if c.is_control() {
            return;
        }
        if let Some(e) = &mut self.edit {
            let (value, end) = match e.field {
                Field::Hour => (&mut e.hour, 24),
                Field::Minute => (&mut e.minute, 60),
                Field::Name => {
                    e.name.write([c], NAME_MAX);
                    self.frame.dirty = true;
                    return;
                }
            };
            let Some(d) = c.to_digit(10).map(i64::from) else { return };
            // The first digit starts anew; one that does not fit after it does too.
            let both = *value * 10 + d;
            *value = if e.typed == 1 && both < end { both } else { d };
            e.typed = if e.typed == 1 && both < end || d * 10 >= end { 2 } else { 1 };
            if e.typed == 2 {
                (e.field, e.typed) = (Field::Minute, 0);
            }
        } else if let Some((typed, _)) = &mut self.search {
            typed.write([c], NAME_MAX);
            self.look_up();
        }
        self.frame.dirty = true;
    }

    fn look_up(&mut self) {
        if let Some((typed, found)) = &mut self.search {
            *found = cities::found(typed);
        }
        self.top = 0;
    }

    /// `by`: rows, up being positive.
    fn wheel(&mut self, by: i32, at: (f32, f32)) {
        if self.edit.is_some() {
            if let Some(Part::Field(f) | Part::Step(f, _)) = self.part_at(at) {
                (0..by.abs()).for_each(|_| self.step(f, by > 0));
            }
            return;
        }
        self.top = self.top.saturating_add_signed(-by as isize).min(self.last_top());
        self.hover = self.part_at(at);
        self.frame.dirty = true;
    }
}

impl Program for Clock {
    fn moving(&self) -> bool {
        false
    }

    fn frame(&mut self) {
        if !self.frame.dirty {
            return;
        }
        // The frame draws while the rest of the clock is looked at.
        let mut frame = std::mem::replace(&mut self.frame, Frame::empty());
        let scene = self.scene();
        frame.paint(|g, t, _| view::draw(g, t, &scene));
        self.frame = frame;
    }

    fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) {
        if self.frame.on(msg, wp, lp, false) {
            return;
        }
        let at = self.frame.at(lp);
        match msg {
            WM_MOUSEMOVE => {
                let hover = self.part_at(at);
                self.frame.dirty |= hover != self.hover;
                self.hover = hover;
            }
            WM_MOUSELEAVE => (self.hover, self.frame.dirty) = (None, true),
            WM_LBUTTONDOWN => self.down = self.part_at(at),
            WM_LBUTTONUP => {
                let down = self.down.take();
                if let Some(p) = self.part_at(at).filter(|p| down == Some(*p)) {
                    self.press(p, at.0);
                    self.hover = self.part_at(at);
                }
            }
            WM_CAPTURECHANGED => self.down = None,
            WM_MOUSEWHEEL => self.wheel(keys::notches(wp), self.frame.at_screen(lp)),
            WM_KEYDOWN => self.key(VIRTUAL_KEY(wp.0 as u16), lp.0 >> 30 & 1 == 1),
            WM_CHAR => {
                if let Some(c) = char::from_u32(wp.0 as u32) {
                    self.typed(c);
                }
            }
            WM_TIMER if wp.0 == T_TICK => self.tick(),
            WM_ALARMS => self.read_alarms(),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::glass_queue;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
    use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize};
    use windows::core::w;

    fn click(c: &mut Clock, part: Part) {
        let r = view::parts(&c.scene()).into_iter().find(|x| x.1 == part).unwrap_or_else(|| panic!("{part:?} is not there")).0;
        // Beside the switch that lies on the right of a row.
        let s = c.frame.scale;
        let (x, y) = ((r.x + r.w / 4.0) * s, (r.y + r.h / 2.0) * s);
        for m in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP] {
            c.on_message(m, WPARAM(0), LPARAM((x as i32 | (y as i32) << 16) as isize));
            c.frame();
        }
    }

    fn write(c: &mut Clock, text: &str) {
        text.chars().for_each(|k| c.on_message(WM_CHAR, WPARAM(k as usize), LPARAM(0)));
        c.frame();
    }

    fn key(c: &mut Clock, k: VIRTUAL_KEY) {
        c.on_message(WM_KEYDOWN, WPARAM(k.0 as usize), LPARAM(0));
        c.frame();
    }

    /// The real window on its own hidden desktop, keeping its files in a folder of its own.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn alarms_laps_and_cities() {
        let run = || unsafe {
            let desk = CreateDesktopW(w!("WinPerchClockTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = glass_queue().unwrap();
            let home = std::env::temp_dir().join(format!("winperch-clock-{}", std::process::id()));
            std::fs::create_dir_all(&home).unwrap();
            let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let mut c = Clock::with(Frame::new(hwnd, Own::Clock, |_| view::SIZE, None).unwrap(), &home);
            c.frame();
            // Typed: 07:45, on Mondays, with a name.
            click(&mut c, Part::Add);
            write(&mut c, "745");
            assert_eq!(c.edit.as_ref().map(|e| (e.hour, e.minute)), Some((7, 45)));
            click(&mut c, Part::Step(Field::Minute, true));
            click(&mut c, Part::Step(Field::Hour, false));
            click(&mut c, Part::Day(0));
            click(&mut c, Part::Field(Field::Name));
            write(&mut c, "Okul 1");
            key(&mut c, VK_BACK);
            key(&mut c, VK_RETURN);
            let saved = alarms::load(&home.join("alarms.txt")).unwrap();
            assert!(saved == c.alarms && saved.len() == 1);
            assert_eq!((saved[0].at, saved[0].days, &*saved[0].name, saved[0].on), (6 * 60 + 46, 1, "Okul", true));
            assert!(saved[0].next > sys::now() && !c.next.is_empty());
            click(&mut c, Part::Switch(0));
            assert!(!c.alarms[0].on && c.next.is_empty());
            // Changed, not doubled; giving up changes nothing.
            click(&mut c, Part::Alarm(0));
            write(&mut c, "23");
            key(&mut c, VK_ESCAPE);
            assert_eq!(c.alarms[0].at, 406);
            click(&mut c, Part::Alarm(0));
            write(&mut c, "2359");
            click(&mut c, Part::Save);
            assert_eq!((c.alarms.len(), c.alarms[0].at, c.alarms[0].on), (1, 1439, true));
            click(&mut c, Part::Alarm(0));
            click(&mut c, Part::Remove(usize::MAX));
            assert!(c.alarms.is_empty() && alarms::load(&home.join("alarms.txt")).unwrap().is_empty());
            // The stopwatch goes on in a new window.
            click(&mut c, Part::Tab(Tab::Watch));
            click(&mut c, Part::Turn);
            std::thread::sleep(std::time::Duration::from_millis(30));
            click(&mut c, Part::Lap);
            let again = Watch::load(&home.join("stopwatch.txt"));
            assert!(again.running() && again.laps.len() == 1 && again.total(watch::now()) >= 30);
            key(&mut c, VK_SPACE);
            assert!(!c.watch.running());
            // Held down it repeats; that is one press.
            for _ in 0..3 {
                c.on_message(WM_KEYDOWN, WPARAM(VK_SPACE.0 as usize), LPARAM(1 << 30));
            }
            assert!(!c.watch.running());
            click(&mut c, Part::Clear);
            assert!(c.watch.fresh());
            // Cities: found by a part of the name, added once, removed.
            click(&mut c, Part::Tab(Tab::World));
            let n = c.world.len();
            for _ in 0..2 {
                click(&mut c, Part::Add);
                write(&mut c, "dub");
                click(&mut c, Part::Pick(0));
            }
            assert!(c.world.len() == n + 1 && cities::load(&home.join("cities.txt")) == c.world);
            // Deleting forward looks again too.
            click(&mut c, Part::Add);
            write(&mut c, "dub");
            key(&mut c, VK_HOME);
            [VK_DELETE; 3].into_iter().for_each(|k| key(&mut c, k));
            assert_eq!(c.search.as_ref().map(|(t, found)| (t.len(), found.len())), Some((0, cities::CITIES.len())));
            key(&mut c, VK_ESCAPE);
            click(&mut c, Part::Remove(0));
            assert!(c.world.len() == n && c.frame.gfx.is_some());
            drop(c);
            std::fs::remove_dir_all(&home).unwrap();
        };
        std::thread::spawn(run).join().unwrap();
    }
}
