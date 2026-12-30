//! Perch pages. Each lives in its own file and knows its own size, drawing and clicks.
//!
//! To add one: its name in `View`, a file implementing `Page` and a line in `ALL`. To remove one: delete the
//! line in `ALL`; its tab goes away and buttons leading to it do nothing.

mod apps;
mod calendar;
mod clips;
mod controls;
mod convert;
mod home;
mod mixer;
mod notes;
mod search;
mod search_menu;
mod look;
mod settings;
mod sketch;
mod shot;
mod stats;
mod tasks;
mod timer;
mod tint;
mod update;
mod wave;

use super::{App, HOLD, others};
use crate::service::News;
use super::view::*;
use crate::gfx::{Align, Color, Font, Gfx, Rect};
use crate::{glide, i18n, sys};
use crate::theme::{Theme, part, percent, speaker_icon};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
pub use convert::done_title;
pub use home::hazy_ground;
pub use notes::SHOWN as NOTES_SHOWN;
#[cfg(test)]
pub use settings::SECTIONS;
pub use settings::GAME_OFF;
pub use timer::tick_timer as timer_tick;
pub use tint::{Pick, Tint};
#[cfg(test)]
pub use tint::sample as sample_tint;

/// All pages, in the default tab order.
pub static ALL: &[&dyn Page] = &[
    &home::Home,
    &search::Search,
    &apps::Apps,
    &controls::Controls,
    &mixer::Mixer,
    &clips::Clips,
    &tasks::Tasks,
    &calendar::Calendar,
    &shot::Shot,
    &convert::Convert,
    &notes::Notes,
    &timer::Timer,
    &stats::Stats,
    &update::Update,
    &settings::Settings,
];

pub fn of(v: View) -> Option<&'static dyn Page> {
    ALL.iter().copied().find(|p| p.view() == v)
}

/// Hidden tabs: a bit per index in `ALL`.
static HIDDEN: AtomicU32 = AtomicU32::new(0);

/// Place of a page among the tabs; one without a tab comes right after the page it is opened from.
pub fn order(p: &dyn Page) -> i32 {
    let tab = tabs().position(|(v, _)| v == p.tab()).map_or(0, |i| 2 * i as i32);
    tab + (p.tab() != p.view()) as i32
}

fn bit(v: View) -> u32 {
    ALL.iter().position(|p| p.view() == v).map_or(0, |i| 1 << i)
}

fn hidden_key(v: View) -> String {
    format!("tab-hidden:{v:?}")
}

/// Tab order arranged by the user; `ALL` order if empty.
static ORDER: Mutex<Vec<View>> = Mutex::new(Vec::new());
const ORDER_KEY: &str = "tab-order";

/// Saved order. Pages added later are not in it and come last; settings is always last.
fn ordered(saved: &str) -> Vec<View> {
    let all = || ALL.iter().map(|p| p.view()).filter(|v| *v != View::Settings);
    let mut order: Vec<View> = Vec::new();
    for v in saved.split(',').filter_map(|n| all().find(|v| format!("{v:?}") == n)).chain(all()) {
        if !order.contains(&v) {
            order.push(v);
        }
    }
    order.push(View::Settings);
    order
}

fn set_order(saved: &str) {
    *ORDER.lock().unwrap_or_else(|e| e.into_inner()) = ordered(saved);
}

/// Pages, in tab order.
fn in_order() -> Vec<&'static dyn Page> {
    let order = ORDER.lock().unwrap_or_else(|e| e.into_inner());
    if order.is_empty() { ALL.to_vec() } else { order.iter().filter_map(|v| of(*v)).collect() }
}

/// Boxes in settings: pages that have a tab, except settings.
fn movable() -> impl Iterator<Item = &'static dyn Page> {
    in_order().into_iter().filter(|p| p.icon().is_some() && p.view() != View::Settings)
}

/// Moves the `v` tab to position `to`; `save_order` saves it.
fn move_tab(v: View, to: usize) {
    set_order(&names(&moved(movable().map(|p| p.view()).collect(), v, to)));
}

fn moved(mut all: Vec<View>, v: View, to: usize) -> Vec<View> {
    if let Some(i) = all.iter().position(|x| *x == v) {
        all.remove(i);
        all.insert(to.min(all.len()), v);
    }
    all
}

fn names(all: &[View]) -> String {
    all.iter().map(|v| format!("{v:?}")).collect::<Vec<_>>().join(",")
}

fn save_order() {
    sys::set_text(ORDER_KEY, &names(&movable().map(|p| p.view()).collect::<Vec<_>>()));
}

/// Tabs go back to the default order.
fn reset_order() {
    set_order("");
    save_order();
}

pub fn load_tabs() {
    set_order(&sys::text(ORDER_KEY).unwrap_or_default());
    HIDDEN.store(ALL.iter().filter(|p| sys::setting(&hidden_key(p.view()))).fold(0, |all, p| all | bit(p.view())), Relaxed);
}

pub fn tab_on(v: View) -> bool {
    v == View::Settings || HIDDEN.load(Relaxed) & bit(v) == 0
}

/// Settings always stays: hidden ones are turned back on from there.
pub fn set_tab(v: View, on: bool) {
    if v != View::Settings && tab_on(v) != on {
        HIDDEN.fetch_xor(bit(v), Relaxed);
        sys::set_setting(&hidden_key(v), !on);
    }
}

/// Those whose tab is visible.
pub fn tabs() -> impl Iterator<Item = (View, char)> {
    in_order().into_iter().filter(|p| tab_on(p.view())).filter_map(|p| Some((p.view(), p.icon()?)))
}

pub trait Page: Sync {
    fn view(&self) -> View;

    fn name(&self) -> &'static str;

    /// Icon of the tab; None for a subpage.
    fn icon(&self) -> Option<char>;

    /// Tab marked while open.
    fn tab(&self) -> View {
        self.view()
    }

    fn height(&self, _: &Scene) -> f32;

    /// Clicked places; the topmost first.
    fn zones(&self, _: &Scene, _: &mut Vec<(Rect, Act)>);

    fn draw(&self, _: &mut Gfx, _: &Scene);

    /// What lies behind the whole page; it stays in place while the page slides in.
    fn ground(&self, _: &mut Gfx, _: &Scene) {}

    /// Does it want the keyboard?
    fn types(&self) -> bool {
        false
    }

    /// Top edge of the box text is typed into, on pages that want the keyboard.
    fn field_y(&self) -> f32 {
        TOP_Y
    }

    /// Row count of the scrolling list; None if it has no list.
    fn rows(&self, _: &Scene) -> Option<usize> {
        None
    }

    fn volume_bar(&self) -> Option<Rect> {
        None
    }

    fn opened(&self, _: &mut App) {}

    fn closed(&self, _: &mut App) {}

    /// Does the action if it belongs to this page and returns true. Asked even if the page is not open.
    fn press(&self, _: &mut App, _: Act) -> bool {
        false
    }

    /// This page's slider is being moved.
    fn drag(&self, _: &mut App, _: Act, _x: f32) {}

    /// The slider was released.
    fn dropped(&self, _: &mut App, _: Act) {}

    /// Does the wheel belong to this page? If not it changes the volume.
    fn wheel(&self, s: &Scene) -> bool {
        self.rows(s).is_some()
    }

    /// Rows of the list that are seen at once.
    fn seen(&self) -> usize {
        ROWS
    }

    /// One notch of the wheel.
    fn scroll(&self, app: &mut App, up: bool) {
        let last = self.rows(&app.scene).unwrap_or(0).saturating_sub(self.seen());
        app.roll(up, last);
    }
}

impl App {
    /// Moves the open list by a row; `last`: the furthest it goes.
    fn roll(&mut self, up: bool, last: usize) {
        let s = &mut self.scene;
        let next = if up { s.top.saturating_sub(1) } else { (s.top + 1).min(last) };
        if std::mem::replace(&mut s.top, next) != next {
            s.hover = None;
            self.dirty = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_page_is_listed_once_and_marks_a_tab() {
        let tabs: Vec<View> = tabs().map(|t| t.0).collect();
        for p in ALL {
            assert_eq!(ALL.iter().filter(|q| q.view() == p.view()).count(), 1, "{:?}", p.view());
            assert!(tabs.contains(&p.tab()), "{:?}", p.view());
        }
    }

    #[test]
    fn tab_order_survives_unknown_twice_written_and_new_pages() {
        let first: Vec<View> = ALL.iter().map(|p| p.view()).collect();
        assert_eq!(ordered(""), first);
        assert_eq!(*first.last().unwrap(), View::Settings);
        let o = ordered("Settings,Timer,Silinmiş,Home,Timer");
        assert_eq!((o[0], o[1], o.len(), *o.last().unwrap()), (View::Timer, View::Home, ALL.len(), View::Settings));
        assert_eq!(ordered(&names(&o)), o);
    }

    #[test]
    fn a_tab_moves_both_ways() {
        use View::{Clips, Home, Search, Tasks};
        let all = || vec![Home, Search, Clips, Tasks];
        assert_eq!(moved(all(), Home, 2), [Search, Clips, Home, Tasks]);
        assert_eq!(moved(all(), Tasks, 0), [Tasks, Home, Search, Clips]);
        assert_eq!(moved(all(), Home, 99), [Search, Clips, Tasks, Home]);
        assert_eq!(moved(all(), View::Timer, 1), all());
    }
}
