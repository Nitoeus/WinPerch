//! Look of the calculator: sizes, clickable places, drawing. Does not change state.

use super::convert_view;
use super::sum::Sum;
use crate::gfx::{Align, Color, Font, Gfx, Rect};
use crate::i18n;
use crate::measure::{HEADING, R_LARGE, R_MEDIUM, SMALL, STRONG, TINY};
use crate::plate;
use crate::theme::Theme;
use crate::tools::frame::BAR;
use crate::tools::parts::LABEL;

pub const PAD: f32 = 14.0;
pub const GAP: f32 = 6.0;
pub const KEY: (f32, f32) = (70.0, 50.0);
pub const KEYS_W: f32 = 4.0 * KEY.0 + 3.0 * GAP;
const SHOWN: f32 = 92.0;
pub const PAST_W: f32 = 236.0;
const PAST_ROW: f32 = 48.0;
const PAST_TOP: f32 = BAR + 32.0;
pub const SIZE: (f32, f32) = (3.0 * PAD + KEYS_W + PAST_W, BAR + SHOWN + 2.0 * PAD + 6.0 * KEY.1 + 5.0 * GAP);
/// Earlier sums in view at once.
pub const PAST_SHOWN: usize = ((SIZE.1 - PAD - PAST_TOP) / PAST_ROW) as usize;

pub const LINE: Font = Font::new(280, 600);
pub const DIGIT: Font = Font::new(170, 500);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    /// Writes this sign.
    Key(char),
    /// Writes the square sign, `^2`.
    Square,
    Clear,
    Erase,
    Equals,
    Line,
    Copy,
    /// An earlier sum, by its place in the list.
    Past(usize),
    Forget,
    /// The page of sums, or that of conversions.
    Tab(bool),
    /// On the page of conversions.
    Convert(convert_view::Part),
}

pub struct Scene<'a> {
    pub sum: &'a Sum,
    pub hover: Option<Part>,
    pub down: Option<Part>,
    /// First earlier sum in view.
    pub top: usize,
    pub copied: bool,
}

/// `,` stands for whichever decimal mark is in use.
const KEYS: [[Part; 4]; 6] = [
    [Part::Clear, Part::Key('('), Part::Key(')'), Part::Erase],
    [Part::Key('√'), Part::Key('^'), Part::Key('%'), Part::Key('÷')],
    [Part::Key('7'), Part::Key('8'), Part::Key('9'), Part::Key('×')],
    [Part::Key('4'), Part::Key('5'), Part::Key('6'), Part::Key('\u{2212}')],
    [Part::Key('1'), Part::Key('2'), Part::Key('3'), Part::Key('+')],
    [Part::Square, Part::Key('0'), Part::Key(','), Part::Equals],
];

/// The two pages, in the title row.
pub fn tab(convert: bool) -> Rect {
    Rect::new(PAD + KEYS_W - if convert { 80.0 } else { 160.0 }, 7.0, 80.0, 30.0)
}

pub fn tabs(g: &mut Gfx, t: &Theme, convert: bool, hover: Option<Part>) {
    let (a, b) = (tab(false), tab(true));
    plate::card(g, t, Rect::new(a.x, a.y, a.w + b.w, a.h), R_MEDIUM);
    for (to, r, name) in [(false, a, i18n::t("tools.calculator.sum")), (true, b, i18n::t("tools.calculator.convert"))] {
        if to == convert {
            g.fill(r, R_MEDIUM, t.accent());
        } else if hover == Some(Part::Tab(to)) {
            g.fill(r, R_MEDIUM, t.hover());
        }
        g.text(name, r, LABEL.align(Align::Center), if to == convert { t.surface } else { t.ink });
    }
}

/// The typed line; the button that copies stands at its left.
pub fn line() -> Rect {
    Rect::new(PAD + 48.0, BAR + 36.0, KEYS_W - 62.0, 46.0)
}

pub fn parts(past: usize, top: usize) -> Vec<(Rect, Part)> {
    let y = BAR + SHOWN + PAD;
    let keys = KEYS.iter().enumerate().flat_map(|(j, row)| row.iter().enumerate().map(move |(i, p)| (Rect::new(PAD + i as f32 * (KEY.0 + GAP), y + j as f32 * (KEY.1 + GAP), KEY.0, KEY.1), *p)));
    let mut all: Vec<_> = keys.collect();
    all.push((Rect::new(PAD + 8.0, BAR + 43.0, 32.0, 32.0), Part::Copy));
    all.push((line(), Part::Line));
    let x = 2.0 * PAD + KEYS_W;
    all.extend((top..past.min(top + PAST_SHOWN)).map(|i| (Rect::new(x, PAST_TOP + (i - top) as f32 * PAST_ROW, PAST_W, PAST_ROW - 4.0), Part::Past(i))));
    if past > 0 {
        all.push((Rect::new(x + PAST_W - 64.0, BAR + 2.0, 64.0, 26.0), Part::Forget));
    }
    all
}

/// Where the text of the line begins: it ends at the right until it is too long.
pub fn start(g: &mut Gfx, text: &str) -> Rect {
    let r = line();
    let free = (r.w - 4.0 - g.width(text, LINE)).max(0.0);
    Rect::new(r.x + free, r.y, r.w - free, r.h)
}

pub fn draw(g: &mut Gfx, t: &Theme, s: &Scene) {
    let sum = s.sum;
    plate::card(g, t, Rect::new(PAD, BAR, KEYS_W, SHOWN), R_LARGE);
    let above = match (sum.fresh, sum.failed) {
        _ if s.copied => (i18n::t("tools.calculator.copied").to_string(), t.accent()),
        (_, true) => (i18n::t("tools.calculator.no_result").to_string(), t.late),
        (true, _) => (format!("{} =", sum.shown.0), t.dim),
        _ => (sum.result().map_or(String::new(), |a| format!("= {}", a.shown)), t.dim),
    };
    g.text(&above.0, Rect::new(PAD + 14.0, BAR + 10.0, KEYS_W - 28.0, 22.0), HEADING.align(Align::Right), above.1);
    if sum.fresh {
        let at = start(g, &sum.shown.1);
        g.text(&sum.shown.1, at, LINE, t.ink);
    } else {
        let at = start(g, &sum.input);
        sum.input.draw(g, at, LINE, t.ink, Some(t.accent()));
    }
    for (r, part) in parts(sum.past.len(), s.top) {
        draw_part(g, t, s, r, part);
    }
    let x = 2.0 * PAD + KEYS_W;
    g.text(i18n::t("tools.calculator.history"), Rect::new(x + 10.0, BAR, PAST_W, 30.0), HEADING, t.ink);
    if sum.past.is_empty() {
        g.text(i18n::t("tools.calculator.nothing_yet"), Rect::new(x + 10.0, PAST_TOP, PAST_W - 20.0, 24.0), SMALL, t.dim);
    }
}

/// Body of a key. The pair: the mouse is over it, and holds it down. Tells where to write on it.
pub fn key(g: &mut Gfx, t: &Theme, r: Rect, (over, pressed): (bool, bool), sign: bool, main: bool) -> Rect {
    let r = if pressed { r.inset(1.5) } else { r };
    plate::filled(g, t, r, R_MEDIUM, main.then(|| t.accent()));
    if sign {
        g.fill(r, R_MEDIUM, t.veil.a(0.045));
    }
    if over {
        g.fill(r, R_MEDIUM, if main { Color(1.0, 1.0, 1.0, 0.12) } else { t.hover() });
    }
    r
}

fn draw_part(g: &mut Gfx, t: &Theme, s: &Scene, r: Rect, part: Part) {
    let over = s.hover == Some(part);
    let pressed = over && s.down == Some(part);
    match part {
        Part::Line => {}
        Part::Copy => {
            if over {
                g.fill(r, R_MEDIUM, t.hover());
            }
            g.icon(if s.copied { '\u{E73E}' } else { '\u{E8C8}' }, r, 140, if s.sum.input.is_empty() { t.dim.a(0.4) } else { t.dim });
        }
        Part::Forget => g.text(i18n::t("tools.calculator.forget"), r, TINY.align(Align::Center), if over { t.accent() } else { t.dim }),
        Part::Past(i) => {
            let a = &s.sum.past[i];
            if over {
                g.fill(r, R_MEDIUM, t.hover());
            }
            g.text(&a.sum, Rect::new(r.x + 10.0, r.y + 4.0, r.w - 20.0, 16.0), SMALL.align(Align::Right), t.dim);
            g.text(&a.shown, Rect::new(r.x + 10.0, r.y + 21.0, r.w - 20.0, 20.0), STRONG.align(Align::Right), t.ink);
        }
        _ => {
            let sign = matches!(part, Part::Key(c) if !c.is_ascii_digit() && c != ',') || matches!(part, Part::Clear | Part::Erase | Part::Square);
            let r = key(g, t, r, (over, pressed), sign, part == Part::Equals);
            let ink = match part {
                Part::Equals => t.surface,
                Part::Key('+' | '\u{2212}' | '×' | '÷') => t.accent(),
                Part::Clear => t.late,
                _ => t.ink,
            };
            match part {
                Part::Erase => g.icon('\u{E750}', r, 160, ink),
                Part::Key('^') => g.text("xʸ", r, DIGIT.align(Align::Center), ink),
                Part::Square => g.text("x²", r, DIGIT.align(Align::Center), ink),
                Part::Clear => g.text("C", r, DIGIT.align(Align::Center), ink),
                Part::Equals => g.text("=", r, DIGIT.align(Align::Center), ink),
                Part::Key(',') => g.text(&s.sum.marks.decimal.to_string(), r, DIGIT.align(Align::Center), ink),
                Part::Key(c) => g.text(&c.to_string(), r, DIGIT.align(Align::Center), ink),
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::calc::COMMA;
    use crate::theme::{snapshot, theme};

    #[test]
    fn places_stay_inside_and_apart() {
        for (past, top) in [(0, 0), (3, 0), (50, 0), (50, 50 - PAST_SHOWN)] {
            let all = parts(past, top);
            for (i, (r, p)) in all.iter().enumerate() {
                assert!(r.x >= PAD && r.x + r.w <= SIZE.0 - PAD + 0.01 && r.y >= BAR && r.y + r.h <= SIZE.1 - PAD + 0.01, "{p:?}");
                let apart = |q: &Rect| r.x + r.w <= q.x + 0.01 || q.x + q.w <= r.x + 0.01 || r.y + r.h <= q.y + 0.01 || q.y + q.h <= r.y + 0.01;
                assert!(all[i + 1..].iter().all(|(q, _)| apart(q)), "{p:?}");
            }
        }
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn calculator_screens() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED) }.unwrap();
        for dark in [true, false] {
            for (name, text) in [("calculator", "1250*8=200+15%=(3,5+2)/4=1/3=√(9+16)*2=1250,5*3+7"), ("calculator-result", "12500*80,5="), ("calculator-empty", ""), ("calculator-error", "5/0="), ("calculator-long", "123456789*987654321+123456789")] {
                let mut sum = Sum::new(COMMA);
                for c in text.chars() {
                    match c {
                        '=' => sum.finish(),
                        _ => _ = sum.write(c),
                    }
                }
                let scene = Scene { sum: &sum, hover: Some(Part::Key('8')), down: None, top: 0, copied: false };
                snapshot(&format!("{name}{}", if dark { "" } else { "-light" }), SIZE.0, SIZE.1, |g| {
                    let t = theme(dark);
                    crate::tools::frame::look(g, &t, SIZE, i18n::t("shell.own.calculator"), false);
                    tabs(g, &t, false, None);
                    draw(g, &t, &scene);
                });
            }
        }
    }
}
