//! Look of the screenshot program: sizes, clickable places, drawing. Does not change state.

use super::recent::Look;
use crate::gfx::{Align, Color, Font, Gfx, Rect};
use crate::i18n;
use crate::measure::{BODY, NAME, R_LARGE, R_MEDIUM, SMALL, STRONG};
use crate::plate;
use crate::shot::What;
use crate::theme::Theme;
use crate::tools::frame::BAR;
use crate::tools::parts::{LABEL, pill};

pub const SIZE: (f32, f32) = (760.0, 588.0);
const PAD: f32 = 16.0;
const INNER: f32 = SIZE.0 - 2.0 * PAD;
const GAP: f32 = 8.0;
/// Pictures listed at the bottom.
pub const RECENT: usize = 6;
/// Seconds to wait before a picture is taken.
pub const DELAYS: [u32; 4] = [0, 3, 5, 10];

const STAGE: Rect = Rect::new(PAD, BAR + 126.0, INNER, 266.0);
/// The same without pictures below it.
const WHOLE: Rect = Rect::new(STAGE.x, STAGE.y, STAGE.w, SIZE.1 - PAD - STAGE.y);
const ACTS: [(Part, char, &str); 4] =
    [(Part::Edit, '\u{E70F}', "perch.pages.shot.edit"), (Part::Copy, '\u{E8C8}', "tools.paint.copy"), (Part::Text, '\u{E8D2}', "perch.pages.shot.copy_text"), (Part::Folder, '\u{E838}', "perch.pages.shot.folder")];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    Shoot(What),
    Color,
    /// Index in `DELAYS`.
    Delay(usize),
    /// Gives up the picture that is waited for.
    Cancel,
    Edit,
    Copy,
    Text,
    Folder,
    /// One of the listed pictures.
    Pick(usize),
}

pub struct Scene<'a> {
    /// How many displays there are.
    pub screens: usize,
    pub delay: usize,
    /// Seconds left until the picture is taken.
    pub count: Option<u32>,
    pub recent: Vec<&'a Look>,
    pub picked: usize,
    pub hover: Option<Part>,
    /// Print Screen opens this.
    pub keys: bool,
    pub note: Option<&'a str>,
}

struct Button {
    act: Part,
    icon: char,
    name: String,
}

/// What a picture can be taken of; with several displays each has a button of its own.
fn shoots(screens: usize) -> Vec<Button> {
    let button = |act, icon, name: &str| Button { act, icon, name: name.into() };
    let mut all = vec![button(Part::Shoot(What::Area), '\u{E7A8}', i18n::t("perch.pages.shot.area_or_window"))];
    if screens < 2 {
        all.push(button(Part::Shoot(What::Screen(0)), '\u{E7F4}', i18n::t("perch.pages.shot.full_screen")));
    } else {
        all.extend((0..screens).map(|i| button(Part::Shoot(What::Screen(i)), '\u{E7F4}', &i18n::tf("perch.pages.shot.screen_n", &[("n", &(i + 1))]))));
        all.push(button(Part::Shoot(What::All), '\u{E7C4}', i18n::t("perch.pages.shot.all_screens")));
    }
    all.push(button(Part::Color, '\u{EF3C}', i18n::t("perch.pages.shot.pick_colour")));
    all
}

/// The `i`th of `n` equal places side by side.
fn beside(row: Rect, i: usize, n: usize) -> Rect {
    let w = (row.w - GAP * (n as f32 - 1.0)) / n as f32;
    Rect::new(row.x + i as f32 * (w + GAP), row.y, w, row.h)
}

fn shoot_at(i: usize, n: usize) -> Rect {
    beside(Rect::new(PAD, BAR + 4.0, INNER, 72.0), i, n)
}

fn delay_at(i: usize) -> Rect {
    Rect::new(PAD + 84.0 + i as f32 * 62.0, BAR + 86.0, 58.0, 30.0)
}

fn act_at(i: usize) -> Rect {
    beside(Rect::new(PAD, STAGE.y + STAGE.h + GAP, INNER, 36.0), i, ACTS.len())
}

fn recent_at(i: usize) -> Rect {
    beside(Rect::new(PAD, STAGE.y + STAGE.h + 2.0 * GAP + 40.0, INNER, 80.0), i, RECENT)
}

fn cancel_at() -> Rect {
    Rect::new(WHOLE.x + (WHOLE.w - 140.0) / 2.0, WHOLE.y + 254.0, 140.0, 38.0)
}

/// While a picture is waited for it can only be given up.
pub fn parts(screens: usize, recent: usize, counting: bool) -> Vec<(Rect, Part)> {
    if counting {
        return vec![(cancel_at(), Part::Cancel)];
    }
    let buttons = shoots(screens);
    let n = buttons.len();
    let mut all: Vec<_> = buttons.into_iter().enumerate().map(|(i, b)| (shoot_at(i, n), b.act)).collect();
    all.extend((0..DELAYS.len()).map(|i| (delay_at(i), Part::Delay(i))));
    if recent > 0 {
        all.extend(ACTS.iter().enumerate().map(|(i, a)| (act_at(i), a.0)));
        all.extend((0..recent).map(|i| (recent_at(i), Part::Pick(i))));
    }
    all
}

/// The largest place in `room` for something of this shape; never enlarged.
fn fitted((w, h): (u32, u32), room: Rect) -> Rect {
    let (w, h) = (w as f32, h as f32);
    let k = (room.w / w).min(room.h / h).min(1.0);
    Rect::new(room.x + (room.w - w * k) / 2.0, room.y + (room.h - h * k) / 2.0, w * k, h * k)
}

pub fn draw(g: &mut Gfx, t: &Theme, s: &Scene) {
    let buttons = shoots(s.screens);
    let n = buttons.len();
    for (i, b) in buttons.iter().enumerate() {
        shoot(g, t, shoot_at(i, n), b, s.hover == Some(b.act), s.count.is_none());
    }
    delays(g, t, s);
    let lists = s.count.is_none() && !s.recent.is_empty();
    plate::card(g, t, if lists { STAGE } else { WHOLE }, R_LARGE);
    match (s.count, s.recent.get(s.picked)) {
        (Some(left), _) => counting(g, t, s, left),
        (None, Some(look)) => {
            picture(g, t, look, STAGE.inset(10.0), 240);
            acts(g, t, s);
        }
        (None, None) => nothing(g, t),
    }
    if lists {
        for (i, look) in s.recent.iter().enumerate() {
            let r = recent_at(i);
            plate::card(g, t, r, R_MEDIUM);
            plate::hover(g, t, r, R_MEDIUM, s.hover == Some(Part::Pick(i)));
            picture(g, t, look, r.inset(7.0), 160);
            if i == s.picked {
                g.stroke(r.inset(1.0), R_MEDIUM - 1.0, 2.0, t.accent());
            }
        }
    }
    if let Some(note) = s.note {
        pill(g, t, note, (STAGE.x + STAGE.w / 2.0, STAGE.y + STAGE.h - 40.0), STAGE, LABEL);
    }
}

/// Looks like the same button on the perch. `ready`: it can be pressed now.
fn shoot(g: &mut Gfx, t: &Theme, r: Rect, b: &Button, over: bool, ready: bool) {
    plate::card(g, t, r, R_LARGE);
    plate::hover(g, t, r, R_LARGE, over);
    let faint = |c: Color| if ready { c } else { c.a(0.45) };
    let top = r.y + (r.h - 46.0) / 2.0;
    g.icon(b.icon, Rect::new(r.x, top, r.w, 22.0), 170, faint(t.accent()));
    g.text(&b.name, Rect::new(r.x + 2.0, top + 27.0, r.w - 4.0, 18.0), NAME.align(Align::Center), faint(t.ink));
}

fn delays(g: &mut Gfx, t: &Theme, s: &Scene) {
    let line = Rect::new(PAD + 2.0, BAR + 86.0, 80.0, 30.0);
    g.text(i18n::t("tools.snip.delay"), line, SMALL, t.dim);
    for (i, secs) in DELAYS.into_iter().enumerate() {
        let name = if secs == 0 { i18n::t("perch.pages.settings.none").into() } else { i18n::tf("tools.snip.seconds", &[("n", &secs)]) };
        plate::choice(g, t, delay_at(i), &name, i == s.delay, s.hover == Some(Part::Delay(i)));
    }
    if s.keys {
        let x = delay_at(DELAYS.len()).x + 10.0;
        g.text("Print Screen  ·  Win + Shift + S", Rect::new(x, line.y, PAD + INNER - x - 2.0, line.h), SMALL.align(Align::Right), t.dim);
    }
}

fn picture(g: &mut Gfx, t: &Theme, look: &Look, room: Rect, icon: u32) {
    match look {
        Look::Ready(p) => g.image(p, fitted((p.w, p.h), room), 4.0),
        Look::Reading => {}
        Look::Failed => g.icon('\u{E783}', room, icon, t.dim),
    }
}

fn acts(g: &mut Gfx, t: &Theme, s: &Scene) {
    for (i, (part, icon, name)) in ACTS.into_iter().enumerate() {
        let r = act_at(i);
        plate::button(g, t, r, "", s.hover == Some(part));
        // Icon and name stand in the middle together.
        let name = i18n::t(name);
        let wide = g.width(name, SMALL) + 2.0;
        let x = r.x + (r.w - wide - 24.0) / 2.0;
        g.icon(icon, Rect::new(x, r.y, 18.0, r.h), 140, t.ink);
        g.text(name, Rect::new(x + 24.0, r.y, wide, r.h), SMALL, t.ink);
    }
}

fn counting(g: &mut Gfx, t: &Theme, s: &Scene, left: u32) {
    let line = |y: f32, h: f32| Rect::new(STAGE.x, STAGE.y + y, STAGE.w, h);
    g.text(&left.to_string(), line(92.0, 96.0), Font::new(720, 600).align(Align::Center), t.accent());
    g.text(i18n::t("tools.snip.get_ready"), line(196.0, 26.0), BODY.align(Align::Center), t.dim);
    let r = cancel_at();
    plate::button(g, t, r, i18n::t("tools.paint.cancel"), s.hover == Some(Part::Cancel));
}

fn nothing(g: &mut Gfx, t: &Theme) {
    let line = |y: f32, h: f32| Rect::new(STAGE.x, STAGE.y + y, STAGE.w, h);
    g.icon('\u{E722}', line(130.0, 40.0), 300, t.dim);
    g.text(i18n::t("perch.pages.shot.your_last_picture_shows"), line(186.0, 22.0), STRONG.align(Align::Center), t.ink);
    g.text(i18n::t("perch.pages.shot.it_goes_to_the"), line(210.0, 20.0), SMALL.align(Align::Center), t.dim);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::image::Pixels;
    use crate::theme::{snapshot, theme};
    use crate::tools::frame;

    #[test]
    fn places_stand_apart_inside_the_window() {
        for screens in 0..=4 {
            let all = parts(screens, RECENT, false);
            for (i, (r, p)) in all.iter().enumerate() {
                assert!(r.x >= PAD - 0.01 && r.x + r.w <= SIZE.0 - PAD + 0.01 && r.y >= BAR && r.y + r.h <= SIZE.1 - 8.0, "{p:?}");
                for (q, other) in &all[i + 1..] {
                    assert!(r.x + r.w <= q.x + 0.01 || q.x + q.w <= r.x + 0.01 || r.y + r.h <= q.y + 0.01 || q.y + q.h <= r.y + 0.01, "{p:?} {other:?}");
                }
            }
        }
        assert_eq!(parts(2, 3, true).len(), 1);
        // Nothing to edit or copy yet.
        assert!(!parts(1, 0, false).iter().any(|p| p.1 == Part::Copy));
    }

    /// A made-up window with some lines in it.
    fn page(w: u32, h: u32, ground: [u8; 3]) -> Look {
        let px = (0..w * h).flat_map(|i| {
            let (x, y) = (i % w, i / w);
            let line = y > h / 6 && y % 36 < 12 && x > w / 14 && x < w * (5 + (y / 36) % 4) / 10;
            let c = if y < h / 10 { ground } else if line { [150, 150, 158] } else { [246, 246, 248] };
            [c[0], c[1], c[2], 255]
        });
        Look::Ready(Pixels::new(w, h, px.collect()))
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn snip_screens() {
        let all = [page(690, 388, [212, 120, 50]), page(420, 390, [90, 160, 60]), page(693, 390, [70, 90, 214]), page(900, 200, [150, 60, 150]), page(300, 390, [60, 60, 70]), Look::Failed];
        for dark in [false, true] {
            let theme = theme(dark);
            for (name, screens, count, recent) in [("main", 1, None, 6), ("two", 2, None, 4), ("count", 1, Some(3), 6), ("empty", 1, None, 0)] {
                let delay = if count.is_some() { 1 } else { 0 };
                let hover = Some(if count.is_some() { Part::Cancel } else { Part::Edit });
                let s = Scene { screens, delay, count, recent: all.iter().take(recent).collect(), picked: 0, hover, keys: true, note: None };
                snapshot(&format!("snip-{name}-{}", if dark { "dark" } else { "light" }), SIZE.0, SIZE.1, |g| {
                    frame::look(g, &theme, SIZE, crate::own::Own::Snip.name(), false);
                    draw(g, &theme, &s);
                });
            }
        }
    }
}
