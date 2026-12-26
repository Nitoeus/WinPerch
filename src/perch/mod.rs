//! UI process: window, messages, state transitions.

mod alarm;
mod away;
mod input;
mod news;
pub mod others;
pub mod pages;
mod rest;
mod timers;
mod tray_icon;
pub mod view;

pub use rest::{rest_for, rest_shape};
use input::raw_key;
use rest::rest_as;

use crate::alarms::WM_ALARMS;
use crate::reminders::{self, Reminder, WM_REMINDERS};
use crate::anim::{Beat, Spring};
use crate::convert::{self, Job};
use crate::gfx::Gfx;
use crate::options::{self, Opt};
use crate::popup::{self, Row, Spot};
use crate::service::{News, Outbox, WM_NEWS};
use crate::i18n;
use crate::sys;
use away::Away;
use others::Wires;
use view::{Goal, Act, Popup, Scene, Section, Shape, View};
use crate::flow::Flow;
use crate::shadow::{self, Shadow};
use crate::window::{self, FrontWatch, Program, WM_FRONT, WM_PICTURES, WM_SETTINGS, WM_SHOOT, WM_SIZES, taskbar_created};
use crate::focus::is_overlay;
use crate::{audio, badges, bands, brightness, clips, dock, drop as drops, log, media, notes, own, picker, quiet, radios, shot, sides, size, spectrum, stats, taskbar, tasks, theme, tools, update};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Diagnostics::Debug::MessageBeep;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

/// `WM_SETTINGS` with this opens the page of the newer version.
pub const OPEN_UPDATE: usize = 3;
pub const CLASS: PCWSTR = w!("WinPerch.Perch");
/// Perches of other screens.
pub const SIDE: PCWSTR = w!("WinPerch.SidePerch");
const WM_TRAY: u32 = WM_APP + 2;

const T_CLOCK: usize = 1;
const T_OPEN: usize = 2;
const T_CLOSE: usize = 3;
const T_POPUP: usize = 4;
const T_PROGRESS: usize = 5;
const T_LAYOUT: usize = 6;
const T_DUE: usize = 7;
const T_ALARM: usize = 11;
const T_WAVE: usize = 12;
const T_FRONT: usize = 9;
const T_BACK: usize = 10;
const T_TIMER: usize = 8;

pub const K_SEARCH: i32 = 1;
const K_UP: i32 = 2;
const K_DOWN: i32 = 3;
const K_MUTE: i32 = 4;
const K_SHOT: i32 = 5;
const K_COLOR: i32 = 6;

const VOLUME_STEP: f32 = 0.02;
const LOW_BATTERY: u8 = 20;
/// About 10 seconds in 180 ms ticks.
const HOLD: u8 = 55;
/// About 3 seconds: a page became smaller under the cursor.
const SHRUNK: u8 = 16;
const REMINDER_MS: u32 = 10_000;
/// Summary shown after returning from full screen.
const SUMMARY_MS: u32 = 5000;
/// A dropped file waits this many seconds for a choice.
const FORGET: u64 = 60;

pub fn run(supervisor: u32) -> Result<()> {
    size::load();
    options::load();
    pages::load_tabs();
    std::thread::spawn(crate::defaults::refresh);
    follow_supervisor(supervisor);
    if sys::setting(dock::SETTING) {
        dock::begin();
    }
    dock::winkey::sync();
    let done = window::run(CLASS, |hwnd| {
        let mut app = App::new(hwnd)?;
        app.start();
        Ok(Box::new(app))
    });
    others::close();
    dock::close();
    done
}

/// If the supervisor is killed, nobody else is left to bring the taskbar back.
fn follow_supervisor(pid: u32) {
    std::thread::spawn(move || unsafe {
        if let Ok(p) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            WaitForSingleObject(p, INFINITE);
        }
        if let Ok(h) = FindWindowW(CLASS, None) {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        dock::close();
        // A stuck window must not keep the process alive.
        std::thread::sleep(std::time::Duration::from_secs(2));
        taskbar::restore();
        std::process::exit(0);
    });
}

pub struct App {
    hwnd: HWND,
    /// Name of the side screen; None on the main screen.
    side: Option<String>,
    monitor: HMONITOR,
    /// Not shown on this screen. The main perch stays on; a side perch closes.
    off: bool,
    /// A full-screen app is on its screen.
    full: bool,
    /// Last open page.
    last_page: View,
    /// Reminder that came while the side perch was busy.
    late: Option<Popup>,
    /// The notification count when a side perch opens is not counted as new.
    counted: bool,
    gfx: Option<Gfx>,
    scale: f32,
    shadow: Shadow,
    scene: Scene,
    /// How many more times to look after the foreground changes, until things settle.
    settle: u32,
    /// What was missed during game mode.
    away: Option<Away>,
    /// View to return to when a bubble or panel closes: Rest, Slim or Hidden.
    base: View,
    w: Spring,
    h: Spring,
    y: Spring,
    radius: Spring,
    fade: Spring,
    moving: bool,
    /// Bodies of the last frames, newest first. The screen shows a frame a little later than it is drawn.
    trail: [Shape; 3],
    /// Part of the window that is seen and catches the mouse, in pixels.
    region: RECT,
    dirty: bool,
    flow: Flow,
    beat: Beat,
    outside: u8,
    /// A page opened while the cursor is away stays open this many ticks until the cursor arrives.
    hold: u8,
    drag: Option<Act>,
    /// Last cursor position.
    cursor: (f32, f32),
    query_id: u64,
    came_from: HWND,
    caps: bool,
    caps_down: bool,
    watch: FrontWatch,
    media_tx: Sender<media::Cmd>,
    audio_tx: Sender<audio::Cmd>,
    bright_tx: Sender<brightness::Cmd>,
    radio_tx: Sender<radios::Cmd>,
    out: Outbox,
    clip_tx: Sender<clips::Cmd>,
    notes_tx: Sender<notes::Cmd>,
    badges_tx: Sender<badges::Cmd>,
    stats_tx: Sender<stats::Cmd>,
    /// A reminder ringing while hidden is heard once; the bubble comes when the perch is visible.
    beeped: i64,
    alarms: Vec<crate::alarms::Alarm>,
    reminders: Vec<Reminder>,
    news: Receiver<News>,
    job_id: u64,
    job_stop: Arc<AtomicBool>,
    dropped: Instant,
    /// The last second the countdown counted.
    ticked: Instant,
    /// Only in development builds: keep the panel open (for screenshots).
    pinned: bool,
}

impl App {
    fn new(hwnd: HWND) -> Result<Self> {
        let (tx, news) = channel();
        let out = Outbox { tx, hwnd: hwnd.0 as isize };
        let (media_tx, rx) = channel();
        media::start(out.clone(), media_tx.clone(), rx);
        let (audio_tx, rx) = channel();
        audio::start(out.clone(), audio_tx.clone(), rx);
        let (bright_tx, rx) = channel();
        brightness::start(out.clone(), rx);
        let (radio_tx, rx) = channel();
        radios::start(out.clone(), radio_tx.clone(), rx);
        let (clip_tx, rx) = channel();
        clips::start(out.clone(), rx);
        let (notes_tx, rx) = channel();
        notes::start(out.clone(), rx);
        let badges_tx = badges::connect(out.clone());
        let (stats_tx, rx) = channel();
        stats::start(out.clone(), rx);
        update::start(out.clone());
        let wires = Wires { media: media_tx, audio: audio_tx, bright: bright_tx, radio: radio_tx, clip: clip_tx, notes: notes_tx, badges: badges_tx, stats: stats_tx };
        Ok(Self::with(hwnd, None, out, news, wires))
    }

    /// Perch of a side screen; its services are those of the main perch.
    pub(in crate::perch) fn side(hwnd: HWND, screen: String, wires: Wires) -> (Self, Outbox) {
        let (tx, news) = channel();
        let out = Outbox { tx, hwnd: hwnd.0 as isize };
        (Self::with(hwnd, Some(screen), out.clone(), news, wires), out)
    }

    fn wires(&self) -> Wires {
        Wires {
            media: self.media_tx.clone(),
            audio: self.audio_tx.clone(),
            bright: self.bright_tx.clone(),
            radio: self.radio_tx.clone(),
            clip: self.clip_tx.clone(),
            notes: self.notes_tx.clone(),
            badges: self.badges_tx.clone(),
            stats: self.stats_tx.clone(),
        }
    }

    fn with(hwnd: HWND, side: Option<String>, out: Outbox, news: Receiver<News>, wires: Wires) -> Self {
        let mut scene = Scene {
            view: View::Rest,
            media: None,
            volume: None,
            mixer: Default::default(),
            mic_muted: None,
            brightness: None,
            wifi: None,
            bluetooth: None,
            dark: sys::dark_mode(),
            battery: sys::battery(),
            popup: None,
            query: Default::default(),
            hits: Vec::new(),
            picked: 0,
            hover: None,
            hotkey: "",
            clips: Vec::new(),
            tasks: tasks::load(),
            top: 0,
            dock: false,
            autostart: sys::autostart(),
            screen_list: Vec::new(),
            own_windows: false,
            dock_style: dock::bar::DockStyle::Floating,
            tucks: false,
            section: Section::Look,
            lift: None,
            tint: None,
            game_mode: true,
            job: Job::Empty,
            over: None,
            month: sys::now().div_euclid(theme::DAY),
            day: sys::now().div_euclid(theme::DAY),
            shot: None,
            shot_key: false,
                color_key: false,
                ringing: None,
                defaults: Vec::new(),
                song_at: 0.0,
                song: [0.0; crate::bands::BANDS],
            notes: notes::State::default(),
            unread_notes: 0,
            timer: view::TimerState::default(),
            stats: stats::Snapshot::default(), own_icons: Vec::new(), jots: Vec::new(), update: update::State::default(),
        };
        scene.read_settings();
        let k = view::shape(&scene);
        Self {
            hwnd,
            off: side.is_none() && !others::shown(None),
            counted: side.is_none(),
            side,
            monitor: HMONITOR::default(),
            full: false,
            last_page: View::Home,
            late: None,
            gfx: None,
            scale: 1.0,
            shadow: Shadow::new(),
            scene,
            settle: 0,
            away: None,
            base: View::Rest,
            w: Spring::new(k.w, 0.36, 0.82),
            h: Spring::new(k.h, 0.36, 0.86),
            y: Spring::new(k.y, 0.30, 1.0),
            radius: Spring::new(k.radius, 0.30, 1.0),
            fade: Spring::new(1.0, 0.26, 1.0),
            moving: false,
            trail: [k; 3],
            region: RECT::default(),
            dirty: true,
            flow: Flow::default(),
            beat: Beat::default(),
            outside: 0,
            hold: 0,
            drag: None,
            cursor: (0.0, 0.0),
            query_id: 0,
            came_from: HWND::default(),
            caps: unsafe { GetKeyState(VK_CAPITAL.0 as i32) } & 1 != 0,
            caps_down: false,
            watch: FrontWatch::new(),
            media_tx: wires.media,
            audio_tx: wires.audio,
            bright_tx: wires.bright,
            radio_tx: wires.radio,
            out,
            clip_tx: wires.clip,
            notes_tx: wires.notes,
            badges_tx: wires.badges,
            stats_tx: wires.stats,
            beeped: 0,
            alarms: Vec::new(),
            reminders: Vec::new(),
            news,
            job_id: 0,
            job_stop: Arc::default(),
            dropped: Instant::now(),
            ticked: Instant::now(),
            pinned: cfg!(debug_assertions) && std::env::var_os("WINPERCH_PIN").is_some(),
        }
    }

    fn start(&mut self) {
        window::hear_alt_f4();
        unsafe {
            self.lay_out();
            // Shortcuts, clipboard and the icon are only on the main perch.
            if self.side.is_none() {
                others::sync(&self.out, &self.wires());
                self.tray(NIM_ADD);
                self.keys(true);
                // For Caps Lock: raw input instead of a keyboard hook, does not slow typing down. Because of it
                // a keyboard hook in this process is not called while our window is in front (see `winkey`).
                let keyboard = RAWINPUTDEVICE { usUsagePage: 1, usUsage: 6, dwFlags: RIDEV_INPUTSINK, hwndTarget: self.hwnd };
                let _ = RegisterRawInputDevices(&[keyboard], size_of::<RAWINPUTDEVICE>() as u32);
                let _ = AddClipboardFormatListener(self.hwnd);
            }
            self.front_changed(true);
            self.clock_timer();
            drops::accept(self.hwnd, self.out.clone());
            self.read_reminders();
            self.read_alarms();
            if self.scene.view != View::Hidden {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
                self.shadow.show(true);
            }
        }
    }

    fn timer(&self, id: usize, ms: u32) {
        unsafe { SetTimer(Some(self.hwnd), id, ms, None) };
    }

    /// Every second if seconds are shown, otherwise every minute.
    fn clock_timer(&self) {
        let each_second = options::on(Opt::Seconds) && self.scene.view == View::Rest;
        self.timer(T_CLOCK, if each_second { sys::ms_to_next_second() } else { sys::ms_to_next_minute() });
    }

    fn run_timer(&mut self) {
        self.ticked = Instant::now();
        if self.scene.timer.running { self.timer(T_TIMER, 1000) } else { self.stop_timer(T_TIMER) }
        self.dirty = true;
    }

    fn stop_timer(&self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), id);
        }
    }

    /// Puts the window at the top centre of its screen and builds the drawing surface for that screen.
    fn lay_out(&mut self) {
        unsafe {
            let own = sides::screens().into_iter().find(|s| self.side.as_ref().map_or(s.main, |n| !s.main && s.name == *n));
            if own.is_none() && self.side.is_some() {
                // A screen was removed or became the main screen.
                return self.post(WM_CLOSE, 0);
            }
            let monitor = own.map_or_else(|| MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY), |s| s.handle);
            self.monitor = monitor;
            let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let _ = GetMonitorInfoW(monitor, &mut info);
            let (mut dx, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            // An enlarged perch does not overflow the screen.
            let widest = (info.rcMonitor.right - info.rcMonitor.left) as f32 / view::CANVAS_W;
            self.scale = (dx as f32 / 96.0 * size::factor(size::PERCH)).min(widest);
            let (w, h) = ((view::CANVAS_W * self.scale).ceil() as i32, (view::CANVAS_H * self.scale).ceil() as i32);
            let x = info.rcMonitor.left + (info.rcMonitor.right - info.rcMonitor.left - w) / 2;
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, info.rcMonitor.top, w, h, SWP_NOACTIVATE);
            // A second surface cannot be attached to the same window: the old one is dropped first.
            self.gfx = None;
            match Gfx::new(self.hwnd, w as u32, h as u32, self.scale) {
                Ok(g) => self.gfx = Some(g),
                Err(e) => {
                    log::line(&format!("could not set up the drawing surface: {e}"));
                    self.timer(T_LAYOUT, 1000);
                }
            }
            // The shadow reaches a little further below the page.
            let tall = ((view::CANVAS_H + shadow::DROP * 2.0) * self.scale).ceil() as i32;
            self.shadow.place(self.hwnd, x, info.rcMonitor.top, w, tall, self.scale);
            self.set_region();
            self.dirty = true;
        }
    }

    fn post(&self, msg: u32, wp: usize) {
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), msg, WPARAM(wp), LPARAM(0));
        }
    }

    /// Settings changed on this or another perch.
    fn options_changed(&mut self) {
        self.scene.read_settings();
        if self.side.is_none() {
            others::sync(&self.out, &self.wires());
        }
        self.off = !others::shown(self.side.as_deref());
        self.clock_timer();
        self.front_changed(false);
        self.animate();
    }

    /// Clicks are caught only over the perch, also while it moves: the rest of the canvas is not seen, and a
    /// click there belongs to the window behind.
    fn set_region(&mut self) {
        let goal = view::shape(&self.scene);
        let [a, b, c] = self.trail;
        let r = if self.moving { view::reach(&[goal, a, b, c]) } else { view::reach(&[goal]) };
        let px = |v: f32| (v * self.scale).round() as i32;
        let region = RECT { left: px(r.x - 1.0), top: 0, right: px(r.x + r.w + 1.0), bottom: px(r.h + 1.0) };
        if std::mem::replace(&mut self.region, region) != region {
            unsafe { SetWindowRgn(self.hwnd, Some(CreateRectRgnIndirect(&region)), false) };
        }
    }

    /// The body as it is drawn now.
    fn body(&self) -> Shape {
        Shape { w: self.w.value, h: self.h.value, y: self.y.value, radius: self.radius.value }
    }

    fn animate(&mut self) {
        let k = view::shape(&self.scene);
        if (k.w, k.h) != (self.w.target, self.h.target) {
            // The last row was deleted: the page must not close because the cursor is now below it.
            let before = Shape { w: self.w.target, h: self.h.target, ..k };
            if self.hold == 0 && self.scene.view.is_page() && !self.scene.typing() && self.cursor_over(&before) && !self.cursor_inside() {
                self.hold = SHRUNK;
            }
            // Opens with a slight bounce; closes sooner and without one.
            let grows = k.w * k.h > self.w.value * self.h.value;
            let (seconds, w, h) = if grows { (0.40, 0.80, 0.86) } else { (0.30, 1.0, 1.0) };
            self.w.tune(seconds, w);
            self.h.tune(seconds, h);
        }
        (self.w.target, self.h.target, self.y.target, self.radius.target) = (k.w, k.h, k.y, k.radius);
        self.fade.target = 1.0;
        if !sys::animated() {
            for s in self.springs() {
                s.snap(s.target);
            }
        }
        if !self.moving {
            self.moving = true;
            self.beat.start();
            self.trail = [self.body(); 3];
            self.set_region();
        }
        self.dirty = true;
    }

    fn springs(&mut self) -> [&mut Spring; 5] {
        [&mut self.w, &mut self.h, &mut self.y, &mut self.radius, &mut self.fade]
    }

    fn show(&mut self, v: View) {
        let before = self.scene.view;
        if before == v {
            return self.animate();
        }
        let inside = self.cursor_inside();
        if let Some(p) = pages::of(before) {
            p.closed(self);
        }
        self.scene.view = v;
        if let Some(p) = pages::of(v) {
            p.opened(self);
        }
        self.scene.hover = None;
        self.scene.top = 0;
        self.drag = None;
        // The page before may have been larger, with the button that opened this one below its end.
        self.hold = if inside && v.is_page() && !v.types() && !self.cursor_inside() { HOLD } else { 0 };
        let open = |v: View| v.is_page();
        // Open views share the same heading; it must not fade and reappear when switching.
        if !(open(before) && open(v)) {
            self.fade.snap(0.0);
        }
        if v != View::Popup {
            self.stop_timer(T_POPUP);
        }
        if before == View::Hidden {
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            }
            self.shadow.show(true);
        }
        if open(v) {
            if pages::tab_on(v) && !v.types() && !matches!(v, View::Settings | View::Update) {
                self.last_page = v;
            }
            self.outside = 0;
            self.scene.dark = sys::dark_mode();
            size::follow(self.scene.view == View::Settings);
            self.scene.battery = sys::battery();
            self.timer(T_CLOSE, 180);
        } else {
            self.stop_timer(T_CLOSE);
        }
        self.progress_timer();
        if options::on(Opt::Seconds) {
            self.clock_timer();
        }
        self.animate();
        // Show now if a reminder is waiting because a panel was open or a game was running.
        if matches!(v, View::Rest | View::Slim) || self.free() {
            self.timer(T_DUE, 400);
        }
    }

    /// Can a bubble come up? It still shows the perch hidden by the option; not in full screen.
    fn free(&self) -> bool {
        match self.scene.view {
            View::Rest | View::Slim | View::Popup => true,
            View::Hidden => !self.full && !self.off,
            _ => false,
        }
    }

    /// Bubble shown on this and the other perches together.
    fn announce(&mut self, icon: char, title: String, ms: u32, target: Option<Goal>) {
        others::pass(self.hwnd, News::Say { icon, title: title.clone(), ms, target });
        self.popup(Popup { icon, title, level: None, track: false, ms, target });
    }

    fn list_changed(&mut self) {
        self.scene.top = self.scene.top.min(self.scene.rows().saturating_sub(view::ROWS));
        self.scene.hover = None;
        self.animate();
    }

    pub(in crate::perch) fn notes_changed(&mut self) {
        self.scene.top = self.scene.top.min(self.scene.notes.all.len().saturating_sub(pages::NOTES_SHOWN));
        self.scene.hover = None;
        self.animate();
    }

    fn open_page(&mut self, v: View) {
        if pages::of(v).is_none() {
            return;
        }
        if v == View::Settings {
            size::follow(true);
        }
        let typed = self.scene.view.types();
        self.scene.query.clear();
        if v.types() {
            self.take_focus();
        }
        self.show(v);
        if typed && !v.types() {
            unsafe {
                let _ = SetForegroundWindow(self.came_from);
            }
        }
    }

    /// Page to open when the cursor arrives: music unless a file or result is waiting.
    fn first_page(&mut self) -> View {
        // A file dropped and forgotten must not show up on every opening.
        if matches!(self.scene.job, Job::Ready(_)) && self.dropped.elapsed().as_secs() > FORGET {
            self.scene.job = Job::Empty;
        }
        let v = match self.scene.job {
            Job::Empty if options::on(Opt::First) => self.last_page,
            Job::Empty => View::Home,
            _ => return View::Convert,
        };
        // A page whose tab is hidden does not open on its own; nor do those that want typing.
        if pages::tab_on(v) { v } else { pages::tabs().map(|t| t.0).find(|v| !v.types()).unwrap_or(View::Settings) }
    }

    fn take_focus(&mut self) {
        unsafe {
            let front = GetForegroundWindow();
            if front != self.hwnd {
                self.came_from = front;
            }
            let _ = SetForegroundWindow(self.hwnd);
            let _ = SetFocus(Some(self.hwnd));
        }
    }

    /// The progress bar refreshes only while music plays and is visible.
    fn progress_timer(&self) {
        let playing = self.scene.media.as_ref().is_some_and(|m| m.playing && m.duration > 0.0);
        match self.scene.view {
            View::Home if playing => self.timer(T_PROGRESS, 500),
            View::Slim if playing => self.timer(T_PROGRESS, 4000),
            _ => self.stop_timer(T_PROGRESS),
        }
    }

    /// When we take the volume keys, Windows' own volume flyout does not open. In a game or full-screen video
    /// all keys are released: search does not open over the game.
    fn keys(&mut self, on: bool) {
        unsafe {
            let _ = UnregisterHotKey(Some(self.hwnd), K_SEARCH);
            let choices = [(MOD_ALT, "Alt+Space"), (MOD_CONTROL | MOD_ALT, "Ctrl+Alt+Space")];
            let taken = choices.into_iter().filter(|_| on).find(|(mods, _)| RegisterHotKey(Some(self.hwnd), K_SEARCH, *mods | MOD_NOREPEAT, VK_SPACE.0 as u32).is_ok());
            self.scene.hotkey = taken.map_or("", |t| t.1);
            let _ = UnregisterHotKey(Some(self.hwnd), K_SHOT);
            self.scene.shot_key = on && RegisterHotKey(Some(self.hwnd), K_SHOT, MOD_CONTROL | MOD_NOREPEAT, VK_SNAPSHOT.0 as u32).is_ok();
            let _ = UnregisterHotKey(Some(self.hwnd), K_COLOR);
            self.scene.color_key = on && RegisterHotKey(Some(self.hwnd), K_COLOR, MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT, VK_SNAPSHOT.0 as u32).is_ok();
        }
        for (id, key) in [(K_UP, VK_VOLUME_UP), (K_DOWN, VK_VOLUME_DOWN), (K_MUTE, VK_VOLUME_MUTE)] {
            unsafe {
                let _ = if on { RegisterHotKey(Some(self.hwnd), id, HOT_KEY_MODIFIERS(0), key.0 as u32) } else { UnregisterHotKey(Some(self.hwnd), id) };
            }
        }
    }

    fn popup(&mut self, p: Popup) {
        if !self.free() {
            if self.side.is_some() && p.ms == REMINDER_MS {
                self.late = Some(p);
                return;
            }
            // Notifications are counted separately; volume and track bubbles are not summarised.
            if let (Some(a), Some(to)) = (&mut self.away, p.target)
                && !p.track
                && to != Goal::Page(View::Notes)
            {
                a.missed(p.title);
            }
            return;
        }
        // An alarm stays until it is answered.
        if self.alarm_shown() {
            if self.side.is_some() && p.ms == REMINDER_MS {
                self.late = Some(p);
            }
            return;
        }
        // A volume or track bubble must not ride over a reminder.
        if self.reminding() && p.ms != REMINDER_MS {
            return;
        }
        // A bubble of the same kind (volume scrolling) is updated without fading.
        let same = self.scene.view == View::Popup && self.scene.popup.as_ref().is_some_and(|o| o.level.is_some() && p.level.is_some());
        // Reminders and summaries stay long enough to read; the others' duration is chosen.
        let ms = if matches!(p.ms, REMINDER_MS | SUMMARY_MS) { p.ms } else { p.ms * [60, 100, 180][options::get(Opt::SayTime).min(2) as usize] / 100 };
        self.scene.popup = Some(p);
        if self.scene.view == View::Popup && !same {
            self.fade.snap(0.0);
        }
        self.show(View::Popup);
        self.timer(T_POPUP, ms);
    }

    fn say(&mut self, icon: char, title: &str) {
        self.popup(Popup { icon, title: title.into(), level: None, track: false, ms: 1500, target: None });
    }

    /// Chooses the resting style based on the foreground window.
    fn front_changed(&mut self, new_window: bool) {
        unsafe {
            let front = GetForegroundWindow();
            if front == self.hwnd {
                return;
            }
            if new_window {
                self.settle = window::SETTLE;
                self.timer(T_FRONT, 150);
                self.watch.follow(front);
                // Other "topmost" windows coming forward must not cover the perch.
                if !shot::choosing() {
                    let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                    self.shadow.under(self.hwnd);
                }
            }
            let real = rest_for(front, self.monitor);
            let full = real == View::Hidden;
            let entered = full != self.full;
            if entered {
                self.full = full;
                if self.side.is_none() {
                    self.full_screen(full);
                    self.keys(!full);
                }
            }
            let base = rest_as(real, self.off, options::get(Opt::Big));
            if base == self.base && !entered {
                return;
            }
            self.base = base;
            // A perch hidden by the option does not close its open page; it goes when the cursor leaves.
            let resting = matches!(self.scene.view, View::Rest | View::Slim | View::Hidden);
            if full || resting || (self.off && self.scene.view == View::Popup) {
                self.show(base);
            }
        }
    }

    /// Is a full-screen game or video in front right now? `full` follows a little later.
    fn covered(&self) -> bool {
        rest_for(unsafe { GetForegroundWindow() }, self.monitor) == View::Hidden
    }

    /// Entered or left a full-screen game or video.
    fn full_screen(&mut self, now: bool) {
        if now && self.scene.game_mode {
            self.stop_timer(T_BACK);
            self.away.get_or_insert_with(|| Away::new(self.scene.unread_notes));
            quiet::set(true);
        } else if !now && quiet::on() {
            quiet::set(false);
            // The count may be stale while polled rarely: summarised when a new one comes.
            let _ = self.badges_tx.send(badges::Cmd::Look);
            self.timer(T_BACK, 900);
        }
    }

    fn sum_up(&mut self) {
        if self.away.is_some() && (self.reminding() || !(self.off || self.free())) {
            return self.timer(T_BACK, 2000);
        }
        self.stop_timer(T_BACK);
        if let Some(title) = self.away.take().and_then(|a| a.summary(self.scene.unread_notes)) {
            if self.off {
                others::pass(self.hwnd, News::Say { icon: '\u{E7FC}', title: title.clone(), ms: SUMMARY_MS, target: Some(Goal::Page(View::Notes)) });
            }
            self.popup(Popup { icon: '\u{E7FC}', title, level: None, track: false, ms: SUMMARY_MS, target: Some(Goal::Page(View::Notes)) });
        }
    }

    /// Shows the sound on the bars of the closed perch.
    fn play(&self, levels: &bands::Levels) {
        let muted = self.scene.volume.is_some_and(|(_, muted)| muted);
        if let Some(g) = &self.gfx
            && sys::animated()
        {
            g.play(if muted { [0.0; 4] } else { bands::fewer(levels) });
        }
    }

    fn close(&mut self, give_focus_back: bool) {
        let searching = self.scene.view.types();
        self.show(self.base);
        if searching && give_focus_back {
            unsafe {
                let _ = SetForegroundWindow(self.came_from);
            }
        }
    }
}

impl Program for App {
    fn moving(&self) -> bool {
        self.moving || self.flow.moving()
    }

    /// Draws a frame; does nothing if at rest and nothing changed.
    fn frame(&mut self) {
        if (self.moving || self.flow.moving()) && let Some(g) = &mut self.gfx {
            g.wait();
        }
        if self.moving {
            let dt = self.beat.tick() * sys::tempo();
            let mut done = true;
            for s in self.springs() {
                s.step(dt);
                done &= s.settled();
            }
            self.dirty = true;
            self.trail = [self.body(), self.trail[0], self.trail[1]];
            self.moving = !done;
            self.set_region();
            if done && self.scene.view == View::Hidden {
                unsafe {
                    let _ = ShowWindow(self.hwnd, SW_HIDE);
                }
                self.shadow.show(false);
                if self.off && self.side.is_some() {
                    self.post(WM_CLOSE, 0);
                }
            }
        }
        self.dirty |= self.flow.moving();
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        let now = self.body();
        let Some(g) = &mut self.gfx else {
            (self.moving, self.flow) = (false, Flow::default());
            return self.set_region();
        };
        self.shadow.draw(view::cast(&now));
        self.flow.begin(self.scene.dark);
        g.begin();
        view::draw(g, &self.scene, &now, self.fade.value);
        self.flow.end();
        let bars = view::bars(&self.scene).filter(|_| !self.moving);
        spectrum::want(&self.out, bars.is_some() && sys::animated());
        let _ = g.bars(bars);
        if let Err(e) = g.end() {
            // Driver update, sleep, graphics card reset.
            log::line(&format!("lost the graphics device, rebuilding: {e}"));
            self.gfx = None;
            self.timer(T_LAYOUT, 200);
        }
    }

    fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) {
        let search = msg == WM_HOTKEY && wp.0 == K_SEARCH as usize && self.scene.view != View::Search;
        if (search || msg == WM_SETTINGS) && self.side.is_none() && others::hand_over(msg, wp.0, self.off) {
            return;
        }
        match msg {
            WM_NEWS => {
                while let Ok(n) = self.news.try_recv() {
                    match n {
                        // Only the bars move; the perch is not drawn again.
                        News::Spectrum(levels) => self.play(&levels),
                        n => self.on_news(n),
                    }
                }
            }
            WM_MOUSEMOVE => {
                let (x, y) = self.mouse(lp);
                self.cursor = (x, y);
                if let Some(act) = self.drag {
                    return self.drag_to(act, x);
                }
                if matches!(self.scene.view, View::Rest | View::Slim | View::Popup) && !self.moving && !self.alarm_shown() {
                    // While a reminder is being read, a panel must not open and close it; clicking opens the
                    // list.
                    if self.reminding() {
                        return;
                    }
                    // Short wait: passing over the perch does not open it.
                    return match options::get(Opt::Open) {
                        3 => {}
                        n => self.timer(T_OPEN, [40, 110, 350][n.min(2) as usize]),
                    };
                }
                let hover = view::act_at(&self.scene, x, y);
                if hover != self.scene.hover {
                    self.scene.hover = hover;
                    self.dirty = true;
                }
            }
            WM_LBUTTONDOWN => {
                let (x, y) = self.mouse(lp);
                self.cursor = (x, y);
                if self.alarm_shown() {
                    if let Some(act) = view::act_at(&self.scene, x, y) {
                        self.press(act, x);
                    }
                } else if matches!(self.scene.view, View::Rest | View::Slim | View::Popup) && !view::reach(&[view::shape(&self.scene)]).has(x, y) {
                    // On a page that is still closing, not on the closed perch: it must not open again.
                } else if let Some(Goal::Note(id)) = self.scene.popup.as_ref().filter(|_| self.scene.view == View::Popup).and_then(|p| p.target) {
                    own::open_note(id);
                    self.show(self.base);
                } else if self.reminding() {
                    self.open_page(View::Tasks);
                } else if self.scene.view == View::Popup
                    && let Some(Goal::Page(page)) = self.scene.popup.as_ref().and_then(|p| p.target)
                {
                    self.open_page(page);
                } else if matches!(self.scene.view, View::Rest | View::Slim | View::Popup) {
                    let v = self.first_page();
                    self.show(v);
                } else if let Some(act) = view::act_at(&self.scene, x, y) {
                    if !act.drags() {
                        self.flow.tap();
                    }
                    self.press(act, x);
                }
            }
            WM_LBUTTONUP => {
                self.end_drag();
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
            WM_RBUTTONUP if self.scene.view == View::Search => {
                let (x, y) = self.mouse(lp);
                if let Some(Act::Hit(i)) = view::act_at(&self.scene, x, y) {
                    self.result_menu(i);
                }
            }
            WM_CAPTURECHANGED => {
                // The button was not released, someone else took the mouse: not counted as a click.
                if let Some(l) = &mut self.scene.lift {
                    l.moved = true;
                }
                self.end_drag();
            }
            WM_MOUSEWHEEL => {
                let notches = (wp.0 >> 16) as i16 as f32 / 120.0;
                if pages::of(self.scene.view).is_some_and(|p| p.scroll(self, notches > 0.0)) {
                    return;
                }
                let _ = self.audio_tx.send(audio::Cmd::Step(notches * VOLUME_STEP));
            }
            WM_KEYDOWN if self.scene.typing() => self.on_key(VIRTUAL_KEY(wp.0 as u16)),
            WM_CHAR if self.scene.typing() => self.on_char(wp.0 as u32),
            WM_ACTIVATE if wp.0 & 0xffff == WA_INACTIVE as usize && self.scene.view.types() && !self.pinned => self.close(false),
            WM_ACTIVATE if wp.0 & 0xffff == WA_INACTIVE as usize && self.scene.typing() && !self.pinned => self.end_hex(),
            // Alt+F4 closes the open page, not WinPerch.
            WM_SYSCOMMAND if self.scene.view.is_page() => self.close(true),
            WM_CLIPBOARDUPDATE => drop(self.clip_tx.send(clips::Cmd::Read)),
            WM_HOTKEY => match wp.0 as i32 {
                K_SEARCH if self.scene.view == View::Search => self.close(true),
                K_SEARCH if !self.full => self.open_search(),
                K_UP => drop(self.audio_tx.send(audio::Cmd::Step(VOLUME_STEP))),
                K_DOWN => drop(self.audio_tx.send(audio::Cmd::Step(-VOLUME_STEP))),
                K_SHOT => self.shoot_by_key(false),
                K_COLOR => self.pick_color(),
                K_MUTE => drop(self.audio_tx.send(audio::Cmd::Mute)),
                _ => {}
            },
            WM_INPUT => {
                let Some((key, down)) = raw_key(lp) else { return };
                if key != VK_CAPITAL {
                    return;
                }
                // Repeats while held down do not change state.
                if down && !std::mem::replace(&mut self.caps_down, down) {
                    self.caps = !self.caps;
                    if options::on(Opt::SayCaps) {
                        let title = if self.caps { i18n::t("perch.caps_lock_on") } else { i18n::t("perch.caps_lock_off") };
                        self.announce('\u{E72E}', title.into(), 1500, None);
                    }
                }
                self.caps_down = down;
            }
            WM_TIMER => self.on_timer(wp.0),
            WM_ALARMS => self.read_alarms(),
            WM_REMINDERS => self.read_reminders(),
            WM_FRONT => self.front_changed(wp.0 != 0),
            WM_SHOOT => self.shoot_by_key(wp.0 != 0),
            WM_PICTURES => self.in_pictures(wp.0 != 0),
            WM_SETTINGS if wp.0 == 0 => self.open_settings(),
            WM_SETTINGS if wp.0 == 2 => {
                self.scene.section = view::Section::Wave;
                self.scene.top = 0;
                self.open_settings();
            }
            WM_SETTINGS if wp.0 == OPEN_UPDATE => {
                self.open_page(View::Update);
                self.hold = HOLD;
            }
            WM_SETTINGS if self.scene.view == View::Mixer => self.close(false),
            WM_SETTINGS => {
                self.open_page(View::Mixer);
                self.hold = HOLD;
            }
            WM_DISPLAYCHANGE | WM_DPICHANGED => self.timer(T_LAYOUT, 300),
            // 1: perch size, 2: colours, 3: options changed.
            WM_SIZES => {
                if self.side.is_none() {
                    others::tell(WM_SIZES, wp.0);
                }
                match wp.0 {
                    1 => self.lay_out(),
                    3 => self.options_changed(),
                    _ => self.dirty = true,
                }
            }
            WM_SETTINGCHANGE => {
                self.scene.dark = sys::dark_mode();
                size::follow(self.scene.view == View::Settings);
                self.dirty = true;
            }
            WM_POWERBROADCAST => {
                self.on_power();
                self.ring();
                self.look_at_alarms();
            }
            WM_TRAY if matches!(lp.0 as u32 & 0xffff, WM_RBUTTONUP | WM_LBUTTONUP) => self.tray_menu(),
            m if m == taskbar_created() && self.side.is_none() => self.tray(NIM_ADD),
            _ => {}
        }
    }
}

impl Drop for App {
    fn drop(&mut self) {
        self.job_stop.store(true, Ordering::Relaxed);
        if matches!(self.scene.job, Job::Running { .. }) {
            drops::BUSY.store(false, Ordering::Relaxed);
        }
        match &self.side {
            Some(name) => others::left(name),
            None => {
                convert::wait();
                self.tray(NIM_DELETE);
            }
        }
    }
}

const MAX_QUERY: usize = 120;
