//! Dock: the bar at the bottom centre, on its own thread of the UI process. Brings Windows' taskbar back when
//! closing.

pub mod bar;
mod drag;
mod fit;
mod front;
mod keep;
mod launch;
mod menus;
mod modules;
mod motion;
mod naming;
mod panel;
pub mod preview;
mod room;
pub mod sides;
mod start;
mod system_menu;
pub mod wave;
mod windows_start;
pub mod winkey;

use crate::apps;
use crate::badges;
use crate::gfx::{Gfx, Rect};
use crate::perch::{self, K_SEARCH, rest_for, view::View};
use crate::net::Net;
use crate::options::{self, Opt};
use crate::popup::{self, Row, Spot};
use crate::service::{News, Outbox, WM_NEWS};
use crate::anim::Beat;
use crate::flow::Flow;
use crate::shadow::Shadow;
use crate::{i18n, sys};
use crate::window::{self, FrontWatch, Program, WM_APPBAR, WM_FRONT, WM_SETTINGS, WM_SIZES, WM_START, WM_WINDOWS};
use crate::{audio, brightness, desks, drop as drops, focus, jump, keys, log, net, notes, own, quiet, radios, size, spectrum, taskbar, theme, tile, tray, wifi};
use bar::*;
use fit::Fit;
use launch::Launched;
use modules::{After, Facts, Hit, desktop, folder};
use motion::Motion;
use room::{Room, Step};
use sides::Wires;
use start::Menu;
use wave::Wave;
use std::sync::Arc;
use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ABN_POSCHANGED;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

pub const CLASS: PCWSTR = w!("WinPerch.Dock");

/// How long Windows' Start may take to close.
const TAKE_OVER: std::time::Duration = std::time::Duration::from_millis(400);
const T_CLOCK: usize = 1;
const T_LAYOUT: usize = 2;
const T_PANEL: usize = 3;
const T_PREVIEW: usize = 4;
const T_TUCK: usize = 5;
const T_ROOM: usize = 6;
const T_FRONT: usize = 7;
const T_JOIN: usize = 8;
const T_DESKTOP: usize = 9;

pub const SETTING: &str = "dock";
/// When on, the dock slides off the bottom edge and comes back when the cursor goes down there.
pub const TUCK: &str = "dock-autohide";

/// Turns the dock on or off from the perch menu.
pub fn set(on: bool) {
    sys::set_setting(SETTING, on);
    winkey::sync();
    if on { begin() } else { close() }
}

/// Changes with every opening and closing we ask for: an earlier dock is then no longer reopened.
static TURN: AtomicU32 = AtomicU32::new(0);

pub fn begin() {
    let turn = TURN.fetch_add(1, Ordering::SeqCst) + 1;
    std::thread::spawn(move || {
        let wanted = || TURN.load(Ordering::SeqCst) == turn && sys::setting(SETTING) && find().is_none();
        keep::open("dock", keep::PAUSE, wanted, || {
            window::run(CLASS, |hwnd| {
                let mut d = Dock::new(hwnd);
                d.start();
                Ok(Box::new(d))
            })
            .inspect_err(|_| taskbar::restore())
        });
    });
}

/// Closes the dock and waits until the Windows taskbar is back.
pub fn close() {
    TURN.fetch_add(1, Ordering::SeqCst);
    let until = Instant::now() + std::time::Duration::from_secs(2);
    if let Some(h) = find() {
        unsafe {
            let _ = PostMessageW(Some(h), WM_CLOSE, WPARAM(window::OURS), LPARAM(0));
        }
    }
    while (find().is_some() || taskbar::hidden()) && Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    taskbar::restore();
}

pub fn find() -> Option<HWND> {
    unsafe { FindWindowW(CLASS, None).ok() }
}

pub struct Dock {
    hwnd: HWND,
    /// Name of the side screen; None on the main screen.
    side: Option<String>,
    monitor: HMONITOR,
    screen: RECT,
    /// Auto-hide is on.
    tucks: bool,
    /// Only windows on this screen are shown.
    own_windows: bool,
    all_apps: Vec<apps::App>,
    room: Room,
    fit: Fit,
    /// Room was given back: shortened windows will be stretched once.
    fill: bool,
    gfx: Option<Gfx>,
    shadow: Shadow,
    wave: Wave,
    scale: f32,
    width: f32,
    scene: Scene,
    motion: Motion,
    /// Panel or menu drawn while closing until it fades out.
    left: (Option<usize>, Option<Menu>),
    moving: bool,
    dirty: bool,
    flow: Flow,
    beat: Beat,
    hidden: bool,
    /// The pressed item and where; releasing ends the click or the drag.
    down: Option<(Item, f32)>,
    down_y: f32,
    /// The dragged pin changed places; let go without that, over itself, it was a click with a shaking hand.
    moved: bool,
    /// Timer ticks the cursor spent away from the bar.
    far: u32,
    /// Timer ticks with the cursor away from the preview and the bar.
    away: u32,
    /// Foreground window before the menu opened; returned to on cancel.
    came_from: HWND,
    /// The dragged one is waiting over the middle of this pin.
    aim: Option<usize>,
    /// Something dragged from outside is over the button that shows the desktop.
    to_desktop: bool,
    /// That drag has already shown the desktop.
    desktop_shown: bool,
    /// How many more times to look after the foreground changes, until things settle.
    settle: u32,
    /// Program launched from here: if its window opens behind, it is brought forward.
    launched: Option<Launched>,
    esc: panel::Esc,
    queries: u64,
    shell_hook: u32,
    real_bar: Option<isize>,
    /// When Windows' Start, which opened anyway, was told to close; ours comes once it is gone.
    taking_over: Option<Instant>,
    watch: FrontWatch,
    wires: Wires,
    /// While kept, the search can pin to this dock; only on the main screen.
    _line: Option<Arc<Sender<apps::Cmd>>>,
    out: Outbox,
    news: Receiver<News>,
}

impl Dock {
    fn new(hwnd: HWND) -> Self {
        let (tx, news) = channel();
        let out = Outbox { tx, hwnd: hwnd.0 as isize };
        let (apps, rx) = channel();
        apps::start(out.clone(), rx);
        let line = apps::share(apps.clone());
        net::start(out.clone());
        let (audio, rx) = channel();
        audio::start(out.clone(), audio.clone(), rx);
        let badges = badges::connect(out.clone());
        crate::update::follow(out.clone());
        let (radios, rx) = channel();
        radios::start(out.clone(), radios.clone(), rx);
        let (wifi, rx) = channel();
        wifi::start(out.clone(), rx);
        let (notes, rx) = channel();
        notes::start(out.clone(), rx);
        let (desks, rx) = channel();
        desks::start(out.clone(), rx);
        let (brightness, rx) = channel();
        brightness::start(out.clone(), rx, None);
        let wires = Wires { apps, audio, badges, radios, wifi, notes, desks, brightness };
        let mut d = Self::with(hwnd, None, out, news, wires);
        d._line = Some(line);
        d
    }

    /// Dock of a side screen; its services are those of the main dock, except for the brightness of its own screen.
    pub fn side(hwnd: HWND, screen: String, wires: Wires) -> Self {
        let (tx, news) = channel();
        let out = Outbox { tx, hwnd: hwnd.0 as isize };
        let (brightness, rx) = channel();
        brightness::start(out.clone(), rx, Some(screen.clone()));
        let mut d = Self::with(hwnd, Some(screen.clone()), out.clone(), news, Wires { brightness, ..wires });
        d.start();
        sides::joined(&screen, out);
        d
    }

    fn with(hwnd: HWND, side: Option<String>, out: Outbox, news: Receiver<News>, wires: Wires) -> Self {
        let facts = Facts { dark: sys::dark_mode(), sound: (0.0, true), mic: None, net: Net::Wired, battery: sys::battery(), counts: Default::default(), folder: None, naming: None };
        let scene = Scene::new(modules::all(&wires, side.is_some()), facts);
        Self {
            hwnd,
            side,
            monitor: HMONITOR::default(),
            screen: RECT::default(),
            tucks: false,
            own_windows: false,
            all_apps: Vec::new(),
            room: Room::default(),
            fit: Fit::default(),
            fill: false,
            gfx: None,
            shadow: Shadow::new(),
            wave: Wave::new(),
            scale: 1.0,
            width: 0.0,
            scene,
            motion: Motion::new(),
            left: (None, None),
            moving: false,
            dirty: true,
            flow: Flow::default(),
            beat: Beat::default(),
            hidden: false,
            down: None,
            down_y: 0.0,
            moved: false,
            far: 0,
            away: 0,
            came_from: HWND::default(),
            aim: None,
            to_desktop: false,
            desktop_shown: false,
            settle: 0,
            launched: None,
            esc: panel::Esc::default(),
            queries: 0,
            shell_hook: 0,
            real_bar: None,
            taking_over: None,
            watch: FrontWatch::new(),
            wires,
            _line: None,
            out,
            news,
        }
    }

    fn start(&mut self) {
        window::refuse_closing();
        let main = self.side.is_none();
        if main {
            taskbar::hide();
        }
        self.real_bar = taskbar::window().map(|h| h.0 as isize);
        unsafe {
            self.shell_hook = RegisterWindowMessageW(w!("SHELLHOOK"));
            let _ = RegisterShellHookWindow(self.hwnd);
        }
        drops::accept_pins(self.hwnd, self.out.clone());
        self.lay_out(true);
        self.motion.width.snap(self.layout().bar.w);
        if main {
            window::watch_windows();
            tray::start(self.out.clone());
            sides::sync(&self.wires);
        }
        self.front_changed(true);
        self.timer(T_CLOCK, sys::ms_to_next_minute());
        if !self.hidden {
            self.visible(true);
            if !self.tucks {
                taskbar::reserve(self.hwnd, self.strip());
                self.timer(T_ROOM, 350);
            }
        }
    }

    fn timer(&self, id: usize, ms: u32) {
        unsafe { SetTimer(Some(self.hwnd), id, ms, None) };
    }

    fn stop_timer(&self, id: usize) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), id);
        }
    }

    fn visible(&self, on: bool) {
        unsafe {
            let _ = ShowWindow(self.hwnd, if on { SW_SHOWNOACTIVATE } else { SW_HIDE });
        }
        self.shadow.show(on);
        self.wave.show(on);
        self.listen();
    }

    /// The sound is measured only while its bars can be seen; in a game it rests.
    fn listen(&self) {
        spectrum::want(&self.out, options::on(Opt::Wave) && !self.hidden && sys::animated());
    }

    /// Above every other window, with its shadow and sound bars right below it.
    fn on_top(&self) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
        self.shadow.under(self.hwnd);
        self.wave.under(self.hwnd);
    }

    /// `reserve`: also refresh the room left for maximised windows; not done while the slider moves.
    fn lay_out(&mut self, reserve: bool) {
        unsafe {
            let screen = sides::screens().into_iter().find(|s| match &self.side {
                Some(name) => !s.main && s.name == *name,
                None => s.main,
            });
            let Some(screen) = screen else {
                // A screen was removed or became the main screen. If the main dock's screen is temporarily
                // gone, it looks again.
                if self.side.is_some() {
                    let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(window::OURS), LPARAM(0));
                } else {
                    self.timer(T_LAYOUT, 1000);
                }
                return;
            };
            let (mut dx, mut dy) = (96, 96);
            let _ = GetDpiForMonitor(screen.handle, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
            let m = screen.rect;
            self.monitor = screen.handle;
            self.screen = m;
            // A normal menu fits the screen; a long one shortens itself to the screen. The empty top of the
            // canvas may overflow.
            self.scale = (dx as f32 / 96.0 * size::factor(size::DOCK)).min((m.bottom - m.top) as f32 / bar::USUAL_H);
            let (w, h) = (m.right - m.left, canvas_px(self.scale));
            self.width = w as f32 / self.scale;
            let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), m.left, m.bottom - h, w, h, SWP_NOACTIVATE);
            if reserve {
                self.scene.style = DockStyle::current();
                self.own_windows = sys::setting(sides::OWN_WINDOWS);
                self.tucks = sides::mode(&screen.name, screen.main) == sides::Mode::Tuck;
                self.apply_apps();
                self.room.renew((!self.tucks).then(|| self.strip().top));
                self.fit = Fit::default();
                self.fill = self.tucks;
                if self.tucks {
                    taskbar::release(self.hwnd, m);
                    self.timer(T_ROOM, 350);
                } else {
                    taskbar::reserve(self.hwnd, self.strip());
                    self.timer(T_ROOM, 350);
                }
                self.tuck(false);
            }
            self.gfx = None;
            match Gfx::new(self.hwnd, w as u32, h as u32, self.scale) {
                Ok(g) => self.gfx = Some(g),
                Err(e) => {
                    log::line(&format!("could not set up the dock drawing surface: {e}"));
                    self.timer(T_LAYOUT, 1000);
                }
            }
            let low = shadow_px(self.scale);
            self.shadow.place(self.hwnd, m.left, m.bottom - low, w, low, self.scale);
            let foot = m.bottom - ((self.scene.style.gap() + BAR_H) * self.scale).round() as i32;
            self.wave.place(self.hwnd, m.left, foot, w, self.scale);
            // When size or screen changes, icons do not jump from their old places.
            self.motion.looks.clear();
            self.wake();
            self.motion.width.snap(self.motion.width.target);
            self.set_region();
        }
    }

    /// Bottom strip closed to windows while auto-hide is off.
    fn strip(&self) -> RECT {
        RECT { top: self.screen.bottom - (self.scene.style.reserved() * self.scale).round() as i32, ..self.screen }
    }

    fn apply_apps(&mut self) -> bool {
        let filtered: Vec<apps::App> = if !self.own_windows || self.monitor.is_invalid() {
            self.all_apps.clone()
        } else {
            self.all_apps
                .iter()
                .filter_map(|a| {
                    let here = |h: &isize| unsafe { MonitorFromWindow(HWND(*h as _), MONITOR_DEFAULTTONEAREST) } == self.monitor;
                    let mut a = a.clone();
                    a.windows.retain(here);
                    a.inside.iter_mut().for_each(|a| a.windows.retain(here));
                    (a.pinned || !a.windows.is_empty()).then_some(a)
                })
                .collect()
        };
        let same = self.scene.apps.len() == filtered.len()
            && self.scene.apps.iter().zip(&filtered).all(|(a, b)| a.same(b));
        if !same {
            self.scene.apps = filtered;
            self.read_titles();
            self.refresh_folder();
            return true;
        }
        false
    }

    /// The open folder's contents may have changed or the folder may be gone.
    fn refresh_folder(&mut self) {
        let Some(open) = self.scene.facts.folder.as_ref().map(|f| f.target.clone()).filter(|t| self.scene.shows(t)) else { return };
        match self.scene.apps.iter().find(|a| a.target == open) {
            Some(a) => self.scene.facts.folder = Some(a.clone()),
            None => self.open_panel(None),
        }
    }

    /// This target on the dock: on its own or inside a folder.
    fn app(&self, target: &str) -> Option<&apps::App> {
        self.scene.apps.iter().flat_map(|a| a.each()).find(|a| a.target == target)
    }

    /// If Windows did not give the reserved room, asks again; if it still does not, narrows the work area
    /// itself. Whatever the area, windows overflowing under the dock are shortened.
    fn check_room(&mut self) {
        self.stop_timer(T_ROOM);
        if self.tucks {
            if std::mem::take(&mut self.fill) && !taskbar::is_free(RECT { top: self.screen.bottom - 1, ..self.screen }) {
                self.fit.all(self.monitor, self.screen, self.screen.bottom);
            }
            return;
        }
        self.give_back();
        match self.room.next(taskbar::is_free(self.strip()), Instant::now()) {
            Step::Fine => {}
            Step::Ask => {
                log::line("window area not reserved, requesting again");
                taskbar::reserve(self.hwnd, self.strip());
                self.timer(T_ROOM, 350);
            }
            Step::Narrow => taskbar::narrow(self.strip()),
            Step::Wait(first) => {
                if first {
                    log::line("Windows keeps taking the window area back; windows will be shortened one by one");
                }
            }
        }
        self.fit_windows();
    }

    /// The dock became lower: the room it no longer needs goes to the windows, and those already maximised follow.
    fn give_back(&mut self) {
        let old = self.room.old().to_vec();
        if old.is_empty() {
            return;
        }
        let strip = self.strip();
        if taskbar::area_end(strip).is_some_and(|end| self.room.too_much(end)) {
            taskbar::narrow(strip);
            // Looks again whether Windows left it so.
            self.timer(T_ROOM, 350);
        }
        self.fit.grow(self.monitor, self.screen, &old, strip.top);
    }

    /// Shortens windows overflowing under the dock; checks shortly whether they fit.
    fn fit_windows(&mut self) {
        if !self.tucks && !self.hidden && self.fit.all(self.monitor, self.screen, self.strip().top) {
            self.timer(T_ROOM, 400);
        }
    }

    fn check_battery(&mut self) {
        let before = self.shape();
        self.scene.facts.battery = sys::battery();
        self.changed(before);
    }

    fn layout(&self) -> Layout {
        bar::layout(&self.scene, self.width)
    }

    /// Refreshes targets; starts frame drawing if motion is needed.
    fn wake(&mut self) {
        let l = self.layout();
        if self.side.is_none() && let Some((r, _)) = l.items.iter().find(|(_, i)| matches!(i, Item::Module(_))) {
            // Icon menus and bubbles open above the buttons at the right end.
            tray::set_anchor(self.screen.left + (r.x * self.scale) as i32, self.screen.bottom - ((self.scene.style.reserved() + 4.0) * self.scale) as i32);
        }
        self.motion.width.target = l.bar.w;
        self.motion.follow(&self.scene, &l);
        self.motion.pop.aim(l.panel.or(l.menu).map(|p| (p, MENU_RADIUS)), l.bar, self.scene.style.radius());
        let over = self.scene.hover.is_some_and(|h| !h.floats());
        self.motion.lens.target = over as u8 as f32;
        if !sys::animated() {
            self.motion.springs().for_each(|s| s.snap(s.target));
        }
        self.dirty = true;
        if !self.moving && !self.motion.settled() {
            self.moving = true;
            self.beat.start();
            self.set_region();
        }
    }

    /// What the mouse button is down on answers: an icon gives way, a button flashes.
    fn hold_down(&mut self, item: Option<Item>) {
        if item.is_some_and(Item::floats) && self.sliding().is_none() {
            self.flow.tap();
        }
        let item = item.filter(|i| !i.floats());
        if self.scene.pressed != item {
            self.scene.pressed = item;
            self.wake();
        }
    }

    fn tucked(&self) -> bool {
        self.motion.tuck.target == 1.0
    }

    /// Slides the dock off the bottom edge or brings it back. While visible, a timer watches the cursor.
    fn tuck(&mut self, away: bool) {
        self.far = 0;
        if self.tucks && !away {
            self.timer(T_TUCK, 250);
        } else {
            self.stop_timer(T_TUCK);
        }
        if away != self.tucked() {
            self.motion.tuck.target = away as u8 as f32;
            self.scene.hover = None;
            self.wake();
            self.set_region();
        }
    }

    /// Hides once the cursor has been away from the bar for half a second; does not hide while a panel is
    /// open.
    fn check_tuck(&mut self) {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        let bar = self.layout().bar;
        let px = |v: f32| (v * self.scale) as i32;
        let (left, top) = (self.screen.left + px(bar.x - 12.0), self.screen.bottom - px(self.scene.style.gap() + BAR_H + SWELL + 4.0));
        let over = p.x >= left && p.x <= left + px(bar.w + 24.0) && p.y >= top && p.y < self.screen.bottom;
        let busy = self.scene.sheet.is_some() || self.scene.menu.is_some() || self.down.is_some() || preview::is_open();
        self.far = if over || busy { 0 } else { self.far + 1 };
        if self.far >= 2 {
            self.tuck(true);
        }
    }

    /// If the number of items changed, what is under the cursor is now another item.
    fn changed(&mut self, before: (usize, Option<Rect>)) {
        let now = self.shape();
        if now.0 != before.0 {
            self.scene.hover = None;
        }
        self.wake();
        if now != before {
            self.set_region();
        }
    }

    /// Number of items and position of the open panel.
    fn shape(&self) -> (usize, Option<Rect>) {
        let l = self.layout();
        (l.items.len(), l.panel)
    }

    /// Clicks are caught only on the bar; it widens temporarily for the name label and growing icons.
    fn set_region(&self) {
        let l = self.layout();
        let bar = l.bar;
        let w = bar.w.max(self.motion.width.value) + 2.0;
        let px = |v: f32| (v * self.scale).round() as i32;
        let x = (self.width - w) / 2.0;
        if self.tucked() && !self.moving {
            // A thin strip stays at the bottom edge: it catches the cursor and leaves room for windows.
            let bottom = canvas_px(self.scale);
            unsafe { SetWindowRgn(self.hwnd, Some(CreateRectRgn(px(x), bottom - 2, px(x + w), bottom)), false) };
            return;
        }
        let bar_y = self.scene.style.bar_y();
        let gap = self.scene.style.gap();
        let top = match self.moving || self.scene.hover.is_some() {
            true => px(bar_y - SWELL),
            false if gap == 0.0 => top_px(self.scale),
            false => px(bar_y),
        };
        unsafe {
            let region = CreateRectRgn(px(x), top, px(x + w), canvas_px(self.scale));
            let open = |x: f32, y: f32, w: f32, h: f32| {
                let part = CreateRectRgn(px(x), px(y), px(x + w), px(y + h));
                CombineRgn(Some(region), Some(region), Some(part), RGN_OR);
                let _ = DeleteObject(part.into());
            };
            let side = LABEL_MAX / 2.0;
            // A body that changes shape or closes must not be clipped anywhere on its way.
            if self.motion.pop.on && self.moving {
                let p = self.motion.pop.reach();
                open(p.x - AROUND, p.y - AROUND, p.w + 2.0 * AROUND, p.h + 2.0 * AROUND);
            }
            if let Some(p) = l.menu {
                open(p.x - AROUND, p.y - AROUND, p.w + 2.0 * AROUND, p.h + AROUND + gap);
            }
            if let Some(p) = l.panel {
                open(p.x - AROUND, p.y - AROUND, p.w + 2.0 * AROUND, p.h + AROUND + gap);
                if matches!(self.scene.hover, Some(Item::Panel(h)) if self.scene.tip(h).is_some()) {
                    open(p.x - side, p.y - 30.0, p.w + 2.0 * side, p.h + 30.0);
                }
            } else if self.scene.hover.is_some() && l.menu.is_none() {
                open(x - side, bar_y - SWELL - 38.0, w + 2.0 * side, 48.0);
            }
            SetWindowRgn(self.hwnd, Some(region), false);
        }
    }

    fn set_hover(&mut self, hover: Option<Item>, cursor: Option<f32>) {
        let changed = hover != self.scene.hover;
        // When the cursor leaves, the last position stays: icons shrink where they are.
        let cursor = cursor.filter(|_| hover.is_some()).unwrap_or(self.scene.cursor);
        if changed || cursor != self.scene.cursor {
            self.scene.hover = hover;
            self.scene.cursor = cursor;
            self.wake();
            if changed {
                self.set_region();
                let windows = options::on(Opt::Preview) && matches!(hover, Some(Item::App(i)) if self.scene.apps.get(i).is_some_and(|a| !a.windows.is_empty()));
                if windows && self.down.is_none() {
                    // The first preview waits a little; while open it moves to a neighbouring icon at once.
                    self.timer(T_PREVIEW, if preview::is_open() { 60 } else { 450 });
                } else if !preview::is_open() {
                    self.stop_timer(T_PREVIEW);
                }
            }
        }
    }

    /// Outside the menu or panel: its shadow or empty space.
    fn on_shadow(&self, lp: LPARAM) -> bool {
        let (x, y) = (lp.0 as i16 as f32 / self.scale, (lp.0 >> 16) as i16 as f32 / self.scale);
        let l = self.layout();
        let open = [l.menu, l.panel];
        open.iter().any(Option::is_some) && y < self.scene.style.bar_y() - self.scene.style.gap() / 2.0 && !open.iter().flatten().any(|r| r.has(x, y))
    }

    fn item_at(&self, lp: LPARAM) -> Option<Item> {
        if self.tucked() {
            return None;
        }
        let (x, y) = (lp.0 as i16 as f32 / self.scale, (lp.0 >> 16) as i16 as f32 / self.scale);
        self.layout().items.into_iter().find(|(r, _)| r.has(x, y)).map(|(_, i)| i)
    }

    fn front_changed(&mut self, new_window: bool) {
        unsafe {
            let front = GetForegroundWindow();
            if let Some(since) = self.taking_over {
                // If it does not close in time, ours comes over it.
                if since.elapsed() < TAKE_OVER && windows_start::is_open(front) {
                    return self.timer(T_FRONT, 150);
                }
                self.taking_over = None;
                if self.scene.menu.is_some() {
                    return focus::bring(self.hwnd);
                }
                return self.on_message(WM_START, WPARAM(0), LPARAM(0));
            }
            if front == self.hwnd {
                return;
            }
            if new_window {
                self.settle = window::SETTLE;
                self.timer(T_FRONT, 150);
                self.watch.follow(front);
                if self.side.is_none() {
                    tray::refresh();
                    let _ = self.wires.apps.send(apps::Cmd::Refresh);
                }
                if !crate::shot::choosing() {
                    self.on_top();
                }
            }
            // While a window running as administrator is in front, only Windows hears the Win key.
            // The menu may count as open only a moment after its window came: the later looks ask too.
            if self.side.is_none() && options::on(Opt::WinKey) && windows_start::is_open(front) {
                log::line("Windows Start opened, opening ours instead");
                winkey::renew();
                // While it is open it does not give the focus away.
                keys::chord(&[VK_ESCAPE]);
                self.taking_over = Some(Instant::now());
                return self.timer(T_FRONT, 150);
            }
            let leader = self.leader(front);
            if self.scene.front != leader {
                // Notifications that came while an app was in front have been seen too.
                self.saw();
                self.scene.front = leader;
                self.saw();
                self.scene.calling.retain(|w| *w != leader);
                self.open_panel(None);
                self.wake();
            }
            self.check_launched();
            // The order must not change while dragging.
            if self.own_windows && self.scene.drag.is_none() && self.apply_apps() {
                self.wake();
                self.set_region();
            }
            if new_window {
                self.fit_windows();
            } else if !self.tucks && self.fit.one(front, self.monitor, self.screen, self.strip().top) {
                self.timer(T_ROOM, 400);
            }
            // A menu opened over a game with the Win key does not close because the game moved.
            let hide = self.scene.menu.is_none() && rest_for(front, MonitorFromWindow(self.hwnd, MONITOR_DEFAULTTONEAREST)) == View::Hidden;
            if hide != self.hidden {
                self.hidden = hide;
                self.visible(!hide);
                if hide {
                    self.close_preview();
                    // The menu opened over the game closed.
                    if quiet::on() {
                        quiet::eco(true);
                    }
                } else {
                    if !crate::shot::choosing() {
                        self.on_top();
                    }
                    if !self.tucks && !taskbar::is_free(self.strip()) {
                        self.timer(T_ROOM, 250);
                    }
                }
            }
        }
    }

    fn read_titles(&mut self) {
        let all: Vec<isize> = self.scene.apps.iter().flat_map(|a| a.windows.iter().copied()).collect();
        self.scene.titled.retain(|h, _| all.contains(h));
        for h in all {
            self.read_title(h);
        }
    }

    /// True if the number in the window title changed.
    fn read_title(&mut self, h: isize) -> bool {
        let Some(a) = self.scene.apps.iter().flat_map(|a| a.each()).find(|a| a.windows.contains(&h)) else { return false };
        let mut title = [0u16; 160];
        let n = unsafe { GetWindowTextW(HWND(h as _), &mut title) } as usize;
        let n = badges::in_title(&String::from_utf16_lossy(&title[..n]), &a.name);
        let old = if n > 0 { self.scene.titled.insert(h, n) } else { self.scene.titled.remove(&h) };
        old.unwrap_or(0) != n
    }

    fn press(&mut self, item: Item) {
        match item {
            Item::Start => match self.scene.menu {
                Some(_) => self.close_menu(true),
                None => self.open_menu(),
            },
            Item::Menu(part) => self.press_menu(part),
            Item::Search => unsafe {
                if let Ok(perch) = FindWindowW(perch::CLASS, None) {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                    let _ = PostMessageW(Some(perch), WM_HOTKEY, WPARAM(K_SEARCH as usize), LPARAM(0));
                }
            },
            Item::Module(i) => {
                if let Some(to) = self.scene.modules[i].click().and_then(|name| self.scene.module(name)) {
                    self.open_panel(Some(to).filter(|_| self.scene.sheet != Some(to)));
                }
            }
            Item::Panel(hit) => self.press_panel(hit, false),
            Item::App(i) => {
                let Some(a) = self.scene.apps.get(i).cloned() else { return };
                if a.is_folder() { self.open_folder(a) } else { self.press_app(a) }
            }
        }
    }

    fn press_app(&mut self, a: apps::App) {
        let front = unsafe { GetForegroundWindow() };
        match a.windows[..] {
            [] => self.launch(a.target, front),
            // Not counted as in front while a menu is open or when minimised on its own.
            [one] if self.leader(front) == one && !unsafe { IsIconic(HWND(one as _)) }.as_bool() => unsafe {
                let _ = ShowWindowAsync(HWND(one as _), SW_MINIMIZE);
            },
            // Cycles through the foreground app's windows in turn (the last is the oldest).
            [.., last] if a.windows.contains(&self.scene.front) => activate(last),
            [first, ..] => activate(first),
        }
    }

    /// Opens the folder's panel; closes it if open.
    fn open_folder(&mut self, a: apps::App) {
        let Some(i) = self.scene.module(folder::NAME) else { return };
        if self.scene.shows(&a.target) {
            return self.open_panel(None);
        }
        self.end_naming(true);
        self.scene.facts.folder = Some(a);
        if self.scene.sheet == Some(i) {
            // From one folder to another: the panel slides over the new icon.
            self.come_from(self.scene.button(i));
            self.wake();
            return self.set_region();
        }
        self.open_panel(Some(i));
    }

    fn close_preview(&mut self) {
        self.stop_timer(T_PREVIEW);
        preview::hide();
        self.scene.preview = false;
        self.dirty = true;
    }

    /// Opens the preview; closes it when the cursor leaves it and the icon.
    fn check_preview(&mut self) {
        let windows = match self.scene.hover {
            Some(Item::App(i)) if self.scene.sheet.is_none() => self.scene.apps.get(i).map(|a| a.windows.clone()).unwrap_or_default(),
            _ => Vec::new(),
        };
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        if windows.is_empty() {
            self.away = if preview::has(p) { 0 } else { self.away + 1 };
            if self.away >= 3 {
                self.close_preview();
            }
            return;
        }
        self.away = 0;
        let l = self.layout();
        if let Some((r, _)) = l.items.iter().find(|(_, i)| Some(*i) == self.scene.hover) {
            let t = &theme::theme(self.scene.facts.dark);
            let x = self.screen.left + ((r.x + r.w / 2.0) * self.scale) as i32;
            preview::show(&windows, x, self.screen.bottom - ((self.scene.style.gap() + BAR_H + SWELL + 8.0) * self.scale) as i32, (self.screen.left, self.screen.right), self.scale, t.ink, t.surface);
            self.scene.preview = preview::is_open();
            self.dirty = true;
        }
        self.timer(T_PREVIEW, 120);
    }
}

impl Program for Dock {
    fn moving(&self) -> bool {
        self.moving || self.flow.moving()
    }

    fn frame(&mut self) {
        if (self.moving || self.flow.moving()) && let Some(g) = &mut self.gfx {
            g.wait();
        }
        if self.moving {
            let dt = self.beat.tick() * sys::tempo();
            self.motion.step(dt);
            self.dirty = true;
            if self.motion.settled() {
                self.moving = false;
                self.set_region();
                self.forget();
            }
        }
        self.dirty |= self.flow.moving();
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        // The inside of a closing panel is drawn fading while its body shrinks.
        let closing = self.motion.pop.closing && self.scene.sheet.is_none() && self.scene.menu.is_none();
        if closing {
            (self.scene.sheet, self.scene.menu) = std::mem::take(&mut self.left);
        }
        let l = self.layout();
        let mut done = Ok(());
        if let Some(g) = &mut self.gfx {
            let mut c = cast(&self.scene, &l, &self.motion, self.scale);
            // Both windows end at the bottom edge, each a whole number of pixels high.
            c.body.y -= (canvas_px(self.scale) - shadow_px(self.scale)) as f32 / self.scale;
            self.shadow.draw(c);
            self.flow.begin(self.scene.facts.dark);
            self.wave.fit(l.bar, self.scene.style.radius(), &theme::theme(self.scene.facts.dark));
            g.begin();
            draw(g, &self.scene, &l, &self.motion);
            self.flow.end();
            done = g.end();
        } else {
            (self.moving, self.flow) = (false, Flow::default());
        }
        if closing {
            self.left = (self.scene.sheet.take(), self.scene.menu.take());
        }
        if let Err(e) = done {
            log::line(&format!("dock lost the graphics device, rebuilding: {e}"));
            self.gfx = None;
            self.timer(T_LAYOUT, 200);
        }
    }

    fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) {
        match msg {
            WM_NEWS => {
                while let Ok(n) = self.news.try_recv() {
                    if self.side.is_none() {
                        sides::share(&n);
                    }
                    match n {
                        // The order must not change while dragging; the new one comes on release.
                        News::Apps(_) if self.scene.drag.is_some() => continue,
                        // While the slider is held, late values must not make it jitter.
                        News::Volume { .. } | News::Mixer(_) | News::Brightness(_) if self.sliding().is_some() => continue,
                        News::Hits { query, hits, more } => {
                            self.menu_found(query, hits, more);
                            continue;
                        }
                        News::Catalog { query, all } => {
                            if let Some(m) = &mut self.scene.menu {
                                m.fill(query, all);
                                self.dirty = true;
                            }
                            continue;
                        }
                        // Only the bars move; the dock is not drawn again.
                        News::Spectrum(levels) => {
                            let heard = !self.scene.facts.sound.1 && !self.tucked();
                            self.wave.play(&if heard { levels } else { [0.0; crate::bands::BANDS] });
                            continue;
                        }
                        News::Pinning(at) => {
                            self.pinning(at);
                            continue;
                        }
                        // Let go over the button that shows the desktop.
                        News::Pinned(_) if self.to_desktop => continue,
                        News::Pinned(all) => {
                            let before = self.scene.insert.and_then(|i| self.scene.apps.get(i)).filter(|a| a.pinned).map(|a| a.target.clone());
                            let _ = self.wires.apps.send(apps::Cmd::Drop(all, before));
                            continue;
                        }
                        _ => {}
                    }
                    let before = self.shape();
                    self.scene.modules.iter_mut().for_each(|m| m.news(&n));
                    match n {
                        News::Apps(apps) => {
                            self.all_apps = apps;
                            self.apply_apps();
                            // A dialog may have come before the window of its app was known.
                            self.scene.front = self.leader(HWND(self.scene.front as _));
                            self.check_launched();
                            self.saw();
                        }
                        News::Counts(c) => self.scene.facts.counts = c,
                        News::Net(n) => self.scene.facts.net = n,
                        News::Volume { level, muted } => self.scene.facts.sound = (level, muted),
                        News::Mic(m) => self.scene.facts.mic = m,
                        _ => {}
                    }
                    self.changed(before);
                }
            }
            WM_MOUSEMOVE => {
                if self.tucked() {
                    self.tuck(false);
                }
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut t);
                }
                let x = lp.0 as i16 as f32 / self.scale;
                self.set_hover(self.item_at(lp), Some(x));
                self.drag_to(x);
                if self.scene.drag.is_some() {
                    self.hold_down(None);
                }
                self.drag_menu(x, (lp.0 >> 16) as i16 as f32 / self.scale);
                self.slide(x);
            }
            WM_LBUTTONDOWN => {
                self.close_preview();
                if self.on_shadow(lp) {
                    self.open_panel(None);
                    return self.close_menu(true);
                }
                self.down = self.item_at(lp).map(|i| (i, lp.0 as i16 as f32 / self.scale));
                self.down_y = (lp.0 >> 16) as i16 as f32 / self.scale;
                self.moved = false;
                self.hold_down(self.down.map(|d| d.0));
                unsafe { SetCapture(self.hwnd) };
                self.slide(lp.0 as i16 as f32 / self.scale);
            }
            WM_LBUTTONUP => {
                // A press here is not one outside, even if the mouse is gone by the next look.
                popup::clicks();
                unsafe {
                    let _ = ReleaseCapture();
                }
                if let Some((i, _)) = self.sliding() {
                    self.scene.modules[i].released();
                }
                let down = self.down.take();
                self.hold_down(None);
                if let Some(m) = self.scene.menu.as_mut().filter(|m| m.dragging()) {
                    m.drop_drag();
                    self.scene.hover = None;
                    self.dirty = true;
                } else if let Some(from) = self.scene.drag.filter(|n| !self.moved && self.item_at(lp) == Some(Item::App(*n))) {
                    self.scene.drag = None;
                    self.forget_aim();
                    self.dirty = true;
                    // A list that came during the drag was not taken.
                    let _ = self.wires.apps.send(apps::Cmd::Refresh);
                    self.press(Item::App(from));
                } else if let Some(from) = self.scene.drag.take() {
                    let order = self.scene.apps.iter().filter(|a| a.pinned).map(|a| a.target.clone()).collect();
                    let _ = self.wires.apps.send(apps::Cmd::Order(order));
                    if let Some(into) = self.scene.join.take() {
                        let name = |i: usize| self.scene.apps[i].target.clone();
                        let _ = self.wires.apps.send(apps::Cmd::Join(name(from), name(into)));
                    }
                    self.forget_aim();
                    self.dirty = true;
                } else if let Some(i) = self.item_at(lp).filter(|i| down.is_some_and(|(d, _)| d == *i)) {
                    self.press(i);
                }
            }
            // Another window took the mouse while the button was down: the release is never heard, the order
            // goes back.
            WM_CAPTURECHANGED => {
                self.down = None;
                self.hold_down(None);
                self.forget_aim();
                self.dirty |= self.scene.menu.as_mut().is_some_and(|m| m.cancel_drag());
                if self.scene.drag.take().is_some() {
                    let _ = self.wires.apps.send(apps::Cmd::Refresh);
                    self.dirty = true;
                }
            }
            WM_MOUSEWHEEL => {
                let turned = (wp.0 >> 16) as i16 as f32 / 120.0;
                if let Some(m) = &mut self.scene.menu {
                    m.scroll(-turned * 88.0);
                    self.dirty = true;
                    return;
                }
                let rows = -keys::notches(wp) as i64;
                // Over the bar the wheel always changes the volume.
                let hover = match self.scene.hover {
                    Some(Item::Panel(h)) => Some(h),
                    _ => None,
                };
                let on_bar = self.scene.hover.is_some_and(|h| !h.floats());
                let done = self.scene.sheet.is_some_and(|i| !on_bar && self.scene.modules[i].scroll(rows, hover, &self.scene.facts));
                if done {
                    self.dirty = true;
                } else {
                    let _ = self.wires.audio.send(audio::Cmd::Step(turned * 0.02));
                }
            }
            WM_RBUTTONUP => {
                popup::clicks();
                self.close_preview();
                let item = self.item_at(lp);
                let on = item.map_or(0.0, |i| self.layout().on(i, lp.0 as i16 as f32 / self.scale));
                match item {
                    Some(Item::App(i)) => {
                        if let Some(a) = self.scene.apps.get(i).cloned() {
                            self.menu(a, false);
                        }
                    }
                    Some(Item::Module(i)) if self.scene.modules[i].right_click(&self.scene.facts, on) => {}
                    Some(Item::Panel(hit)) => self.press_panel(hit, true),
                    Some(Item::Menu(part)) => self.right_menu(part),
                    Some(Item::Start) => self.system_menu(),
                    _ => self.settings_menu(),
                }
            }
            WM_MBUTTONUP => {
                if let Some(Item::App(i)) = self.item_at(lp) {
                    self.scene.apps.get(i).iter().filter(|a| !a.is_folder()).for_each(|a| open(&a.target));
                }
            }
            // Esc held down is one press: what is under the thing it closed stays open.
            WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize && lp.0 & 1 << 30 != 0 => {}
            WM_KEYDOWN => {
                let key = VIRTUAL_KEY(wp.0 as u16);
                self.esc.heard |= key == VK_ESCAPE;
                if !self.name_key(key) {
                    self.menu_key(key);
                }
            }
            WM_CHAR if self.name_char(wp.0 as u32) => {}
            WM_CHAR => self.menu_char(wp.0 as u32),
            WM_ACTIVATE if wp.0 & 0xffff == WA_INACTIVE as usize => {
                self.end_naming(true);
                self.close_menu(false);
            }
            WM_ACTIVATE => unsafe {
                let _ = SetFocus(Some(self.hwnd));
            },
            WM_FRONT => self.front_changed(wp.0 != 0),
            WM_WINDOWS => {
                let _ = self.wires.apps.send(apps::Cmd::Refresh);
                // When Start opens, Explorer may show the taskbar.
                taskbar::hide_again();
            }
            WM_TIMER if wp.0 == T_CLOCK => {
                self.timer(T_CLOCK, sys::ms_to_next_minute());
                self.check_battery();
                self.check_room();
            }
            // Plugged in, unplugged, or charge level changed.
            WM_POWERBROADCAST => self.check_battery(),
            WM_TIMER if wp.0 == T_ROOM => self.check_room(),
            WM_TIMER if wp.0 == T_LAYOUT => {
                self.stop_timer(T_LAYOUT);
                self.lay_out(true);
                let _ = self.wires.brightness.send(brightness::Cmd::Find);
                if self.side.is_none() {
                    sides::sync(&self.wires);
                }
            }
            WM_SIZES => {
                match wp.0 {
                    2 => self.dirty = true,
                    n => self.lay_out(n == 1),
                }
                self.listen();
                if self.side.is_none() {
                    if wp.0 == 1 {
                        sides::sync(&self.wires);
                    }
                    sides::tell(WM_SIZES, wp.0);
                }
            }
            WM_START if self.scene.menu.is_some() => self.close_menu(true),
            WM_START => {
                if self.hidden {
                    self.hidden = false;
                    self.visible(true);
                    quiet::eco(false);
                }
                self.on_top();
                if self.tucked() {
                    self.tuck(false);
                }
                self.open_menu();
            }
            WM_TIMER if wp.0 == T_FRONT => {
                self.front_changed(false);
                self.settle = self.settle.saturating_sub(1);
                match window::look_again(self.settle, self.hidden) {
                    Some(ms) => self.timer(T_FRONT, ms),
                    None => self.stop_timer(T_FRONT),
                }
            }
            WM_TIMER if wp.0 == T_JOIN => {
                self.stop_timer(T_JOIN);
                self.scene.join = self.aim;
                self.dirty = true;
            }
            WM_TIMER if wp.0 == T_DESKTOP => {
                self.stop_timer(T_DESKTOP);
                self.desktop_shown = true;
                desktop::show();
            }
            WM_TIMER if wp.0 == T_TUCK => self.check_tuck(),
            WM_TIMER if wp.0 == T_PREVIEW => self.check_preview(),
            WM_TIMER if wp.0 == T_PANEL => self.check_panel(),
            WM_DISPLAYCHANGE | WM_DPICHANGED => self.timer(T_LAYOUT, 300),
            WM_SETTINGCHANGE => {
                self.scene.facts.dark = sys::dark_mode();
                self.dirty = true;
                if wp.0 == SPI_SETWORKAREA.0 as usize && !self.tucks && !taskbar::is_free(self.strip()) {
                    self.timer(T_ROOM, 200);
                }
            }
            WM_APPBAR if wp.0 as u32 == ABN_POSCHANGED && !self.tucks => {
                // If the area is still in place it is not requested again: every request also reaches the
                // other screen's dock.
                self.timer(T_ROOM, 350);
            }
            // HSHELL_REDRAW: the window title changed; HSHELL_FLASH: it wants attention.
            m if m == self.shell_hook && matches!(wp.0, 6 | 0x8006) => {
                self.dirty |= self.read_title(lp.0);
                if wp.0 == 6 {
                    return;
                }
                if lp.0 != self.scene.front && !self.scene.calling.contains(&lp.0) {
                    self.scene.calling.push(lp.0);
                    self.dirty = true;
                }
            }
            // We send the same message to apps; only needed if Explorer really restarted.
            m if m == window::taskbar_created() && taskbar::window().map(|h| h.0 as isize) != self.real_bar => {
                self.real_bar = taskbar::window().map(|h| h.0 as isize);
                if self.side.is_none() {
                    taskbar::hide();
                }
                self.timer(T_LAYOUT, 500);
            }
            // TrackMouseEvent's "cursor left" notice.
            0x02A3 => self.set_hover(None, None),
            _ => {}
        }
    }
}

impl Drop for Dock {
    fn drop(&mut self) {
        if self.side.is_some() {
            return taskbar::release(self.hwnd, self.screen);
        }
        tray::stop();
        sides::close();
        let _ = self.wires.audio.send(audio::Cmd::Stop);
        taskbar::release(self.hwnd, self.screen);
        taskbar::restore();
    }
}


fn open(target: &str) {
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
    }
    own::launch(target.to_string());
}

pub fn activate(h: isize) {
    focus::bring(HWND(h as _));
}
