//! Look of the clock: sizes, clickable places, drawing. Does not change state.

use super::cities;
use super::watch::{self, Watch};
use crate::alarms::Alarm;
use crate::gfx::{Align, Font, Gfx, Rect};
use crate::i18n;
use crate::input::Input;
use crate::measure::{BODY, NAME, R_LARGE, R_MEDIUM, SMALL, STRONG, TYPED};
use crate::plate;
use crate::sys;
use crate::theme::Theme;
use crate::tools::frame::BAR;
use crate::tools::parts::{self, LABEL};

pub const SIZE: (f32, f32) = (380.0, 580.0);
const PAD: f32 = 14.0;
const WIDE: f32 = SIZE.0 - 2.0 * PAD;
/// Where the pages start.
const TOP: f32 = BAR + 50.0;
/// Room of the large digits every page begins with.
const HEAD: f32 = 68.0;
/// Where the lists start, below the time and two lines about it.
const LIST: f32 = TOP + HEAD + 46.0;
const LAPS_TOP: f32 = TOP + HEAD + 16.0;
const ROW: f32 = 62.0;
const SLIM: f32 = 40.0;
const LAP: f32 = 30.0;
const CLOCK: Font = Font::new(560, 600);
const DIGITS: Font = Font::new(260, 600);
pub const ROWS: usize = 5;
pub const SLIM_ROWS: usize = 9;
pub const LAPS: usize = 11;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tab {
    Alarms,
    Watch,
    World,
}

const TABS: [Tab; 3] = [Tab::Alarms, Tab::Watch, Tab::World];

/// What typing goes into while an alarm is being set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Field {
    Hour,
    Minute,
    Name,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    Tab(Tab),
    Add,
    Alarm(usize),
    Switch(usize),
    Remove(usize),
    Field(Field),
    /// Later or earlier.
    Step(Field, bool),
    /// Monday is 0.
    Day(i64),
    Save,
    Back,
    Turn,
    Lap,
    Clear,
    Pick(usize),
}

/// An alarm being set.
pub struct Edit {
    /// None: a new one.
    pub id: Option<u64>,
    pub hour: i64,
    pub minute: i64,
    pub days: u8,
    pub name: Input,
    pub field: Field,
    /// Digits typed into the field so far.
    pub typed: usize,
}

pub struct Scene<'a> {
    pub tab: Tab,
    pub alarms: &'a [Alarm],
    pub edit: Option<&'a Edit>,
    pub watch: &'a Watch,
    /// Ms since 1970.
    pub now: i64,
    pub world: &'a [usize],
    /// Search for a city and what it found.
    pub search: Option<(&'a Input, &'a [usize])>,
    pub top: usize,
    pub hover: Option<Part>,
    /// When the next alarm rings.
    pub next: &'a str,
}

fn tab(i: usize) -> Rect {
    let w = WIDE / TABS.len() as f32;
    Rect::new(PAD + i as f32 * w, BAR + 4.0, w, 34.0)
}

fn row(i: usize) -> Rect {
    Rect::new(PAD, LIST + i as f32 * ROW, WIDE, ROW - 8.0)
}

fn slim(i: usize) -> Rect {
    Rect::new(PAD, TOP + 50.0 + i as f32 * SLIM, WIDE, SLIM)
}

fn switch(r: Rect) -> Rect {
    Rect::new(r.x + r.w - 56.0, r.y + (r.h - 24.0) / 2.0, 44.0, 24.0)
}

fn cross(r: Rect, from_right: f32) -> Rect {
    Rect::new(r.x + r.w - from_right, r.y + (r.h - 30.0) / 2.0, 30.0, 30.0)
}

fn bottom() -> Rect {
    Rect::new(PAD, SIZE.1 - PAD - 40.0, WIDE, 40.0)
}

fn half(right: bool) -> Rect {
    let b = bottom();
    let w = (b.w - 10.0) / 2.0;
    Rect::new(b.x + if right { w + 10.0 } else { 0.0 }, b.y, w, b.h)
}

fn digits(f: Field) -> Rect {
    Rect::new(SIZE.0 / 2.0 + if f == Field::Hour { -104.0 } else { 16.0 }, TOP + 48.0, 88.0, 74.0)
}

pub fn name_line() -> Rect {
    Rect::new(PAD, TOP + 270.0, WIDE, 42.0)
}

pub fn search_line() -> Rect {
    Rect::new(PAD, TOP, WIDE, 42.0)
}

/// Where the text stands in a box.
pub fn inside(r: Rect) -> Rect {
    Rect::new(r.x + 14.0, r.y, r.w - 28.0, r.h)
}

fn day(place: i64) -> Rect {
    let w = (WIDE - 6.0 * 5.0) / 7.0;
    Rect::new(PAD + place as f32 * (w + 5.0), TOP + 188.0, w, 38.0)
}

/// Days in the order of the user's calendar.
fn week() -> impl Iterator<Item = (Rect, i64)> {
    let first = sys::first_weekday();
    (0..7).map(move |i| (day(i), (first + i) % 7))
}

pub fn parts(s: &Scene) -> Vec<(Rect, Part)> {
    let mut all = Vec::new();
    if let Some(e) = s.edit {
        for f in [Field::Hour, Field::Minute] {
            let d = digits(f);
            all.extend([(d, Part::Field(f)), (Rect::new(d.x, d.y - 36.0, d.w, 34.0), Part::Step(f, true)), (Rect::new(d.x, d.y + d.h + 2.0, d.w, 34.0), Part::Step(f, false))]);
        }
        all.extend(week().map(|(r, d)| (r, Part::Day(d))));
        all.extend([(name_line(), Part::Field(Field::Name)), (half(false), Part::Back), (half(true), Part::Save)]);
        if e.id.is_some() {
            all.push((Rect::new(PAD, bottom().y - 52.0, WIDE, 38.0), Part::Remove(usize::MAX)));
        }
        return all;
    }
    if let Some((_, found)) = s.search {
        all.extend(found.iter().skip(s.top).take(SLIM_ROWS).enumerate().map(|(i, _)| (slim(i), Part::Pick(s.top + i))));
        all.push((bottom(), Part::Back));
        return all;
    }
    all.extend(TABS.iter().enumerate().map(|(i, t)| (tab(i), Part::Tab(*t))));
    match s.tab {
        Tab::Alarms => {
            for i in (s.top..s.alarms.len()).take(ROWS) {
                let r = row(i - s.top);
                all.extend([(switch(r), Part::Switch(i)), (r, Part::Alarm(i))]);
            }
            all.push((bottom(), Part::Add));
        }
        Tab::Watch => {
            all.push((half(true), Part::Turn));
            all.push((half(false), if s.watch.running() { Part::Lap } else { Part::Clear }));
        }
        Tab::World => {
            for i in (s.top..s.world.len()).take(ROWS) {
                all.push((cross(row(i - s.top), 38.0), Part::Remove(i)));
            }
            all.push((bottom(), Part::Add));
        }
    }
    all
}

/// Width of a time whose digits are all as wide as the widest.
fn even(g: &mut Gfx, text: &str, font: Font) -> f32 {
    g.width(&text.replace(|c: char| c.is_ascii_digit(), "0"), font)
}

/// "Weekdays", "Every day", "Mon Fri"; for one that rings once, that.
fn days_text(days: u8) -> String {
    match days {
        0 => i18n::t("tools.clock.once").into(),
        0b111_1111 => i18n::t("tools.clock.every_day").into(),
        0b001_1111 => i18n::t("tools.clock.weekdays").into(),
        0b110_0000 => i18n::t("tools.clock.weekend").into(),
        _ => week().filter(|(_, d)| days >> d & 1 == 1).map(|(_, d)| sys::weekday_name(d)).collect::<Vec<_>>().join(" "),
    }
}

pub fn draw(g: &mut Gfx, t: &Theme, s: &Scene) {
    if let Some(e) = s.edit {
        edit(g, t, s, e);
    } else if let Some((typed, found)) = s.search {
        search(g, t, s, typed, found);
    } else {
        let names = [i18n::t("tools.clock.alarms"), i18n::t("tools.clock.stopwatch"), i18n::t("tools.clock.world")];
        let place = |wanted: Tab| TABS.iter().position(|p| *p == wanted);
        let over = if let Some(Part::Tab(p)) = s.hover { place(p) } else { None };
        parts::tabs(g, t, &[0, 1, 2].map(|i| (tab(i), names[i])), place(s.tab).unwrap_or(0), over);
        match s.tab {
            Tab::Alarms => alarms(g, t, s),
            Tab::Watch => stopwatch(g, t, s),
            Tab::World => world(g, t, s),
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Main,
    Plain,
    /// There is nothing for it to do now.
    Faint,
}

fn button(g: &mut Gfx, t: &Theme, s: &Scene, r: Rect, p: Part, text: &str, kind: Kind) {
    let (main, live) = (kind == Kind::Main, kind != Kind::Faint);
    plate::filled(g, t, r, R_MEDIUM, main.then(|| t.accent()));
    if s.hover == Some(p) && live {
        g.fill(r, R_MEDIUM, if main { crate::gfx::Color(1.0, 1.0, 1.0, 0.12) } else { t.hover() });
    }
    g.text(text, r, LABEL.align(Align::Center), if main { t.surface } else if live { t.ink } else { t.dim.a(0.5) });
}

/// The time here, what day it is, and one line more.
fn today(g: &mut Gfx, t: &Theme, more: &str) {
    let line = |y: f32, h: f32| Rect::new(PAD, TOP + y, WIDE, h);
    g.text(&sys::clock(), line(0.0, HEAD), CLOCK.align(Align::Center), t.ink);
    g.text(&sys::day(), line(HEAD - 2.0, 20.0), NAME.align(Align::Center), t.dim);
    g.text(more, line(HEAD + 18.0, 20.0), SMALL.align(Align::Center), t.accent());
}

/// Beside a list that goes on beyond its place `r`: which of its rows are in view.
fn position(g: &Gfx, t: &Theme, r: Rect, top: usize, seen: usize, all: usize) {
    if all > seen {
        let one = r.h / all as f32;
        g.fill(Rect::new(r.x + r.w + 5.0, r.y + top as f32 * one, 3.0, seen as f32 * one), 1.5, t.veil.a(0.25));
    }
}

fn empty(g: &mut Gfx, t: &Theme, icon: char, text: &str) {
    let y = (LIST + bottom().y - 78.0) / 2.0;
    g.icon(icon, Rect::new(PAD, y, WIDE, 44.0), 340, t.dim);
    g.text(text, Rect::new(PAD, y + 54.0, WIDE, 24.0), BODY.align(Align::Center), t.dim);
}

fn alarms(g: &mut Gfx, t: &Theme, s: &Scene) {
    today(g, t, s.next);
    if s.alarms.is_empty() {
        empty(g, t, '\u{EA8F}', i18n::t("tools.clock.no_alarms"));
    }
    position(g, t, Rect { h: ROWS as f32 * ROW - 8.0, ..row(0) }, s.top, ROWS, s.alarms.len());
    for (i, a) in s.alarms.iter().enumerate().skip(s.top).take(ROWS) {
        let r = row(i - s.top);
        plate::card(g, t, r, R_LARGE);
        if s.hover == Some(Part::Alarm(i)) {
            g.fill(r, R_LARGE, t.hover());
        }
        let ink = if a.on { t.ink } else { t.dim };
        let time = sys::time_text(a.at);
        let w = even(g, &time, DIGITS) + 4.0;
        g.text(&time, Rect::new(r.x + 16.0, r.y, w, r.h), DIGITS, ink);
        let (x, right) = (r.x + 16.0 + w + 14.0, switch(r).x - 10.0);
        let days = days_text(a.days);
        if a.name.is_empty() {
            g.text(&days, Rect::new(x, r.y, right - x, r.h), SMALL, t.dim);
        } else {
            g.text(&a.name, Rect::new(x, r.y + 8.0, right - x, 20.0), STRONG, ink);
            g.text(&days, Rect::new(x, r.y + 28.0, right - x, 18.0), SMALL, t.dim);
        }
        let k = switch(r);
        plate::switch(g, t, Rect::new(k.x + 8.0, k.y + 2.0, 36.0, 20.0), a.on, s.hover == Some(Part::Switch(i)));
    }
    button(g, t, s, bottom(), Part::Add, i18n::t("tools.clock.add_alarm"), Kind::Main);
}

fn edit(g: &mut Gfx, t: &Theme, s: &Scene, e: &Edit) {
    let title = if e.id.is_some() { i18n::t("tools.clock.change_alarm") } else { i18n::t("tools.clock.add_alarm") };
    g.text(title, Rect::new(PAD, BAR + 4.0, WIDE, 34.0), STRONG.align(Align::Center), t.dim);
    let big = Font::new(480, 600).align(Align::Center);
    for (f, v) in [(Field::Hour, e.hour), (Field::Minute, e.minute)] {
        let r = digits(f);
        plate::card(g, t, r, R_LARGE);
        if e.field == f {
            g.stroke(r, R_LARGE, 1.5, t.accent());
        }
        g.text(&format!("{v:02}"), r, big, t.ink);
        for (up, icon, y) in [(true, '\u{E70E}', r.y - 36.0), (false, '\u{E70D}', r.y + r.h + 2.0)] {
            let at = Rect::new(r.x, y, r.w, 34.0);
            if s.hover == Some(Part::Step(f, up)) {
                g.fill(at, R_MEDIUM, t.hover());
            }
            g.icon(icon, at, 130, t.dim);
        }
    }
    g.text(":", Rect::new(SIZE.0 / 2.0 - 16.0, digits(Field::Hour).y - 4.0, 32.0, 74.0), big, t.ink);
    for (r, d) in week() {
        let on = e.days >> d & 1 == 1;
        plate::filled(g, t, r, R_MEDIUM, on.then(|| plate::tint(t)));
        plate::hover(g, t, r, R_MEDIUM, s.hover == Some(Part::Day(d)));
        g.text(sys::weekday_name(d), r, LABEL.align(Align::Center), if on { t.ink } else { t.dim });
    }
    g.text(&days_text(e.days), Rect::new(PAD, TOP + 230.0, WIDE, 26.0), SMALL.align(Align::Center), t.dim);
    let r = name_line();
    typing(g, t, r, &e.name, i18n::t("tools.clock.name"), e.field == Field::Name);
    if e.id.is_some() {
        let r = Rect::new(PAD, bottom().y - 52.0, WIDE, 38.0);
        if s.hover == Some(Part::Remove(usize::MAX)) {
            g.fill(r, R_MEDIUM, t.hover());
        }
        g.text(i18n::t("tools.clock.delete"), r, LABEL.align(Align::Center), t.late);
    }
    button(g, t, s, half(false), Part::Back, i18n::t("tools.paint.cancel"), Kind::Plain);
    button(g, t, s, half(true), Part::Save, i18n::t("editor.view.save"), Kind::Main);
}

fn typing(g: &mut Gfx, t: &Theme, r: Rect, text: &Input, hint: &str, here: bool) {
    plate::card(g, t, r, R_MEDIUM);
    if here {
        g.stroke(r, R_MEDIUM, 1.5, t.accent());
    }
    text.hint(g, hint, inside(r), TYPED, t.dim);
    text.draw(g, inside(r), TYPED, t.ink, here.then(|| t.accent()));
}

fn stopwatch(g: &mut Gfx, t: &Theme, s: &Scene) {
    let (w, total) = (s.watch, s.watch.total(s.now));
    let font = if total >= 3_600_000 { Font::new(460, 600) } else { CLOCK };
    let text = watch::text(total);
    let digit = g.width("0", font);
    let mark = g.width(":", font);
    let cell = |c: char| if c.is_ascii_digit() { digit } else { mark };
    let mut x = PAD + (WIDE - text.chars().map(cell).sum::<f32>()) / 2.0;
    // Alone it stands in the middle of the page, above laps where the time is on the others.
    let y = if w.laps.is_empty() { (TOP + bottom().y - HEAD) / 2.0 } else { TOP };
    // Each digit in a place of its own: they must not sway while they change.
    for c in text.chars() {
        let w = cell(c);
        g.text(c.encode_utf8(&mut [0; 4]), Rect::new(x - 4.0, y, w + 8.0, HEAD), font.align(Align::Center), t.ink);
        x += w;
    }
    position(g, t, Rect::new(PAD, LAPS_TOP, WIDE, LAPS as f32 * LAP), s.top, LAPS, w.laps.len());
    let shown = w.laps.len().min(LAPS + s.top) - s.top.min(w.laps.len());
    let fastest = (w.laps.len() > 2).then(|| (0..w.laps.len()).min_by_key(|i| w.length(*i))).flatten();
    for n in 0..shown {
        // The last lap comes first.
        let i = w.laps.len() - 1 - s.top - n;
        let r = Rect::new(PAD + 10.0, LAPS_TOP + n as f32 * LAP, WIDE - 20.0, LAP);
        let ink = if fastest == Some(i) { t.accent() } else { t.ink };
        g.text(&i18n::tf("tools.clock.lap_n", &[("n", &(i + 1))]), r, SMALL, t.dim);
        g.text(&watch::text(w.length(i)), r, STRONG.align(Align::Center), ink);
        g.text(&watch::text(w.laps[i]), r, SMALL.align(Align::Right), t.dim);
    }
    let (left, live) = if w.running() { ((Part::Lap, i18n::t("tools.clock.lap")), true) } else { ((Part::Clear, i18n::t("tools.clock.clear")), !w.fresh()) };
    button(g, t, s, half(false), left.0, left.1, if live { Kind::Plain } else { Kind::Faint });
    let turn = if w.running() { i18n::t("tools.clock.pause") } else if w.fresh() { i18n::t("tools.clock.start") } else { i18n::t("tools.clock.go_on") };
    button(g, t, s, half(true), Part::Turn, turn, Kind::Main);
}

fn world(g: &mut Gfx, t: &Theme, s: &Scene) {
    today(g, t, "");
    if s.world.is_empty() {
        empty(g, t, '\u{E774}', i18n::t("tools.clock.no_cities"));
    }
    position(g, t, Rect { h: ROWS as f32 * ROW - 8.0, ..row(0) }, s.top, ROWS, s.world.len());
    for (i, city) in s.world.iter().enumerate().skip(s.top).take(ROWS) {
        let r = row(i - s.top);
        plate::card(g, t, r, R_LARGE);
        let there = cities::now(*city);
        let time = there.as_ref().map_or("–".into(), |n| sys::time_text(n.at));
        let k = cross(r, 38.0);
        let w = g.width(&time, DIGITS) + 4.0;
        g.text(&time, Rect::new(k.x - w - 4.0, r.y, w, r.h), DIGITS, t.ink);
        let room = k.x - w - 12.0 - r.x - 16.0;
        g.text(cities::name(*city), Rect::new(r.x + 16.0, r.y + 8.0, room, 20.0), STRONG, t.ink);
        if let Some(n) = there {
            g.text(&n.note, Rect::new(r.x + 16.0, r.y + 28.0, room, 18.0), SMALL, t.dim);
        }
        let over = s.hover == Some(Part::Remove(i));
        if over {
            g.fill(k, R_MEDIUM, t.hover());
        }
        g.icon('\u{E8BB}', k, 90, if over { t.late } else { t.dim });
    }
    button(g, t, s, bottom(), Part::Add, i18n::t("tools.clock.add_city"), Kind::Main);
}

fn search(g: &mut Gfx, t: &Theme, s: &Scene, typed: &Input, found: &[usize]) {
    g.text(i18n::t("tools.clock.add_city"), Rect::new(PAD, BAR + 4.0, WIDE, 34.0), STRONG.align(Align::Center), t.dim);
    typing(g, t, search_line(), typed, i18n::t("tools.clock.search"), true);
    position(g, t, Rect { h: SLIM_ROWS as f32 * SLIM, ..slim(0) }, s.top, SLIM_ROWS, found.len());
    for (i, city) in found.iter().skip(s.top).take(SLIM_ROWS).enumerate() {
        let r = slim(i);
        if s.hover == Some(Part::Pick(s.top + i)) {
            g.fill(r, R_MEDIUM, t.hover());
        }
        g.text(cities::name(*city), inside(r), BODY, t.ink);
        if let Some(n) = cities::now(*city) {
            g.text(&sys::time_text(n.at), inside(r), SMALL.align(Align::Right), t.dim);
        }
    }
    if found.is_empty() {
        g.text(i18n::t("tools.clock.no_such_city"), slim(1), BODY.align(Align::Center), t.dim);
    }
    button(g, t, s, bottom(), Part::Back, i18n::t("tools.paint.cancel"), Kind::Plain);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::{snapshot, theme};
    use crate::tools::frame;

    fn scene<'a>(alarms: &'a [Alarm], watch: &'a Watch, world: &'a [usize]) -> Scene<'a> {
        Scene { tab: Tab::Alarms, alarms, edit: None, watch, now: 0, world, search: None, top: 0, hover: None, next: "" }
    }

    fn alarm(at: i64, days: u8, on: bool, name: &str) -> Alarm {
        Alarm { id: at as u64, at, days, on, next: 0, name: name.into() }
    }

    fn a_change(id: Option<u64>) -> Edit {
        Edit { id, hour: 7, minute: 30, days: 0b1_1111, name: "Okul".into(), field: Field::Hour, typed: 0 }
    }

    #[test]
    fn everything_fits_and_nothing_overlaps() {
        let (many, w, world) = (vec![alarm(450, 0, true, ""); 9], Watch::default(), [0; 9]);
        let (e, typed, found) = (a_change(Some(1)), Input::default(), [0; 38]);
        let base = scene(&many, &w, &world);
        let mut all = vec![Scene { edit: Some(&e), ..scene(&many, &w, &world) }, Scene { search: Some((&typed, &found)), ..scene(&many, &w, &world) }];
        all.extend(TABS.map(|tab| Scene { tab, ..scene(&many, &w, &world) }));
        all.push(base);
        for s in all {
            let parts = parts(&s);
            for (i, (r, p)) in parts.iter().enumerate() {
                assert!(r.x >= 0.0 && r.x + r.w <= SIZE.0 && r.y >= BAR && r.y + r.h <= SIZE.1, "{p:?}");
                for (q, other) in &parts[i + 1..] {
                    // The switch lies on its row.
                    let apart = r.x + r.w <= q.x + 0.01 || q.x + q.w <= r.x + 0.01 || r.y + r.h <= q.y + 0.01 || q.y + q.h <= r.y + 0.01;
                    assert!(apart || matches!((p, other), (Part::Switch(a), Part::Alarm(b)) if a == b), "{p:?} {other:?}");
                }
            }
        }
        // The lists end before the buttons below them.
        assert!(row(ROWS - 1).y + row(0).h <= bottom().y - 8.0 && LAPS_TOP + LAPS as f32 * LAP <= bottom().y - 8.0 && slim(SLIM_ROWS).y <= bottom().y - 8.0);
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn clock_screens() {
        let alarms = [alarm(450, 0b1_1111, true, "Okul"), alarm(570, 0b110_0000, true, ""), alarm(1260, 0b1_0101, false, "Spor salonu"), alarm(840, 0, true, "Fırındaki kek")];
        let mut w = Watch::default();
        w.turn(0);
        [31_240, 60_110, 92_870, 121_500].into_iter().for_each(|t| w.lap(t));
        let (e, typed) = (a_change(Some(1)), Input::from("a"));
        let found = cities::found("a");
        for dark in [false, true] {
            let theme = theme(dark);
            let base = || Scene { now: 127_350, next: "7 sa 20 dk sonra çalacak", ..scene(&alarms, &w, &[20, 26, 37, 10]) };
            let (many, fresh) = ([&alarms[..], &alarms[..]].concat(), Watch::default());
            let all = [
                ("alarms", Scene { hover: Some(Part::Alarm(1)), ..base() }),
                ("edit", Scene { edit: Some(&e), ..base() }),
                ("watch", Scene { tab: Tab::Watch, ..base() }),
                ("world", Scene { tab: Tab::World, hover: Some(Part::Remove(1)), ..base() }),
                ("search", Scene { search: Some((&typed, &found)), hover: Some(Part::Pick(2)), ..base() }),
                ("empty", Scene { alarms: &[], next: "", ..base() }),
                ("many", Scene { alarms: &many, top: 2, ..base() }),
                ("fresh", Scene { tab: Tab::Watch, watch: &fresh, ..base() }),
            ];
            for (name, s) in all {
                snapshot(&format!("clock-{name}-{}", if dark { "dark" } else { "light" }), SIZE.0, SIZE.1, |g| {
                    frame::look(g, &theme, SIZE, crate::own::Own::Clock.name(), false);
                    draw(g, &theme, &s);
                });
            }
        }
    }
}
