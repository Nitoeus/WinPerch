//! Look of the conversion page: clickable places and drawing. Does not change state.

use super::convert::Convert;
use super::view::{DIGIT, GAP, KEY, KEYS_W, LINE, PAD, PAST_W, SIZE, key};
use crate::gfx::{Align, Font, Gfx, Rect};
use crate::i18n;
use crate::measure::{HEADING, R_LARGE, R_MEDIUM, SMALL, STRONG};
use crate::plate;
use crate::rates::Rates;
use crate::theme::Theme;
use crate::tools::frame::BAR;
use crate::units::{KINDS, Unit};

const CARD_H: f32 = 78.0;
const FOOT_H: f32 = 30.0;
const KEYS_Y: f32 = BAR + 2.0 * CARD_H + GAP + FOOT_H;
const KEY_H: f32 = (SIZE.1 - PAD - KEYS_Y - 3.0 * GAP) / 4.0;
const KIND_H: f32 = (SIZE.1 - PAD - BAR) / KINDS.len() as f32;
const SIGN: Font = Font::new(120, 600);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    /// Writes this sign.
    Key(char),
    Negate,
    Clear,
    Erase,
    /// The units change places.
    Turn,
    Copy,
    /// The unit of the upper or the lower side.
    Unit(usize),
    Kind(usize),
}

pub struct Scene<'a> {
    pub convert: &'a Convert,
    pub rates: Option<&'a Rates>,
    /// Why there are no rates.
    pub missing: &'a str,
    pub hover: Option<Part>,
    pub down: Option<Part>,
    pub copied: bool,
}

const KEYS: [[Part; 4]; 4] = [
    [Part::Key('7'), Part::Key('8'), Part::Key('9'), Part::Clear],
    [Part::Key('4'), Part::Key('5'), Part::Key('6'), Part::Erase],
    [Part::Key('1'), Part::Key('2'), Part::Key('3'), Part::Turn],
    [Part::Negate, Part::Key('0'), Part::Key(','), Part::Copy],
];

fn card(side: usize) -> Rect {
    Rect::new(PAD, BAR + side as f32 * (CARD_H + GAP), KEYS_W, CARD_H)
}

fn chip(side: usize) -> Rect {
    let c = card(side);
    Rect::new(c.x + 6.0, c.y + 5.0, c.w - 12.0, 27.0)
}

pub fn parts() -> Vec<(Rect, Part)> {
    let keys = KEYS.iter().enumerate().flat_map(|(j, row)| row.iter().enumerate().map(move |(i, p)| (Rect::new(PAD + i as f32 * (KEY.0 + GAP), KEYS_Y + j as f32 * (KEY_H + GAP), KEY.0, KEY_H), *p)));
    let kinds = (0..KINDS.len()).map(|i| (Rect::new(2.0 * PAD + KEYS_W, BAR + i as f32 * KIND_H, PAST_W, KIND_H - 4.0), Part::Kind(i)));
    keys.chain([(chip(0), Part::Unit(0)), (chip(1), Part::Unit(1))]).chain(kinds).collect()
}

pub fn draw(g: &mut Gfx, t: &Theme, s: &Scene) {
    let c = s.convert;
    let result = c.result(s.rates);
    for side in 0..2 {
        plate::card(g, t, card(side), R_LARGE);
    }
    for (r, part) in parts() {
        draw_part(g, t, s, r, part);
    }
    for side in 0..2 {
        let r = card(side);
        let line = Rect::new(r.x + 14.0, r.y + 32.0, r.w - 28.0, 40.0);
        if side == 0 {
            // Ends at the right until it is too long.
            let free = (line.w - 4.0 - g.width(&c.amount, LINE)).max(0.0);
            c.amount.draw(g, Rect::new(line.x + free, line.y, line.w - free, line.h), LINE, t.ink, Some(t.accent()));
        } else {
            let text = result.as_ref().map_or("", |r| &*r.0);
            // A long one is made smaller rather than cut.
            let font = [LINE, Font::new(210, 600)].into_iter().find(|f| g.width(text, *f) <= line.w).unwrap_or(Font::new(150, 600));
            g.text(text, line, font.align(Align::Right), t.accent());
        }
    }
    let foot = Rect::new(PAD + 6.0, BAR + 2.0 * CARD_H + GAP, KEYS_W - 12.0, FOOT_H);
    let missing = c.money() && s.rates.is_none();
    let one = c.one(s.rates).unwrap_or_default();
    if s.copied {
        g.text(i18n::t("tools.calculator.copied"), foot, SMALL, t.accent());
    } else {
        g.text(if missing { s.missing } else { &one }, foot, SMALL, t.dim);
    }
    if let Some(r) = s.rates.filter(|_| c.money()) {
        g.text(&i18n::tf("tools.calculator.rate", &[("date", &r.date)]), foot, SMALL.align(Align::Right), t.dim);
    }
}

fn draw_part(g: &mut Gfx, t: &Theme, s: &Scene, r: Rect, part: Part) {
    let over = s.hover == Some(part);
    match part {
        Part::Unit(side) => {
            if over {
                g.fill(r, R_MEDIUM, t.hover());
            }
            let unit: &Unit = s.convert.unit(side);
            let w = g.width(unit.name(), HEADING);
            g.text(unit.name(), Rect::new(r.x + 8.0, r.y, r.w - 70.0, r.h), HEADING, t.ink);
            g.icon('\u{E70D}', Rect::new(r.x + 12.0 + w.min(r.w - 70.0), r.y, 16.0, r.h), 90, t.dim);
            g.text(unit.sign, Rect::new(r.x, r.y, r.w - 8.0, r.h), HEADING.align(Align::Right), t.dim);
        }
        Part::Kind(i) => {
            let on = s.convert.kind == i;
            if on {
                plate::card(g, t, r, R_MEDIUM);
                g.fill(Rect::new(r.x, r.y + r.h / 2.0 - 9.0, 3.0, 18.0), 1.5, t.accent());
            } else if over {
                g.fill(r, R_MEDIUM, t.hover());
            }
            g.text(KINDS[i].usual()[1].sign, Rect::new(r.x + 8.0, r.y, 50.0, r.h), SIGN.align(Align::Center), t.accent());
            g.text(KINDS[i].name(), Rect::new(r.x + 68.0, r.y, r.w - 76.0, r.h), if on { STRONG } else { HEADING }, t.ink);
        }
        _ => {
            let sign = !matches!(part, Part::Key(_));
            let r = key(g, t, r, (over, over && s.down == Some(part)), sign, false);
            let digit = DIGIT.align(Align::Center);
            match part {
                Part::Key(',') => g.text(&s.convert.marks.decimal.to_string(), r, digit, t.ink),
                Part::Key(c) => g.text(&c.to_string(), r, digit, t.ink),
                Part::Negate => g.text("±", r, digit, t.ink),
                Part::Clear => g.text("C", r, digit, t.late),
                Part::Erase => g.icon('\u{E750}', r, 160, t.ink),
                Part::Turn => g.icon('\u{E8CB}', r, 160, t.accent()),
                _ => g.icon(if s.copied { '\u{E73E}' } else { '\u{E8C8}' }, r, 160, t.ink),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calc::COMMA;
    use crate::theme::{snapshot, theme};
    use crate::tools::calculator::view;

    #[test]
    fn places_stay_inside_and_apart() {
        let all = parts();
        for (i, (r, p)) in all.iter().enumerate() {
            assert!(r.x >= PAD && r.x + r.w <= SIZE.0 - PAD + 0.01 && r.y >= BAR && r.y + r.h <= SIZE.1 - PAD + 0.01, "{p:?}");
            let apart = |q: &Rect| r.x + r.w <= q.x + 0.01 || q.x + q.w <= r.x + 0.01 || r.y + r.h <= q.y + 0.01 || q.y + q.h <= r.y + 0.01;
            assert!(all[i + 1..].iter().all(|(q, _)| apart(q)), "{p:?}");
        }
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn convert_screens() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED) }.unwrap();
        let rates = Rates::sample();
        for dark in [true, false] {
            for (name, kind, amount) in [("calculator-money", 0, "1250,75"), ("calculator-no-rates", 0, "20"), ("calculator-area", 4, "3,5"), ("calculator-data", 7, "123456789012")] {
                let mut c = Convert::new(COMMA);
                c.kind = kind;
                amount.chars().for_each(|k| _ = c.write(k));
                let s = Scene { convert: &c, rates: (name != "calculator-no-rates").then_some(&rates), missing: i18n::t("tools.calculator.rates_none"), hover: Some(Part::Unit(0)), down: None, copied: false };
                snapshot(&format!("{name}{}", if dark { "" } else { "-light" }), SIZE.0, SIZE.1, |g| {
                    let t = theme(dark);
                    crate::tools::frame::look(g, &t, SIZE, i18n::t("shell.own.calculator"), false);
                    view::tabs(g, &t, true, None);
                    draw(g, &t, &s);
                });
            }
        }
    }
}
