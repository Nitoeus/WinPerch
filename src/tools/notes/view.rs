//! Look of both kinds of window: sizes, clickable places, drawing. Does not change state.

use super::store::Note;
use crate::gfx::{Align, Color, Font, Gfx, Rect};
use crate::i18n;
use crate::input::Input;
use crate::measure::{HEADING, R_LARGE, R_MEDIUM, R_SMALL, SMALL, STRONG, TYPED};
use crate::page::{Look, Page};
use crate::plate;
use crate::theme::{NOTE_COLORS, Theme};
use crate::tools::frame::BAR;

const PAD: f32 = 12.0;
const LIST_W: f32 = 252.0;
const SIDE: f32 = 34.0;
const FIND_H: f32 = 36.0;
const ROW: f32 = 58.0;
const DOT: f32 = 24.0;
/// Row of buttons at the top of the note.
const TOOLS: f32 = 44.0;
const FOOT: f32 = 26.0;
pub const LEAST: (f32, f32) = (640.0, 420.0);
pub const SIZE: (f32, f32) = (860.0, 600.0);
const LABEL: Font = Font::new(120, 500);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Find,
    New,
    /// By its place in the list.
    Row(usize),
    /// Turns between the notes and the deleted ones.
    Deleted,
    Color(usize),
    /// Puts it on the desktop or takes it back.
    Desk,
    /// Boxes to tick for the selected lines.
    Boxes,
    /// When to be reminded of it.
    Bell,
    /// The typed time and the button that takes it.
    When,
    Set,
    Delete,
    BringBack,
    /// Undoes the last deletion.
    Undo,
    Page,
}

/// One note in the list.
pub struct Card {
    pub id: u64,
    pub title: String,
    pub more: String,
    pub when: String,
    pub color: usize,
    pub on_desk: bool,
    pub bell: bool,
}

impl Card {
    pub fn new(n: &Note, now: i64) -> Self {
        Self { id: n.id, title: n.title().chars().take(80).collect(), more: n.more(), when: crate::notes::ago(n.deleted.unwrap_or(n.changed), now), color: n.color, on_desk: n.desk.is_some(), bell: n.due.is_some() }
    }
}

#[derive(Clone)]
pub struct Scene<'a> {
    pub size: (f32, f32),
    pub find: &'a Input,
    /// The keyboard writes into the search box, not on the note.
    pub finding: bool,
    pub cards: &'a [Card],
    /// How far the list is scrolled, in dips.
    pub top: f32,
    pub chosen: Option<u64>,
    /// The deleted notes are listed.
    pub deleted: bool,
    pub deleted_count: usize,
    pub color: usize,
    pub on_desk: bool,
    /// When the perch reminds of it.
    pub due: Option<String>,
    /// The time being typed and how it is understood.
    pub when: Option<(&'a Input, Option<String>)>,
    pub hover: Option<Part>,
    /// The last deletion can be undone.
    pub undo: bool,
    pub failed: bool,
}

pub fn list(size: (f32, f32)) -> Rect {
    let y = BAR + FIND_H + 10.0;
    Rect::new(PAD, y, LIST_W, size.1 - y - SIDE - PAD - 6.0)
}

/// How far the list can be scrolled.
pub fn hidden(size: (f32, f32), rows: usize) -> f32 {
    (rows as f32 * ROW - list(size).h).max(0.0)
}

fn card(size: (f32, f32)) -> Rect {
    let x = PAD + LIST_W + PAD;
    Rect::new(x, BAR, size.0 - x - PAD, size.1 - BAR - PAD)
}

/// Where the text of the note stands.
fn paper(size: (f32, f32)) -> Rect {
    let c = card(size);
    Rect::new(c.x + 20.0, c.y + TOOLS, c.w - 40.0, c.h - TOOLS - FOOT - 4.0)
}

fn undo(size: (f32, f32)) -> Rect {
    let c = card(size);
    Rect::new(c.x + (c.w - 250.0) / 2.0, c.y + c.h - 56.0, 250.0, 36.0)
}

/// Asks for the time of a reminder, under the bell.
fn when(size: (f32, f32)) -> Rect {
    let c = card(size);
    Rect::new(c.x + c.w - 282.0, c.y + TOOLS + 2.0, 272.0, 82.0)
}

fn when_field(size: (f32, f32)) -> Rect {
    let r = when(size);
    Rect::new(r.x + 10.0, r.y + 10.0, r.w - 84.0, 34.0)
}

pub fn when_line(size: (f32, f32)) -> Rect {
    let r = when_field(size);
    Rect::new(r.x + 10.0, r.y, r.w - 20.0, r.h)
}

pub fn parts(s: &Scene) -> Vec<(Rect, Part)> {
    let mut all = Vec::new();
    if s.when.is_some() {
        let f = when_field(s.size);
        all.push((f, Part::When));
        all.push((Rect::new(f.x + f.w + 6.0, f.y, 58.0, f.h), Part::Set));
    }
    if s.undo {
        all.push((undo(s.size), Part::Undo));
    }
    all.push((Rect::new(PAD, BAR, LIST_W - FIND_H - 8.0, FIND_H), Part::Find));
    all.push((Rect::new(PAD + LIST_W - FIND_H, BAR, FIND_H, FIND_H), Part::New));
    let l = list(s.size);
    for i in 0..s.cards.len() {
        let y = l.y + i as f32 * ROW - s.top;
        let (from, to) = (y.max(l.y), (y + ROW - 4.0).min(l.y + l.h));
        if to > from {
            all.push((Rect::new(l.x, from, l.w, to - from), Part::Row(i)));
        }
    }
    all.push((Rect::new(PAD, s.size.1 - PAD - SIDE, LIST_W, SIDE), Part::Deleted));
    if s.chosen.is_none() {
        return all;
    }
    let c = card(s.size);
    let y = c.y + (TOOLS - SIDE) / 2.0;
    if s.deleted {
        all.push((Rect::new(c.x + c.w - 126.0, y, 116.0, SIDE), Part::BringBack));
    } else {
        all.extend((0..NOTE_COLORS.len() + 1).map(|i| (Rect::new(c.x + 14.0 + i as f32 * DOT, y, DOT, SIDE), Part::Color(i))));
        for (i, p) in [Part::Desk, Part::Bell, Part::Boxes].into_iter().enumerate() {
            all.push((Rect::new(c.x + c.w - (i + 2) as f32 * SIDE - 14.0, y, SIDE, SIDE), p));
        }
        all.push((Rect::new(c.x + c.w - SIDE - 10.0, y, SIDE, SIDE), Part::Delete));
        all.push((Rect::new(c.x, c.y + TOOLS, c.w, c.h - TOOLS), Part::Page));
    }
    all
}

/// The typed text of the search box.
pub fn find_line() -> Rect {
    Rect::new(PAD + 34.0, BAR, LIST_W - FIND_H - 8.0 - 44.0, FIND_H)
}

pub const FIND: Font = TYPED;

fn look(t: &Theme, writing: bool) -> Look {
    Look { ink: t.ink, caret: writing.then(|| t.accent()), marked: t.accent().a(0.3), ticked: (t.accent(), t.surface) }
}

pub fn draw(g: &mut Gfx, t: &Theme, s: &Scene, page: &mut Page) {
    let find = Rect::new(PAD, BAR, LIST_W - FIND_H - 8.0, FIND_H);
    plate::card(g, t, find, R_MEDIUM);
    if s.finding {
        g.stroke(find, R_MEDIUM, 1.0, t.accent().a(0.7));
    }
    g.icon('\u{E721}', Rect::new(find.x + 8.0, find.y, 22.0, find.h), 130, t.dim);
    if s.find.is_empty() {
        g.text(i18n::t("tools.notes.search"), find_line(), FIND, t.dim);
    }
    s.find.draw(g, find_line(), FIND, t.ink, s.finding.then(|| t.accent()));
    draw_list(g, t, s);
    let c = card(s.size);
    plate::card(g, t, c, R_LARGE);
    if s.chosen.is_some() {
        g.fill(c, R_LARGE, tint(t, s.color));
        page.draw(g, paper(s.size), &look(t, !s.finding && !s.deleted && s.when.is_none()));
        if page.text().is_empty() {
            g.text(i18n::t("tools.notes.write_here"), Rect::new(paper(s.size).x, paper(s.size).y, 300.0, 23.0), Font::new(170, 600), t.dim.a(0.6));
        }
    } else {
        let text = if !s.find.is_empty() { i18n::t("tools.notes.not_found") } else if s.deleted { i18n::t("tools.notes.none_deleted") } else { i18n::t("tools.notes.none") };
        g.text(text, c, LABEL.align(Align::Center), t.dim);
    }
    let foot = Rect::new(c.x + 20.0, c.y + c.h - FOOT - 2.0, c.w - 40.0, FOOT);
    if s.failed {
        g.text(i18n::t("tools.notes.couldnt_save"), foot, SMALL, t.late);
    } else if s.deleted && s.chosen.is_some() {
        g.text(i18n::t("tools.notes.thirty_days"), foot, SMALL, t.dim);
    } else if let Some(due) = s.due.as_ref().filter(|_| s.chosen.is_some()) {
        g.icon('\u{EA8F}', Rect::new(foot.x, foot.y, 16.0, foot.h), 110, t.accent());
        g.text(due, Rect::new(foot.x + 22.0, foot.y, foot.w - 22.0, foot.h), SMALL, t.dim);
    }
    if let Some((typed, understood)) = &s.when {
        draw_when(g, t, s, typed, understood.as_deref());
    }
    let all = parts(s);
    for (r, p) in &all {
        button(g, t, s, *r, *p);
    }
    if let Some((r, p)) = all.iter().find(|(_, p)| s.hover == Some(*p))
        && let Some(name) = name(s, *p)
    {
        tip(g, t, name, *r, s.size.0);
    }
}

fn draw_when(g: &mut Gfx, t: &Theme, s: &Scene, typed: &Input, understood: Option<&str>) {
    let (r, f, line) = (when(s.size), when_field(s.size), when_line(s.size));
    g.fill(r, R_LARGE, t.surface);
    plate::card(g, t, r, R_LARGE);
    g.fill(f, R_MEDIUM, t.veil.a(0.06));
    g.stroke(f, R_MEDIUM, 1.0, t.accent().a(0.7));
    if typed.is_empty() {
        g.text(i18n::t("tools.notes.when_example"), line, FIND, t.dim);
    }
    typed.draw(g, line, FIND, t.ink, Some(t.accent()));
    let below = Rect::new(line.x, f.y + f.h + 5.0, r.w - 40.0, 24.0);
    match understood {
        Some(at) => g.text(at, below, SMALL, t.accent()),
        None => g.text(i18n::t("tools.notes.when_unknown"), below, SMALL, t.dim),
    }
}

fn draw_list(g: &mut Gfx, t: &Theme, s: &Scene) {
    let l = list(s.size);
    let hidden = hidden(s.size, s.cards.len());
    g.push_soft(l, if s.top > 1.0 { 12.0 } else { 0.0 }, if s.top < hidden - 1.0 { 12.0 } else { 0.0 });
    for (i, c) in s.cards.iter().enumerate() {
        let r = Rect::new(l.x, l.y + i as f32 * ROW - s.top, l.w, ROW - 4.0);
        if r.y + r.h < l.y || r.y > l.y + l.h {
            continue;
        }
        if s.chosen == Some(c.id) {
            plate::card(g, t, r, R_MEDIUM);
            g.fill(Rect::new(r.x, r.y + 16.0, 3.0, r.h - 32.0), 1.5, t.accent());
        } else if s.hover == Some(Part::Row(i)) {
            g.fill(r, R_MEDIUM, t.hover());
        }
        let x = r.x + 12.0;
        let mut right = r.x + r.w - 12.0;
        if c.on_desk {
            g.icon('\u{E718}', Rect::new(right - 14.0, r.y + 8.0, 16.0, 20.0), 105, t.accent());
            right -= 20.0;
        }
        if c.bell {
            g.icon('\u{EA8F}', Rect::new(right - 14.0, r.y + 8.0, 16.0, 20.0), 105, t.accent());
            right -= 20.0;
        }
        if let Some(color) = NOTE_COLORS.get(c.color.wrapping_sub(1)) {
            g.fill(Rect::new(right - 9.0, r.y + 13.5, 9.0, 9.0), 4.5, Color::hex(*color));
            right -= 15.0;
        }
        let title = if c.title.is_empty() { i18n::t("tools.notes.new") } else { &c.title };
        g.text(title, Rect::new(x, r.y + 7.0, right - x, 21.0), STRONG, if c.title.is_empty() { t.dim } else { t.ink });
        let w = g.width(&c.when, SMALL) + 1.0;
        g.text(&c.when, Rect::new(x, r.y + 28.0, w, 18.0), SMALL, t.dim);
        g.text(&c.more, Rect::new(x + w + 8.0, r.y + 28.0, r.x + r.w - 12.0 - x - w - 8.0, 18.0), SMALL, t.dim.a(0.8));
    }
    g.pop_clip();
    if s.cards.is_empty() && s.find.is_empty() {
        g.text(if s.deleted { i18n::t("tools.notes.none_deleted") } else { i18n::t("tools.notes.none") }, Rect::new(l.x + 12.0, l.y, l.w, 30.0), SMALL, t.dim);
    }
    if hidden > 0.0 {
        let k = l.h / (hidden + l.h);
        g.fill(Rect::new(l.x + l.w + 3.0, l.y + s.top * k, 3.0, l.h * k), 1.5, t.veil.a(0.2));
    }
}

/// Colour of a note, laid thinly so text stays readable. 0 is none.
pub fn tint(t: &Theme, color: usize) -> Color {
    let none = Color(0.0, 0.0, 0.0, 0.0);
    NOTE_COLORS.get(color.wrapping_sub(1)).map_or(none, |c| Color::hex(*c).a(if t.light { 0.25 } else { 0.16 }))
}

fn name(s: &Scene, p: Part) -> Option<&'static str> {
    Some(match p {
        Part::New => i18n::t("tools.notes.new_key"),
        Part::Desk if s.on_desk => i18n::t("tools.notes.off_desk"),
        Part::Desk => i18n::t("tools.notes.on_desk"),
        Part::Boxes => i18n::t("tools.notes.boxes"),
        Part::Bell if s.when.is_none() => i18n::t("tools.notes.remind"),
        Part::Delete => i18n::t("tools.notes.delete"),
        _ => return None,
    })
}

/// Name of a button, under it.
fn tip(g: &mut Gfx, t: &Theme, text: &str, r: Rect, right: f32) {
    let w = g.width(text, SMALL) + 22.0;
    let at = Rect::new((r.x + r.w / 2.0 - w / 2.0).clamp(4.0, (right - w - 4.0).max(4.0)), r.y + r.h + 5.0, w, 27.0);
    g.fill(at, R_SMALL, t.surface);
    plate::card(g, t, at, R_SMALL);
    g.text(text, at, SMALL.align(Align::Center), t.ink);
}

fn button(g: &mut Gfx, t: &Theme, s: &Scene, r: Rect, p: Part) {
    let over = s.hover == Some(p);
    let shine = |g: &Gfx| {
        if over {
            g.fill(r, R_MEDIUM, t.hover());
        }
    };
    match p {
        Part::New => {
            g.fill(r, R_MEDIUM, t.accent().a(if over { 1.0 } else { 0.9 }));
            g.icon('\u{E710}', r, 140, t.surface);
        }
        Part::Deleted => {
            if s.deleted {
                plate::card(g, t, r, R_MEDIUM);
            }
            shine(g);
            g.icon(if s.deleted { '\u{E72B}' } else { '\u{E74D}' }, Rect::new(r.x + 8.0, r.y, 22.0, r.h), 130, t.dim);
            let text = if s.deleted { i18n::t("tools.notes.back") } else { i18n::t("tools.notes.deleted") };
            g.text(text, Rect::new(r.x + 38.0, r.y, r.w - 80.0, r.h), LABEL, t.dim);
            if !s.deleted && s.deleted_count > 0 {
                g.text(&s.deleted_count.to_string(), Rect::new(r.x + r.w - 52.0, r.y, 40.0, r.h), SMALL.align(Align::Right), t.dim);
            }
        }
        Part::Color(i) => {
            let c = Rect::new(r.x + (r.w - 16.0) / 2.0, r.y + (r.h - 16.0) / 2.0, 16.0, 16.0);
            match NOTE_COLORS.get(i.wrapping_sub(1)) {
                Some(color) => g.fill(c, 8.0, Color::hex(*color)),
                None => g.fill(c, 8.0, t.surface),
            }
            g.stroke(c, 8.0, 1.0, t.veil.a(0.25));
            if s.color == i || over {
                g.stroke(c.inset(-3.0), 11.0, 1.5, if s.color == i { t.accent() } else { t.accent().a(0.5) });
            }
        }
        Part::Desk => {
            if s.on_desk {
                g.fill(r, R_MEDIUM, t.accent().a(0.22));
            }
            shine(g);
            g.icon(if s.on_desk { '\u{E840}' } else { '\u{E718}' }, r, 145, if s.on_desk { t.accent() } else { t.ink });
        }
        Part::Boxes => {
            shine(g);
            g.icon('\u{E9D5}', r, 145, t.ink);
        }
        Part::Bell => {
            if s.due.is_some() {
                g.fill(r, R_MEDIUM, t.accent().a(0.22));
            }
            shine(g);
            g.icon('\u{EA8F}', r, 145, if s.due.is_some() { t.accent() } else { t.ink });
        }
        Part::Set => {
            let ready = matches!(s.when, Some((_, Some(_))));
            g.fill(r, R_MEDIUM, t.accent().a(if !ready { 0.35 } else if over { 1.0 } else { 0.9 }));
            g.text(i18n::t("tools.notes.set"), r, LABEL.align(Align::Center), t.surface);
        }
        Part::Delete => {
            shine(g);
            g.icon('\u{E74D}', r, 145, if over { t.late } else { t.ink });
        }
        Part::BringBack => {
            g.fill(r, R_MEDIUM, t.accent().a(if over { 1.0 } else { 0.9 }));
            g.text(i18n::t("tools.notes.bring_back"), r, LABEL.align(Align::Center), t.surface);
        }
        Part::Undo => {
            g.fill(r, R_MEDIUM, t.surface);
            plate::card(g, t, r, R_MEDIUM);
            shine(g);
            g.text(i18n::t("tools.notes.was_deleted"), Rect::new(r.x + 16.0, r.y, 130.0, r.h), LABEL, t.ink);
            g.text(i18n::t("tools.notes.bring_back"), Rect::new(r.x, r.y, r.w - 16.0, r.h), HEADING.align(Align::Right), t.accent());
        }
        Part::Find | Part::Row(_) | Part::Page | Part::When => {}
    }
}

/// Sizes of a note on the desktop.
pub mod sticky {
    pub const BAR: f32 = 32.0;
    pub const LEAST: (f32, f32) = (180.0, 130.0);
    pub const SIZE: (f32, f32) = (280.0, 260.0);
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tab {
    /// Opens it in the window with all the notes.
    Open,
    /// Keeps it above other windows.
    Top,
    /// Takes it off the desktop.
    Off,
}

pub fn tabs(size: (f32, f32)) -> [(Rect, Tab); 3] {
    [Tab::Off, Tab::Top, Tab::Open].map(|t| {
        let i = [Tab::Off, Tab::Top, Tab::Open].iter().position(|x| *x == t).unwrap_or(0);
        (Rect::new(size.0 - 6.0 - 28.0 * (i + 1) as f32, 4.0, 28.0, 26.0), t)
    })
}

pub struct Small {
    pub size: (f32, f32),
    pub hover: Option<Tab>,
    /// The mouse or the keyboard is on it: the buttons show.
    pub active: bool,
    pub writing: bool,
    pub top: bool,
    pub failed: bool,
    pub due: Option<String>,
}

pub fn draw_sticky(g: &mut Gfx, t: &Theme, s: &Small, page: &mut Page) {
    if s.active || s.failed {
        for (r, tab) in tabs(s.size) {
            if s.hover == Some(tab) {
                g.fill(r, R_SMALL, t.hover());
            }
            let icon = match tab {
                Tab::Open => '\u{E8A7}',
                Tab::Top if s.top => '\u{E840}',
                Tab::Top => '\u{E718}',
                Tab::Off => '\u{E8BB}',
            };
            g.icon(icon, r, if tab == Tab::Off { 95 } else { 115 }, if tab == Tab::Top && s.top { t.accent() } else { t.ink });
        }
    }
    let name = match s.hover {
        Some(Tab::Open) => Some(i18n::t("tools.notes.all")),
        Some(Tab::Top) => Some(i18n::t("tools.notes.keep_on_top")),
        Some(Tab::Off) => Some(i18n::t("tools.notes.off_desk")),
        None if s.failed => Some(i18n::t("tools.notes.couldnt_save")),
        None => s.due.as_deref(),
    };
    let bell = s.due.is_some() && s.hover.is_none() && !s.failed;
    if bell {
        g.icon('\u{EA8F}', Rect::new(14.0, 0.0, 16.0, sticky::BAR), 105, t.accent());
    }
    let x = if bell { 34.0 } else { 14.0 };
    if let Some(name) = name {
        g.text(name, Rect::new(x, 0.0, s.size.0 - x - 96.0, sticky::BAR), SMALL, if s.failed && s.hover.is_none() { t.late } else { t.dim });
    }
    let paper = Rect::new(14.0, sticky::BAR + 2.0, s.size.0 - 28.0, s.size.1 - sticky::BAR - 14.0);
    page.draw(g, paper, &look(t, s.writing));
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::theme::{glass, snapshot, theme};

    const TEXTS: [(&str, usize, bool); 7] = [
        ("Hafta sonu alışverişi\n\n☑ süt, yumurta, ekmek\n☐ kahve (filtre)\n☐ çöp poşeti\n\nPazardan: domates, biber, maydanoz. Fırından iki simit almayı unutma, bu satır da uzun olduğu için alta geçer.", 1, true),
        ("Araba bakımı\n14 Ocak, 10:30. Kış lastikleri bagajda.", 4, false),
        ("Doğum günü fikirleri\nkitap, kulaklık, bitki", 2, true),
        ("Toplantı notları\nBütçe onaylandı, sunum cuma gününe kaldı", 0, false),
        ("Wi-Fi misafir ağı\nmodemin altındaki etikette", 0, false),
        ("Tatil\nyer ayırt, kedi için bakıcı bul", 3, false),
        ("Okunacaklar\nSaatleri Ayarlama Enstitüsü", 0, false),
    ];

    pub fn cards(most: usize) -> Vec<Card> {
        TEXTS.iter().take(most).enumerate().map(|(i, (text, color, on_desk))| {
            let mut n = Note::default();
            (n.id, n.text, n.changed, n.color) = (i as u64 + 1, (*text).into(), 1_797_000_000 - i as i64 * 30_000, *color);
            Card { on_desk: *on_desk, bell: i == 1, ..Card::new(&n, 1_797_000_300) }
        }).collect()
    }

    fn scene<'a>(cards: &'a [Card], find: &'a Input) -> Scene<'a> {
        Scene { size: SIZE, find, finding: false, cards, top: 0.0, chosen: Some(1), deleted: false, deleted_count: 2, color: 1, on_desk: true, due: None, when: None, hover: None, undo: false, failed: false }
    }

    #[test]
    fn places_stay_inside_and_apart() {
        let (cards, find) = (cards(9), Input::default());
        for size in [LEAST, SIZE] {
            assert!(when(size).x > card(size).x && when(size).y + when(size).h < size.1);
            for (deleted, top) in [(false, 0.0), (true, 0.0), (false, 70.0)] {
                let all = parts(&Scene { size, deleted, top, ..scene(&cards, &find) });
                for (i, (r, p)) in all.iter().enumerate() {
                    assert!(r.x >= 0.0 && r.x + r.w <= size.0 && r.y >= BAR && r.y + r.h <= size.1, "{p:?}");
                    for (q, o) in &all[i + 1..] {
                        assert!(r.x + r.w <= q.x + 0.01 || q.x + q.w <= r.x + 0.01 || r.y + r.h <= q.y + 0.01 || q.y + q.h <= r.y + 0.01, "{p:?} {o:?}");
                    }
                }
            }
        }
        assert!(tabs(sticky::LEAST).iter().all(|(r, _)| r.x > 60.0 && r.y + r.h <= sticky::BAR));
    }

    #[test]
    fn text_is_readable_on_every_colour() {
        for dark in [true, false] {
            let t = theme(dark);
            for c in 0..=NOTE_COLORS.len() {
                let tint = tint(&t, c);
                let ground = t.surface.mix(Color(tint.0, tint.1, tint.2, 1.0), tint.3);
                let dim = ground.mix(Color(t.dim.0, t.dim.1, t.dim.2, 1.0), t.dim.3);
                let (ink, dim) = (t.ink.contrast(ground), dim.contrast(ground));
                assert!(ink >= 7.0 && dim >= 4.5, "{dark} {c} {ink} {dim}");
            }
        }
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn notes_screens() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED) }.unwrap();
        let cards = cards(9);
        let (none, some) = (Input::default(), Input::from("tatil"));
        let typed = Input::from("cuma 15:00");
        for dark in [true, false] {
            let end = if dark { "" } else { "-light" };
            for name in ["notes", "notes-remind", "notes-deleted", "notes-find", "notes-small", "notes-empty"] {
                let mut s = scene(&cards, &none);
                let mut page = Page::new(TEXTS[0].0);
                match name {
                    "notes-deleted" => (s.deleted, s.on_desk, s.color, s.hover) = (true, false, 0, Some(Part::BringBack)),
                    "notes-remind" => (s.when, s.due) = (Some((&typed, Some("Cum 15:00".into()))), Some("18:00".into())),
                    "notes-find" => (s.find, s.finding, s.cards, s.chosen, s.color, s.undo) = (&some, true, &cards[5..6], Some(6), 3, true),
                    "notes-small" => (s.size, s.top, s.hover) = (LEAST, 70.0, Some(Part::Desk)),
                    "notes-empty" => {
                        (s.cards, s.color, s.on_desk, s.failed) = (&[], 0, false, true);
                        page = Page::new("");
                    }
                    _ => page.select_all(),
                }
                if name == "notes-find" {
                    page = Page::new(TEXTS[5].0);
                }
                snapshot(&format!("{name}{end}"), s.size.0, s.size.1, |g| {
                    let t = theme(dark);
                    crate::tools::frame::look(g, &t, s.size, i18n::t("shell.own.notes"), true);
                    draw(g, &t, &s, &mut page);
                });
            }
            for (i, active) in [(0, true), (2, false)] {
                snapshot(&format!("sticky-{i}{end}"), sticky::SIZE.0, sticky::SIZE.1, |g| {
                    let t = theme(dark);
                    let all = Rect::new(0.0, 0.0, sticky::SIZE.0, sticky::SIZE.1);
                    g.body(all, 14.0, 0.0, glass(&t).a(1.0));
                    g.fill(all, 14.0, tint(&t, TEXTS[i].1));
                    let s = Small { size: sticky::SIZE, hover: active.then_some(Tab::Top), active, writing: active, top: active, failed: false, due: (!active).then(|| "yarın 09:00".into()) };
                    draw_sticky(g, &t, &s, &mut Page::new(TEXTS[i].0));
                });
            }
        }
    }
}
