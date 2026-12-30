//! Look of the perch: sizes, clickable places, drawing. Does not change state.

use super::alarm::{self, Ringing};
use super::pages;
use crate::convert::{Job, To};
use crate::gfx::{Align, Color, Font, Gfx, Rect};
use crate::media::Media;
use crate::image::Pixels;
use crate::options::{self, Opt};
use crate::own::Own;
use crate::input::Input;
use crate::mixer::Mixer;
use crate::search::Hit;
use crate::shadow::Cast;
use crate::shot::{Shot, What};
use crate::{glide, i18n, ruler};
use crate::sys::{self, Battery};
use crate::tasks::{self, Task};
use crate::theme::{Theme, glass, percent, theme};
use std::sync::Arc;

pub const CANVAS_W: f32 = 704.0;
pub const CANVAS_H: f32 = 456.0;
/// The perch is stuck to the top edge of the screen.
pub const TOP: f32 = 0.0;
pub const WIDE: f32 = 560.0;
pub const SHOULDER: f32 = 10.0;
pub const TABS_H: f32 = 40.0;
/// Where every page begins, below the tabs.
pub const TOP_Y: f32 = TABS_H + 10.0;
pub const PAD: f32 = 16.0;
pub const ROW: f32 = 44.0;
pub const ROWS: usize = 6;

pub use crate::measure::*;
pub use crate::plate::{self, card};

#[derive(Clone, Copy, PartialEq, Hash, Debug)]
pub enum View {
    /// A full-screen app is running.
    Hidden,
    /// Thin line over a maximised window.
    Slim,
    Rest,
    Popup,
    /// Music page.
    Home,
    Search,
    /// Programs that come with WinPerch.
    Apps,
    Controls,
    Clips,
    Tasks,
    Calendar,
    /// Screenshot.
    Shot,
    /// File converter.
    Convert,
    /// Notifications.
    Notes,
    /// Timer.
    Timer,
    /// System status.
    Stats,
    Settings,
    /// App volumes; a subpage of quick settings.
    Mixer,
    /// A newer version; a subpage of settings.
    Update,
}

impl View {
    pub fn is_page(self) -> bool {
        pages::of(self).is_some()
    }
    /// Views that want the keyboard.
    pub fn types(self) -> bool {
        pages::of(self).is_some_and(|p| p.types())
    }
}

/// Sections of settings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Section {
    Look,
    Perch,
    Popups,
    Tabs,
    Dock,
    Wave,
    Screens,
    Defaults,
    General,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    Previous,
    Play,
    Next,
    Seek,
    Volume,
    Mute,
    Brightness,
    Wifi,
    Bluetooth,
    Mic,
    Dark,
    Hit(usize),
    /// Opens a program of ours; opens a note in it.
    Own(Own),
    Jot(u64),
    Page(View),
    /// The box text is typed into: moves the caret.
    Field,
    Clip(usize),
    DropClip(usize),
    PinClip(usize),
    Check(usize),
    DropTask(usize),
    /// Calendar: month forward/back, pick a day, write on the selected day.
    Month(i64),
    Day(i64),
    Plan,
    Shoot(What),
    /// Opens the page of Windows on which this program is chosen as default.
    ChooseDefault(Own),
    /// Picks a colour from the screen.
    PickColor,
    Snooze,
    StopAlarm,
    OpenShot,
    RevealShot,
    /// Draws on the shot; copies the text in it.
    EditShot,
    ReadShot,
    ConvertShot,
    Make(To),
    /// Drops waiting files or stops the running job.
    DropJob,
    /// Produced file: show in folder, open.
    Reveal,
    OpenMade,
    /// Notifications: open, delete, clear all.
    OpenNote(usize),
    DropNote(usize),
    ClearNotes,
    /// Timer: preset, step, start/pause, reset.
    TimerPreset(u32),
    TimerStep(i32),
    TimerToggle,
    TimerReset,
    /// Size slider: its index in `size`.
    Size(usize),
    /// Theme: its index in `size`.
    Ground(usize),
    Accent(usize),
    /// Colour picker.
    Pick(pages::Pick),
    ResetLook,
    /// Mixer: output device, app volume and mute.
    Device(usize),
    AppVolume(usize),
    AppMute(usize),
    Dock,
    ScreenMode(usize, crate::sides::Mode),
    DockStyle(crate::dock::bar::DockStyle),
    OwnWindows,
    Tuck,
    GameMode,
    Section(Section),
    Set(Opt, u32),
    /// Shows or hides the tab.
    Tab(View),
    /// Shows or hides the perch on this screen.
    PerchOn(usize),
    ResetOptions,
    Autostart,
    /// Newer version: look for one, install it, read what is new, not now.
    CheckUpdate,
    InstallUpdate,
    UpdateNotes,
    UpdateLater,
    /// Opens a Windows settings page.
    Open(&'static str),
}

impl Act {
    /// Is it a slider that is pressed and dragged?
    pub fn drags(self) -> bool {
        matches!(self, Act::Pick(p) if p.drags()) || matches!(self, Act::Tab(_) | Act::Volume | Act::Brightness | Act::Seek | Act::Size(_) | Act::AppVolume(_))
    }
}

/// What a click on a bubble opens.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Goal {
    Page(View),
    /// A note in the notes.
    Note(u64),
}

pub struct Popup {
    pub icon: char,
    pub title: String,
    pub level: Option<f32>,
    /// The music bubble draws the cover and title straight from `Scene::media`.
    pub track: bool,
    pub ms: u32,
    pub target: Option<Goal>,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TimerState {
    pub total: u32,
    pub left: u32,
    pub running: bool,
}

impl Default for TimerState {
    fn default() -> Self {
        Self { total: 25 * 60, left: 25 * 60, running: false }
    }
}

pub fn format_timer(secs: u32) -> String {
    format!("{:02}:{:02}", secs / 60, secs % 60)
}

pub struct Scene {
    pub view: View,
    pub media: Option<Media>,
    pub volume: Option<(f32, bool)>,
    pub mixer: Mixer,
    pub mic_muted: Option<bool>,
    pub brightness: Option<f32>,
    pub wifi: Option<bool>,
    /// The Wi-Fi network this computer is on.
    pub network: Option<String>,
    pub bluetooth: Option<bool>,
    pub dark: bool,
    pub battery: Option<Battery>,
    pub popup: Option<Popup>,
    pub query: Input,
    /// Why Enter did not work; told in the box until something is typed.
    pub trouble: Option<&'static str>,
    pub hits: Vec<Hit>,
    /// The search has not found all of them yet.
    pub looking: bool,
    pub picked: usize,
    pub hover: Option<Act>,
    pub hotkey: &'static str,
    pub clips: Vec<crate::clips::Clip>,
    pub tasks: Vec<Task>,
    /// First visible row of a long list.
    pub top: usize,
    pub dock: bool,
    pub autostart: bool,
    pub screen_list: Vec<crate::sides::ScreenInfo>,
    pub own_windows: bool,
    pub dock_style: crate::dock::bar::DockStyle,
    pub tucks: bool,
    /// Song of the sound bars' preview: its second and the heights shown now.
    pub song_at: f32,
    pub song: crate::bands::Levels,
    /// Open section in settings.
    pub section: Section,
    /// Tab box held down in settings.
    pub lift: Option<Lift>,
    /// The colour picker, open over the look section.
    pub tint: Option<pages::Tint>,
    /// Silence in full screen and a summary on return.
    pub game_mode: bool,
    pub job: Job,
    /// A file is dragged over it; can it be converted?
    pub over: Option<bool>,
    /// Any day of the open month in the calendar and the selected day, since 1970.
    pub month: i64,
    pub day: i64,
    pub shot: Option<Shot>,
    /// Could the screenshot shortcut key be registered?
    pub shot_key: bool,
    pub color_key: bool,
    /// What opens the things of `defaults::ALL` now; read when that section opens.
    pub defaults: Vec<String>,
    /// An alarm that has not been answered.
    pub ringing: Option<Ringing>,
    pub notes: crate::notes::State,
    pub unread_notes: u32,
    pub timer: TimerState,
    pub stats: crate::stats::Snapshot,
    /// Icons of our own programs, in the order of `own::ALL`; read when first needed.
    pub own_icons: Vec<Option<Arc<Pixels>>>,
    /// The last notes.
    pub jots: Vec<crate::tools::Card>,
    pub update: crate::update::State,
}

impl Scene {
    /// The keyboard writes here now.
    pub fn typing(&self) -> bool {
        self.view.types() || self.tint.as_ref().is_some_and(|p| p.typing)
    }

    pub fn rows(&self) -> usize {
        pages::of(self.view).and_then(|p| p.rows(self)).unwrap_or(0)
    }

    /// Rows visible on screen: (index on screen, index in list)
    pub fn shown(&self) -> impl Iterator<Item = (usize, usize)> + use<> {
        (self.top..self.rows()).take(ROWS).enumerate()
    }

    /// Playing music; None if paused.
    pub fn playing(&self) -> Option<&Media> {
        self.media.as_ref().filter(|m| m.playing)
    }

    /// Music shown on the closed perch.
    pub fn resting_media(&self) -> Option<&Media> {
        self.playing().filter(|_| options::on(Opt::Music))
    }

    /// Re-reads the on/off settings in the file.
    pub fn read_settings(&mut self) {
        use crate::sides::{self, Mode};
        self.dock = sys::setting(crate::dock::SETTING);
        self.own_windows = sys::setting(sides::OWN_WINDOWS);
        self.dock_style = crate::dock::bar::DockStyle::current();
        self.game_mode = !sys::setting(pages::GAME_OFF);
        self.screen_list = sides::list();
        let on: Vec<Mode> = self.screen_list.iter().map(|s| s.mode).filter(|m| *m != Mode::Off).collect();
        self.tucks = !on.is_empty() && on.iter().all(|m| *m == Mode::Tuck);
    }

    /// The bubble on the screen is that of the alarm.
    pub fn alarm_shown(&self) -> bool {
        self.view == View::Popup && self.popup.is_none() && self.ringing.is_some()
    }

    pub fn theme(&self) -> Theme {
        theme(self.dark)
    }

    pub fn accent(&self) -> Color {
        // Cover colour only where music shows; elsewhere the theme accent.
        let music = match self.view {
            View::Home | View::Rest | View::Slim => true,
            View::Popup => self.popup.as_ref().is_some_and(|p| p.track),
            _ => false,
        };
        let t = self.theme();
        match self.media.as_ref().filter(|_| music).and_then(|m| m.accent) {
            Some([r, g, b]) => {
                let ground = if self.view == View::Home { pages::hazy_ground(&t) } else { t.ground() };
                crate::size::calm(Color(r, g, b, 1.0), t.light).readable_on(ground, t.light)
            }
            None => t.accent(),
        }
    }
}

pub struct Lift {
    pub view: View,
    /// Cursor position inside the box, where it was pressed and where it is now.
    pub grab: (f32, f32),
    pub from: (f32, f32),
    pub at: (f32, f32),
    /// It moved: no longer a click but reordering.
    pub moved: bool,
}

#[derive(Clone, Copy)]
pub struct Shape {
    pub w: f32,
    pub h: f32,
    pub y: f32,
    pub radius: f32,
}

/// Room opened next to the clock for seconds and AM/PM.
fn clock_extra() -> f32 {
    20.0 * options::get(Opt::Seconds) as f32 + 20.0 * options::get(Opt::Clock12) as f32
}

pub fn shape(s: &Scene) -> Shape {
    let extra = clock_extra();
    let day = if options::on(Opt::Day) { 0.0 } else { 72.0 };
    let (w, h, y, radius) = match s.view {
        View::Hidden => (120.0, 6.0, -10.0, 3.0),
        View::Slim => (120.0, 6.0, TOP, 3.0),
        View::Rest if s.timer.running && s.resting_media().is_some() => (246.0 + extra, 34.0, TOP, 17.0),
        View::Rest if s.timer.running => (220.0 + extra, 32.0, TOP, 16.0),
        View::Rest if s.resting_media().is_some() => (180.0 + extra, 34.0, TOP, 17.0),
        View::Rest => (168.0 - day + extra, 32.0, TOP, 16.0),
        View::Popup if s.popup.as_ref().is_some_and(|p| p.track) => (320.0, 56.0, TOP, 24.0),
        View::Popup if s.alarm_shown() => (alarm::SIZE.0, alarm::SIZE.1, TOP, 26.0),
        View::Popup => (264.0, 40.0, TOP, 18.0),
        v => (WIDE, pages::of(v).map_or(224.0, |p| p.height(s)), TOP, 28.0),
    };
    Shape { w, h, y, radius }
}

/// Page of a list of `n` rows.
pub fn list_height(v: View, n: usize) -> f32 {
    (body_y(v) + n.clamp(1, ROWS) as f32 * ROW + 12.0).max(260.0)
}

/// Where content starts: below the input box on pages that have one.
pub fn body_y(v: View) -> f32 {
    if v.types() { field_box(v).y + 48.0 } else { TOP_Y }
}

/// Area catching the mouse. Reaches the top edge: pushing the cursor to the top is enough.
pub fn hot(s: &Scene) -> Rect {
    hot_of(&shape(s))
}

pub fn hot_of(k: &Shape) -> Rect {
    Rect::new((CANVAS_W - k.w) / 2.0, 0.0, k.w, (k.y + k.h).max(1.0))
}

/// Area covering all these bodies, their shoulders and the way up to the top edge.
pub fn reach(bodies: &[Shape]) -> Rect {
    let most = |f: fn(&Shape) -> f32| bodies.iter().map(f).fold(1.0, f32::max);
    let (w, h) = (most(|k| k.w + 2.0 * shoulder(k)), most(|k| k.y + k.h));
    Rect::new((CANVAS_W - w) / 2.0, 0.0, w, h)
}

pub const CARD_W: f32 = 220.0;
pub const LEFT: f32 = (CANVAS_W - WIDE) / 2.0 + PAD;
pub const INNER: f32 = WIDE - 2.0 * PAD;

/// Box text is typed into.
pub fn field_box(v: View) -> Rect {
    Rect::new(LEFT, pages::of(v).map_or(TOP_Y, |p| p.field_y()), INNER, 40.0)
}

pub const PICTURE: char = '\u{E91B}';

/// Square of side `side` centred in `r`.
pub fn around(r: Rect, side: f32) -> Rect {
    Rect::new(r.x + (r.w - side) / 2.0, r.y + (r.h - side) / 2.0, side, side)
}

pub const DESK: Rect = Rect::new(LEFT, TOP_Y, INNER, 158.0);
/// The volume slider sits in different places on the music and controls pages.
pub fn volume_bar(v: View) -> Rect {
    pages::of(v).and_then(|p| p.volume_bar()).unwrap_or(Rect::new(LEFT, 0.0, INNER, 0.0))
}

pub fn row(v: View, i: usize) -> Rect {
    Rect::new(LEFT, body_y(v) + i as f32 * ROW, INNER, ROW)
}

pub fn row_button(v: View, i: usize) -> Rect {
    let r = row(v, i);
    Rect::new(r.x + r.w - 40.0, r.y + 6.0, 32.0, 32.0)
}

const TAB: f32 = 33.0;
/// Where the name of the open tab begins, and the room after it.
const TAB_NAME: (f32, f32) = (34.0, 12.0);

/// Tabs of the pages and their places. The open one also says its name.
pub fn page_tabs(open: Option<View>) -> Vec<(View, char, Rect)> {
    let wide = |v: View| match pages::of(v).filter(|_| open == Some(v)) {
        Some(p) => TAB_NAME.0 + ruler::width(p.name(), HEADING).ceil() + TAB_NAME.1,
        None => TAB,
    };
    let all: Vec<_> = pages::tabs().map(|(v, icon)| (v, icon, wide(v))).collect();
    let mut x = ((CANVAS_W - all.iter().map(|t| t.2).sum::<f32>()) / 2.0).round();
    let at = |w: f32| {
        x += w;
        Rect::new(x - w, 5.0, w, 32.0)
    };
    let places: Vec<Rect> = all.iter().map(|t| t.2).map(at).collect();
    all.into_iter().zip(places).map(|((v, icon, _), r)| (v, icon, r)).collect()
}

/// The tab that belongs to the open page.
fn open_tab(s: &Scene) -> Option<View> {
    pages::of(s.view).map(|p| p.tab())
}

/// The knob at the end overflows the line; the overflowing half can be grabbed too.
pub fn grip(r: Rect) -> Rect {
    Rect::new(r.x - 8.0, r.y, r.w + 16.0, r.h)
}

/// Clickable places; the topmost first.
pub fn zones(s: &Scene) -> Vec<(Rect, Act)> {
    let mut z = Vec::new();
    if s.view.is_page() {
        z.extend(page_tabs(open_tab(s)).into_iter().map(|(v, _, r)| (r, Act::Page(v))));
    }
    if let Some(p) = pages::of(s.view) {
        p.zones(s, &mut z);
    }
    if let Some(r) = s.ringing.as_ref().filter(|_| s.alarm_shown()) {
        z.extend(alarm::zones(r));
    }
    if s.view.types() {
        z.push((field_box(s.view), Act::Field));
    }
    z
}

pub fn act_at(s: &Scene, x: f32, y: f32) -> Option<Act> {
    zones(s).into_iter().find(|(r, _)| r.has(x, y)).map(|(_, a)| a)
}

/// The thin line at the top edge has no shoulders.
pub fn shoulder(now: &Shape) -> f32 {
    if now.h > 20.0 { SHOULDER } else { 0.0 }
}

/// Shadow of the perch; fades as it shrinks to the thin line.
pub fn cast(now: &Shape) -> Cast {
    Cast { body: Rect::new((CANVAS_W - now.w) / 2.0, now.y, now.w, now.h), radius: now.radius, shoulder: shoulder(now), strength: ((now.h - 10.0) / 18.0).clamp(0.0, 1.0) }
}

/// `now`: current shape of the animation. `fade`: visibility of the new content.
pub fn draw(g: &mut Gfx, s: &Scene, now: &Shape, fade: f32) {
    let t = &s.theme();
    let body = Rect::new((CANVAS_W - now.w) / 2.0, now.y, now.w, now.h);
    g.body(body, now.radius, shoulder(now), glass(t));
    g.push_clip(Rect::new(body.x, body.y - now.radius, body.w, body.h + now.radius), now.radius);
    g.alpha = fade.clamp(0.0, 1.0);
    match s.view {
        View::Hidden => {}
        View::Slim => {
            if let Some(m) = s.media.as_ref().filter(|_| options::on(Opt::Music)) {
                g.fill(Rect::new(body.x, body.y, body.w * m.progress(), body.h), 2.5, s.accent());
            }
        }
        View::Rest => rest(g, s),
        View::Popup => popup(g, s),
        _ => {}
    }
    if let Some(p) = pages::of(s.view) {
        // The page comes in from the side its tab is on.
        let (k, side) = glide::turn("page", pages::order(p));
        let whole = g.alpha;
        let coming = whole * glide::shown(k);
        g.alpha = coming;
        p.ground(g, s);
        g.alpha = whole;
        tabs(g, s);
        glide::scope(s.view);
        g.alpha = coming;
        g.shifted(side * 26.0 * (1.0 - k), 0.0, |g| p.draw(g, s));
        g.alpha = whole;
    }
    g.alpha = 1.0;
    g.pop_clip();
    g.edge(body, now.radius, shoulder(now), t.edge().a(cast(now).strength));
}

pub fn rest(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    let r = hot(s);
    let clock = Font::new(130, 600);
    let Some(m) = s.resting_media() else {
        if s.timer.running {
            let (time, rem, light) = (sys::perch_clock(), format_timer(s.timer.left), Font::new(130, 600));
            let (a, b) = (g.width(&time, clock), g.width(&rem, light));
            let total_w = a + 10.0 + 16.0 + b;
            let x = r.x + (r.w - total_w) / 2.0;
            g.text(&time, Rect::new(x, r.y, a + 4.0, r.h), clock, t.ink);
            g.icon('\u{E916}', Rect::new(x + a + 8.0, r.y, 16.0, r.h), 120, s.accent());
            return g.text(&rem, Rect::new(x + a + 26.0, r.y, b + 4.0, r.h), light, s.accent());
        }
        // Bold time, faint day beside it; both centred together.
        if !options::on(Opt::Day) {
            return g.text(&sys::perch_clock(), r, clock.align(Align::Center), t.ink);
        }
        let (time, day, light) = (sys::perch_clock(), sys::day(), Font::new(130, 400));
        let (a, b) = (g.width(&time, clock), g.width(&day, light));
        let x = r.x + (r.w - a - b - 8.0) / 2.0;
        g.text(&time, Rect::new(x, r.y, a + 4.0, r.h), clock, t.ink);
        return g.text(&day, Rect::new(x + a + 8.0, r.y, b + 4.0, r.h), light, t.dim);
    };
    cover(g, t, m, Rect::new(r.x + 7.0, r.y + 6.0, 22.0, 22.0), 7.0);
    if s.timer.running {
        let (time, rem) = (sys::perch_clock(), format_timer(s.timer.left));
        let (a, b) = (g.width(&time, clock), g.width(&rem, clock));
        let span = Rect::new(r.x + 34.0, r.y, r.w - 68.0, r.h);
        let x = span.x + (span.w - a - b - 10.0) / 2.0;
        g.text(&time, Rect::new(x, r.y, a + 4.0, r.h), clock, t.ink);
        g.text(&rem, Rect::new(x + a + 10.0, r.y, b + 4.0, r.h), clock, s.accent());
    } else {
        g.text(&sys::perch_clock(), r, clock.align(Align::Center), t.ink);
    }
}

/// Bars to the right of the closed perch while music plays; `Gfx::play` moves them.
pub fn bars(s: &Scene) -> Option<(Rect, Color)> {
    let r = hot(s);
    (s.view == View::Rest && s.resting_media().is_some()).then(|| (Rect::new(r.x + r.w - 30.5, r.y + 10.0, 19.5, 14.0), s.accent()))
}

pub fn disc(g: &mut Gfx, t: &Theme, m: &Media, cx: f32, cy: f32, r: f32) {
    cover(g, t, m, Rect::new(cx - r, cy - r, 2.0 * r, 2.0 * r), r);
}

pub fn cover(g: &mut Gfx, t: &Theme, m: &Media, r: Rect, radius: f32) {
    match &m.cover {
        Some(c) => g.image(c, r, radius),
        None => {
            g.fill(r, radius, t.card());
            g.icon('\u{EC4F}', r, (r.w * 4.4) as u32, t.dim);
        }
    }
}

pub fn popup(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    if let Some(r) = s.ringing.as_ref().filter(|_| s.alarm_shown()) {
        return alarm::draw(g, s, r);
    }
    let Some(p) = &s.popup else { return };
    let k = shape(s);
    let x = (CANVAS_W - k.w) / 2.0;
    if let (true, Some(m)) = (p.track, &s.media) {
        disc(g, t, m, x + 28.0, TOP + 28.0, 20.0);
        let w = k.w - 78.0;
        g.text(&m.title, Rect::new(x + 60.0, TOP + 9.0, w, 20.0), STRONG, t.ink);
        g.text(&m.artist, Rect::new(x + 60.0, TOP + 28.0, w, 18.0), SMALL, s.accent());
        return;
    }
    let line = Rect::new(x + 44.0, TOP, k.w - 62.0, k.h);
    g.icon(p.icon, Rect::new(x + 12.0, TOP, 24.0, k.h), 160, t.ink);
    match p.level {
        Some(v) => {
            let bar = Rect::new(line.x, TOP + k.h / 2.0 - 3.0, line.w - 44.0, 6.0);
            g.fill(bar, 3.0, t.veil.a(0.15));
            g.fill(Rect::new(bar.x, bar.y, bar.w * v, 6.0), 3.0, s.accent());
            g.text(&percent(v), line, STRONG.align(Align::Right), t.ink);
        }
        None => g.text(&p.title, line, STRONG, t.ink),
    }
}

/// Where the typed text stands in the box.
pub fn field_line(v: View) -> Rect {
    let f = field_box(v);
    Rect::new(f.x + 42.0, f.y, f.w - 60.0, f.h)
}

/// Box for search, adding to the list and quick notes.
pub fn field(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    let listing = s.view == View::Tasks;
    let f = field_box(s.view);
    card(g, t, f, 20.0);
    g.icon(if listing || s.view == View::Apps { '\u{E710}' } else { '\u{E721}' }, Rect::new(f.x + 12.0, f.y, 20.0, f.h), 140, s.accent());
    let mut line = field_line(s.view);
    let hint = i18n::t(match s.view {
        View::Tasks => "perch.view.buy_milk_tea_5",
        View::Apps => "perch.view.quick_note",
        _ => "perch.view.search_apps_files_or",
    });
    s.query.hint(g, hint, line, TYPED, t.dim);
    if listing && !s.query.is_empty() {
        // What was understood is visible while typing.
        let now = sys::now();
        if let Some(due) = tasks::parse(&s.query, now).due {
            let when = tasks::label(due, now);
            g.text(&when, line, TINY.align(Align::Right), s.accent());
            line.w -= g.width(&when, TINY) + 14.0;
        }
    }
    if let Some(why) = s.trouble {
        g.text(why, line, SMALL.align(Align::Right), t.late);
        line.w -= g.width(why, SMALL) + 14.0;
    }
    s.query.draw(g, line, TYPED, t.ink, Some(s.accent()));
}

/// Thin line and round knob.
pub fn slider(g: &mut Gfx, s: &Scene, r: Rect, v: f32) {
    plate::slider(g, &s.theme(), r, v, s.accent());
}

/// Icon tabs at the top. The open one stands on a ground of its own with its name beside the icon.
pub fn tabs(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    let open = open_tab(s);
    let all = page_tabs(open);
    if let Some((.., r)) = all.iter().find(|(v, ..)| Some(*v) == open) {
        plate::opened(g, t, glide::place("tab", *r), R_MEDIUM);
    }
    for (view, icon, r) in all {
        // The others make room as the ground passes.
        let r = Rect { x: glide::to(("tab", view), r.x, glide::CROSS), ..r };
        let here = open == Some(view);
        let over = s.hover == Some(Act::Page(view));
        let sign = Rect { w: TAB, ..r };
        plate::hover_app(g, t, if here { r } else { sign.inset(0.5) }, R_MEDIUM, over && !here);
        let size = (160.0 * plate::growth(sign, over && !here)).round() as u32;
        let ink = if over { t.ink } else { t.dim };
        g.icon(icon, if here { Rect { x: r.x + 2.0, ..sign } } else { sign }, size, if here { s.accent() } else { ink });
        if view == View::Notes && s.unread_notes > 0 {
            g.fill(Rect::new(r.x + TAB - 10.0, r.y + 5.0, 7.0, 7.0), 3.5, Color::hex(0xCF5C62));
        }
        if let Some(p) = pages::of(view).filter(|_| here) {
            g.text(p.name(), Rect::new(r.x + TAB_NAME.0, r.y, r.w - TAB_NAME.0, r.h), HEADING, t.ink);
        }
    }
}

/// Row background; delete button if the cursor is on it. Returns whether it is on it.
pub fn row_base(g: &mut Gfx, s: &Scene, at: usize, act: Act, drop: Act) -> bool {
    let t = &s.theme();
    let over = s.hover == Some(act) || s.hover == Some(drop);
    plate::hover(g, t, row(s.view, at), R_MEDIUM, over);
    if over {
        g.icon('\u{E711}', row_button(s.view, at), 120, if s.hover == Some(drop) { t.late } else { t.dim });
    }
    over
}

pub fn scroll_mark(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    let n = s.rows();
    if n > ROWS {
        let all = ROWS as f32 * ROW - 12.0;
        let x = row(s.view, 0).x + row(s.view, 0).w + 5.0;
        g.fill(Rect::new(x, body_y(s.view) + 6.0 + all * s.top as f32 / n as f32, 3.0, all * ROWS as f32 / n as f32), 1.5, t.veil.a(0.25));
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    use crate::convert;
    use crate::search::Kind;
    use crate::size;
    use crate::theme::{DAY, snapshot, speaker_icon};

    fn mixer(apps: usize, devices: usize) -> Mixer {
        use crate::mixer::{Channel, Device};
        let names = ["Brave", "Discord", "Euro Truck Simulator 2", "Spotify"];
        let outs = ["Hoparlör (Realtek(R) Audio)", "Kulaklık (Arctis Nova 7 Wireless)", "LG ULTRAGEAR (NVIDIA High Definition Audio)"];
        Mixer {
            devices: (0..devices).map(|i| Device { id: i.to_string(), name: outs[i % 3].into(), on: i == 1 }).collect(),
            apps: (0..apps).map(|i| Channel { key: i.to_string(), name: names[i % 4].into(), icon: crate::search::sample_icon(["C:\\Windows\\regedit.exe", "C:\\Windows\\notepad.exe"][i % 2]), level: 1.0 - i as f32 * 0.07, muted: i == 1 }).collect(),
        }
    }

    pub fn scene(view: View) -> Scene {
        Scene {
            view, media: None, volume: Some((0.5, false)), mixer: mixer(12, 9), mic_muted: Some(false), brightness: Some(0.5), wifi: Some(true), network: Some("Ev".into()), bluetooth: None, dark: true,
            battery: None, popup: None, query: Input::default(), trouble: None, hits: Vec::new(), looking: false, picked: 0, hover: None, hotkey: "", top: 0, dock: true, autostart: false,
            screen_list: vec![
                crate::sides::ScreenInfo { name: "\\\\.\\DISPLAY1".into(), main: true, rect: (0, 0, 2560, 1440), mode: crate::sides::Mode::Show, perch: true },
                crate::sides::ScreenInfo { name: "\\\\.\\DISPLAY2".into(), main: false, rect: (2560, 0, 4480, 1080), mode: crate::sides::Mode::Tuck, perch: false },
            ],
            own_windows: false,
            dock_style: crate::dock::bar::DockStyle::Floating,
            tucks: false, section: Section::Look, lift: None, tint: None, game_mode: true, job: Job::Empty, over: None, month: 20_803, day: 20_803, shot: None, shot_key: true, color_key: true, ringing: None, song_at: 0.0, song: crate::dock::wave::look::song(0.04), defaults: ["Şu an: Fotoğraflar", "9 türün 2 tanesi", "Seçili uygulama yok", "Varsayılan"].map(String::from).into(),
            clips: (0..9).map(|i| crate::clips::tests::note(&format!("kopya {i}"))).collect(),
            tasks: (0..9).map(|i| tasks::parse(&format!("task {i}"), 0)).collect(),
            notes: Default::default(),
            unread_notes: 0,
            timer: TimerState::default(),
            own_icons: Vec::new(),
            jots: crate::tools::cards(3),
            update: Default::default(),
            stats: crate::stats::Snapshot { cpu: 0.24, ram_pct: 0.42, ram_used_gb: 13.4, ram_total_gb: 32.0, uptime_secs: 11_880, cores: 16, history: vec![0.1, 0.25, 0.24] },
        }
    }

    #[test]
    fn every_view_fits_the_canvas_and_zones_fit_the_shape() {
        let hit = Hit { name: "a".into(), detail: "b".into(), target: "c".into(), kind: Kind::App, icon: None };
        for view in [View::Hidden, View::Slim, View::Rest, View::Popup, View::Home, View::Controls, View::Clips, View::Tasks, View::Search, View::Settings, View::Mixer, View::Convert, View::Calendar, View::Shot, View::Notes, View::Timer, View::Stats, View::Apps, View::Update] {
            let mut s = scene(view);
            s.job = Job::Ready(convert::pick(vec!["a.mkv".into()]).unwrap());
            s.hits = vec![hit.clone(); crate::search::MAX_HITS];
            s.notes = crate::notes::State {
                ready: true,
                denied: false,
                all: (0..7)
                    .map(|i| crate::notes::Note {
                        id: i,
                        app: "app".into(),
                        name: format!("Uygulama {i}"),
                        icon: None,
                        title: format!("Bildirim {i}"),
                        text: "Kısa içerik".into(),
                        at: 0,
                    })
                    .collect(),
            };
            let (k, area) = (shape(&s), hot(&s));
            assert!(k.w <= CANVAS_W - 40.0 && k.y + k.h <= CANVAS_H - 24.0, "{view:?}");
            for (r, a) in zones(&s) {
                assert!(area.has(r.x, r.y) && area.has(r.x + r.w - 1.0, r.y + r.h - 1.0), "{a:?}");
            }
        }
    }

    #[test]
    fn the_mouse_is_caught_over_the_bodies_and_nowhere_else() {
        let [rest, page, hidden] = [View::Rest, View::Home, View::Hidden].map(|v| shape(&scene(v)));
        let (closed, both, gone) = (reach(&[rest]), reach(&[rest, page]), reach(&[hidden]));
        // The middle of the canvas belongs to the window behind.
        assert!(closed.has(CANVAS_W / 2.0, 0.0) && !closed.has(CANVAS_W / 2.0, 100.0) && !closed.has(100.0, 5.0));
        assert_eq!((both.w, both.h), (page.w + 2.0 * SHOULDER, page.y + page.h));
        assert_eq!(gone.h, 1.0);
    }

    #[test]
    fn the_colour_picker_fits_and_nothing_overlaps() {
        let mut s = scene(View::Settings);
        let sides = [(Section::Look, size::Dye::Accent), (Section::Wave, size::Dye::Bars)];
        let z = sides.map(|(section, dye)| {
            (s.section, s.tint) = (section, Some(pages::sample_tint(dye, 0x4CC2FF)));
            zones(&s)
        });
        let area = hot(&s);
        assert!(z.iter().all(|z| z.iter().any(|(_, a)| matches!(a, Act::Pick(_))) && !z.iter().any(|(_, a)| matches!(a, Act::Ground(_) | Act::Set(..)))));
        for (z, i, (r, a)) in z.iter().flat_map(|z| z.iter().enumerate().map(move |(i, one)| (z, i, one))) {
            assert!(area.has(r.x, r.y) && area.has(r.x + r.w - 1.0, r.y + r.h - 1.0), "{a:?}");
            for (q, b) in &z[i + 1..] {
                assert!(r.x + r.w <= q.x + 0.1 || q.x + q.w <= r.x + 0.1 || r.y + r.h <= q.y + 0.1 || q.y + q.h <= r.y + 0.1, "{a:?} {b:?}");
            }
        }
    }

    #[test]
    fn every_settings_section_fits_and_nothing_overlaps() {
        for section in pages::SECTIONS {
            for (dock, screens) in [(true, 2), (false, 2), (true, 6)] {
                let mut s = scene(View::Settings);
                (s.section, s.dock) = (section, dock);
                s.screen_list = (0..screens).map(|i| s.screen_list[(i > 0) as usize].clone()).collect();
                for top in [0, 4] {
                    s.top = if screens == 6 && section == Section::Screens { top } else { 0 };
                    let (area, z) = (hot(&s), zones(&s));
                    for (i, (r, a)) in z.iter().enumerate() {
                        assert!(area.has(r.x, r.y) && area.has(r.x + r.w - 1.0, r.y + r.h - 1.0), "{section:?} {a:?}");
                        for (q, b) in &z[i + 1..] {
                            let apart = r.x + r.w <= q.x + 0.1 || q.x + q.w <= r.x + 0.1 || r.y + r.h <= q.y + 0.1 || q.y + q.h <= r.y + 0.1;
                            assert!(apart, "{section:?} {a:?} {b:?}");
                        }
                    }
                }
            }
        }
    }

    /// Draws every view without showing a window: `cargo test screens -- --ignored`
    #[test]
    #[ignore = "writes images into target/screens"]
    fn screens() {
        // Icons of programs are read through COM.
        let _ = unsafe { windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
        use crate::image::Pixels;
        const VIEWS: [(&str, View, bool); 19] = [("apps", View::Apps, false), ("apps-empty", View::Apps, true), ("search-sum", View::Search, false), ("timer", View::Timer, false), ("stats", View::Stats, false), ("settings", View::Settings, true), ("mixer", View::Mixer, true), ("rest", View::Rest, true), ("clock", View::Rest, false), ("slim", View::Slim, true), ("volume", View::Popup, false), ("track", View::Popup, true), ("home", View::Home, true), ("home-empty", View::Home, false), ("search", View::Search, true), ("controls", View::Controls, true), ("clipboard", View::Clips, true), ("tasks", View::Tasks, false), ("tasks-empty", View::Tasks, true)];
        let art = |a: [f32; 3], b: [f32; 3]| {
            let px = (0..176 * 176).flat_map(|i| {
                let (x, y) = ((i % 176) as f32 / 176.0, (i / 176) as f32 / 176.0);
                let sun = ((x - 0.6).powi(2) + (y - 0.4).powi(2)).sqrt() < 0.2;
                let c = |k: usize| if sun { 250 } else { ((a[k] + (b[k] - a[k]) * y) * 255.0) as u8 };
                [c(2), c(1), c(0), 255]
            });
            Pixels::new(176, 176, px.collect())
        };
        let song = crate::media::sample("Gece Yolculuğu ve Çok Uzun Bir Şarkı Adı", "Kıyı Şeridi", art([0.2, 0.1, 0.5], [0.95, 0.4, 0.3]));
        let hit = |name: &str, detail: &str, kind| Hit { name: name.into(), detail: detail.into(), target: String::new(), kind, icon: None };
        for (dark, (name, view, media)) in [true, false].into_iter().flat_map(|d| VIEWS.map(|v| (d, v))) {
            let mut s = scene(view);
            s.dark = dark;
            s.media = media.then(|| song.clone());
            s.hotkey = "Alt+Space";
            s.mixer = mixer(4, 3);
            s.own_icons = crate::own::ALL.map(|o| o.icon(80)).into();
            if name == "apps-empty" {
                (s.jots, s.query) = (Vec::new(), "kargo kodu 4821".into());
            }
            s.battery = Some(Battery { percent: 84, plugged: false });
            s.popup = Some(Popup { icon: speaker_icon(0.62, false), title: String::new(), level: Some(0.62), track: media, ms: 0, target: None });
            s.volume = Some((0.62, false));
            if view == View::Search {
                s.query = "müzik".into();
                s.hits = vec![hit("Müzik Çalar", "Uygulama", Kind::App), hit("Ses", "Windows ayarı", Kind::Setting), hit("müzik listesi.txt", "C:/Belgeler", Kind::File)];
            }
            if name == "search-sum" {
                s.query = "125*8".into();
                s.hits.insert(0, hit("1.000", "125 × 8 · seçince kopyalanır", Kind::Answer));
            }
            s.clips = ["https://github.com/Rover1218/PixelPerch", "fn main() {\n    println!();\n}", "Yarın akşam yemeğe geliyor musunuz?"].map(crate::clips::tests::note).to_vec();
            s.clips.insert(0, crate::clips::Clip { pinned: true, ..crate::clips::tests::note("Kapı kodu: 4821") });
            s.clips.insert(2, crate::clips::tests::drawing(1920, 1080, [150, 90, 40]));
            s.hover = match view {
                View::Clips => Some(Act::Clip(0)),
                View::Home => Some(Act::Page(View::Shot)),
                View::Apps if !media => Some(Act::Own(Own::Notes)),
                View::Tasks => Some(Act::DropTask(1)),
                _ => None,
            };
            let now = sys::now();
            s.tasks = if name == "tasks" { ["çaya bak 5 dk", "yarın 9:30 dişçi", "süt al", "kitabı geri ver"].map(|t| tasks::parse(t, now)).to_vec() } else { Vec::new() };
            if let [a, .., d] = &mut s.tasks[..] {
                (a.due, d.done) = (Some(now - 7200), true);
                s.query = "fırını kapat 25 dk".into();
            }
            let file = format!("{name}{}", if dark { "" } else { "-light" });
            snapshot(&file, CANVAS_W, CANVAS_H, |g| {
                g.shadow(&cast(&shape(&s)));
                draw(g, &s, &shape(&s), 1.0);
                g.bars(bars(&s)).unwrap();
                g.bars(None).unwrap();
                // On screen `Glass` animates these; the picture draws their still state.
                for (i, k) in [0.5, 0.95, 0.65, 0.8].into_iter().enumerate() {
                    if let Some((r, c)) = bars(&s) {
                        g.fill(Rect::new(r.x + i as f32 * 5.5, r.y + r.h * (1.0 - k) / 2.0, 3.0, r.h * k), 0.0, c);
                    }
                }
            });
        }
        // All states of the converter.
        let files = |v: &[&str]| convert::pick(v.iter().map(Into::into).collect()).unwrap();
        let made = convert::Outcome { made: vec!["C:\\Resimler\\Yaz tatili.jpg".into()], ..Default::default() };
        let part = convert::Outcome { made: vec!["a.mp3".into(), "b.mp3".into()], failed: 1, why: "Windows bu dosyayı okuyamıyor" };
        let jobs = [
            ("empty", Job::Empty, None),
            ("drop", Job::Empty, Some(true)),
            ("refuse", Job::Empty, Some(false)),
            ("pick", Job::Ready(files(&["C:\\Resimler\\Yaz tatili.heic"])), None),
            ("many", Job::Ready(files(&["a.png", "b.jpg", "c.bmp"])), None),
            ("running", Job::Running { files: files(&["film.mkv"]), to: To::Small, part: 0.42 }, None),
            ("done", Job::Done(made), None),
            ("partial", Job::Done(part), None),
        ];
        for (dark, (name, job, over)) in [true, false].into_iter().flat_map(|d| jobs.clone().map(|j| (d, j))) {
            let mut s = scene(View::Convert);
            (s.dark, s.job, s.over) = (dark, job, over);
            s.hover = (name == "pick").then_some(Act::Make(To::Jpg));
            snapshot(&format!("convert-{name}{}", if dark { "" } else { "-light" }), CANVAS_W, CANVAS_H, |g| {
                g.shadow(&cast(&shape(&s)));
                draw(g, &s, &shape(&s), 1.0);
            });
        }
        let now = sys::now();
        let note = |i: i64, (name, title, text): (&str, &str, &str)| crate::notes::Note { id: i as u32, app: String::new(), name: name.into(), icon: None, title: title.into(), text: text.into(), at: now - 40 - 5000 * i };
        let told = [("Discord", "Ayşe", "Akşam oyuna geliyor musun?"), ("Posta", "Fatura hazır", "Aralık faturanız ekte, son ödeme 28 Aralık."), ("Takvim", "Toplantı 15 dakika sonra", "")];
        for (dark, n) in [(true, 3), (true, 0), (false, 3)] {
            let mut s = scene(View::Notes);
            s.dark = dark;
            s.notes = crate::notes::State { ready: true, denied: false, all: told.into_iter().take(n).enumerate().map(|(i, t)| note(i as i64, t)).collect() };
            s.hover = Some(Act::OpenNote(1));
            snapshot(&format!("inbox{}{}", if n == 0 { "-empty" } else { "" }, if dark { "" } else { "-light" }), CANVAS_W, CANVAS_H, |g| {
                g.shadow(&cast(&shape(&s)));
                draw(g, &s, &shape(&s), 1.0);
            });
        }
        let today = now.div_euclid(DAY);
        let plans = ["dişçi yarın 9:30", "rapor 18:00", "fatura 2 gün", "spor yarın 19:00", "kargo yarın 12:00", "kitap yarın 13:00", "çay yarın 15:00", "film yarın 21:00"].map(|t| tasks::parse(t, now)).to_vec();
        for (dark, name) in [true, false].into_iter().flat_map(|d| ["calendar", "calendar-empty", "shot", "shot-empty", "convert", "convert-none"].map(|n| (d, n))) {
            let mut s = scene(if name.starts_with("calendar") { View::Calendar } else if name.starts_with("convert") { View::Convert } else { View::Shot });
            (s.dark, s.month, s.day, s.tasks) = (dark, today, today + if name == "calendar" { 1 } else { 400 }, plans.clone());
            s.hover = Some(if name == "calendar" { Act::Day(today + 5) } else { Act::Shoot(What::Screen(1)) });
            let look = || Pixels::new(680, 190, (0..680 * 190u32).flat_map(|i| [(i % 680 / 3) as u8, (i / 680) as u8, 120, 255]).collect());
            s.shot = (name == "shot").then(|| Shot { path: "a.png".into(), look: look(), copied: true });
            let mut f = files(&["C:\\Belgeler\\Yıl sonu raporu.docx"]);
            f.lacks_office = name == "convert-none";
            s.job = Job::Ready(f);
            snapshot(&format!("{name}{}", if dark { "" } else { "-light" }), CANVAS_W, CANVAS_H, |g| {
                g.shadow(&cast(&shape(&s)));
                draw(g, &s, &shape(&s), 1.0);
            });
        }
        for (dark, section) in [true, false].into_iter().flat_map(|d| pages::SECTIONS.map(|n| (d, n))) {
            let mut s = scene(View::Settings);
            (s.dark, s.section) = (dark, section);
            snapshot(&format!("settings-{section:?}{}", if dark { "" } else { "-light" }), CANVAS_W, CANVAS_H, |g| {
                g.shadow(&cast(&shape(&s)));
                draw(g, &s, &shape(&s), 1.0);
            });
        }
        let at = |view, section, top, dock| Scene { section, top, dock, ..scene(view) };
        let set = View::Settings;
        for (name, a, b) in [
            ("page", at(View::Home, Section::Look, 0, true), at(View::Controls, Section::Look, 0, true)),
            ("section", at(set, Section::Dock, 0, true), at(set, Section::General, 0, true)),
            ("switch", at(set, Section::Dock, 0, true), at(set, Section::Dock, 0, false)),
            ("scroll", at(set, Section::Dock, 0, true), at(set, Section::Dock, 5, true)),
        ] {
            let paint = |s: &Scene, g: &mut Gfx| draw(g, s, &shape(&b), 1.0);
            crate::theme::film(&format!("motion-{name}"), CANVAS_W, CANVAS_H, 5, |g| paint(&a, g), |g| paint(&b, g));
        }
        // The long ones scrolled to their end, one of them with the dock off.
        for (section, dock) in [(Section::Dock, false), (Section::Wave, true), (Section::General, true)] {
            let mut s = scene(View::Settings);
            (s.section, s.top, s.dock) = (section, 99, dock);
            s.hover = Some(Act::ResetOptions);
            snapshot(&format!("settings-{section:?}-end"), CANVAS_W, CANVAS_H, |g| {
                g.shadow(&cast(&shape(&s)));
                draw(g, &s, &shape(&s), 1.0);
            });
        }
        for (name, choices) in [("rainbow", [2, 1, 1, 1]), ("plain", [0, 2, 2, 0])] {
            use crate::options::{Opt, wear};
            let all = [Opt::WaveHeight, Opt::WaveColor, Opt::WaveWidth, Opt::WaveMiddle];
            all.into_iter().zip(choices).for_each(|(o, v)| wear(o, v));
            let mut s = scene(View::Settings);
            (s.section, s.song) = (Section::Wave, crate::dock::wave::look::song(1.04));
            snapshot(&format!("settings-Wave-{name}"), CANVAS_W, CANVAS_H, |g| {
                g.shadow(&cast(&shape(&s)));
                draw(g, &s, &shape(&s), 1.0);
            });
            all.into_iter().zip([1, 0, 1, 1]).for_each(|(o, v)| wear(o, v));
        }
        {
            let mut s = scene(View::Settings);
            s.section = Section::Tabs;
            s.lift = Some(Lift { view: View::Clips, grab: (60.0, 18.0), from: (300.0, 150.0), at: (370.0, 170.0), moved: true });
            snapshot("settings-tab-drag", CANVAS_W, CANVAS_H, |g| {
                g.shadow(&cast(&shape(&s)));
                draw(g, &s, &shape(&s), 1.0);
            });
        }
        // Every theme with its own accent: the settings page.
        size::pretend_picture(0xC4431A);
        for (ground, dark) in (0..size::GROUND_COUNT).flat_map(|i| [(i, true), (i, false)]) {
            size::wear(ground, size::match_of(ground));
            let mut s = scene(View::Settings);
            s.dark = dark;
            snapshot(&format!("theme-{ground}{}", if dark { "" } else { "-light" }), CANVAS_W, CANVAS_H, |g| {
                g.shadow(&cast(&shape(&s)));
                draw(g, &s, &shape(&s), 1.0);
            });
        }
        // The colour picker, with a colour that is not readable as it is.
        size::wear(size::OWN_GROUND, size::OWN_ACCENT);
        for (name, dye, ground, accent) in [("accent", size::Dye::Accent, 0x10243A, 0xE0457B), ("ground", size::Dye::Ground, 0x6A2FB8, 0xFFC61A)] {
            size::Dye::Ground.pick(ground);
            size::Dye::Accent.pick(accent);
            for dark in [true, false] {
                let mut s = scene(View::Settings);
                (s.dark, s.tint) = (dark, Some(pages::sample_tint(dye, if name == "accent" { accent } else { ground })));
                for (kind, tint) in [("tint", s.tint.take()), ("own", None)] {
                    s.tint = tint;
                    s.top = 99;
                    snapshot(&format!("{kind}-{name}{}", if dark { "" } else { "-light" }), CANVAS_W, CANVAS_H, |g| {
                        g.shadow(&cast(&shape(&s)));
                        draw(g, &s, &shape(&s), 1.0);
                    });
                }
            }
        }
        // The same for the sound bars, below their preview.
        size::wear(0, 0);
        size::Dye::Bars.pick(0xFF6A3D);
        crate::options::wear(crate::options::Opt::Wave, 1);
        crate::options::wear(crate::options::Opt::WaveColor, crate::options::OWN_BARS);
        for dark in [true, false] {
            for tint in [Some(pages::sample_tint(size::Dye::Bars, 0xFF6A3D)), None] {
                let mut s = scene(View::Settings);
                let name = if tint.is_some() { "tint-bars" } else { "own-bars" };
                (s.dark, s.section, s.top, s.song, s.tint) = (dark, Section::Wave, 99, crate::dock::wave::look::song(1.04), tint);
                snapshot(&format!("{name}{}", if dark { "" } else { "-light" }), CANVAS_W, CANVAS_H, |g| {
                    g.shadow(&cast(&shape(&s)));
                    draw(g, &s, &shape(&s), 1.0);
                });
            }
        }
        crate::options::wear(crate::options::Opt::WaveColor, 0);
    }

    #[test]
    fn missing_hardware_cannot_be_clicked() {
        let s = scene(View::Controls);
        let acts: Vec<Act> = zones(&s).into_iter().map(|z| z.1).collect();
        assert!(acts.contains(&Act::Wifi) && !acts.contains(&Act::Bluetooth) && acts.contains(&Act::Dark));
    }
}
