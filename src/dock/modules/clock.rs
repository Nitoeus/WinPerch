//! Clock and calendar.

use super::*;
use crate::i18n;
use crate::sys;
use crate::theme::DAY;

const DAY_H: f32 = 30.0;

/// Changes the month: 0 back to today, 1 back, 2 forward.
const TURN: u8 = 0;

/// First day of the month shown in the panel, since 1970.
pub struct Clock(i64);

impl Default for Clock {
    fn default() -> Self {
        Self(this_month())
    }
}

/// First day of the current month.
fn this_month() -> i64 {
    let today = sys::now().div_euclid(DAY);
    today - sys::split_day(today).2 + 1
}

fn month_after(month: i64, by: i64) -> i64 {
    let (y, m, _) = sys::split_day(month);
    let n = y * 12 + m - 1 + by;
    sys::days(n.div_euclid(12), n.rem_euclid(12) + 1, 1)
}

impl Module for Clock {
    fn name(&self) -> &'static str {
        "clock"
    }

    fn width(&self, _: &Facts) -> Option<f32> {
        Some(74.0)
    }

    fn plate(&self) -> f32 {
        40.0
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, _: &Facts, _: bool) {
        let mid = r.y + r.h / 2.0;
        g.text(&sys::clock(), Rect::new(r.x, mid - 16.0, r.w, 16.0), CAPTION.align(Align::Center), t.ink);
        g.text(&sys::short_date(), Rect::new(r.x, mid, r.w, 16.0), SMALL.align(Align::Center), t.dim);
    }

    fn label(&self, _: &Facts, _: f32) -> String {
        i18n::t("dock.modules.clock.calendar").into()
    }

    fn opened(&mut self) {
        self.0 = this_month();
    }

    fn size(&self, _: &Facts) -> (f32, f32) {
        (W, 2.0 * PAD + 58.0 + 34.0 + 20.0 + 6.0 * DAY_H)
    }

    fn parts(&self, _: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let (x, y) = (p.x + PAD, p.y + PAD + 58.0);
        vec![(Rect::new(x, y, INNER - 68.0, 30.0), (TURN, 0)), (Rect::new(x + INNER - 64.0, y, 30.0, 30.0), (TURN, 1)), (Rect::new(x + INNER - 32.0, y, 30.0, 30.0), (TURN, 2))]
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, _: &Facts, p: Rect, parts: &[(Rect, Hit)], hover: Option<Hit>) {
        let (x, y) = (p.x + PAD, p.y + PAD);
        let today = sys::now().div_euclid(DAY);
        let (year, month, day) = sys::split_day(today);
        g.text(&sys::clock(), Rect::new(x, y, INNER, 32.0), Font::new(280, 600), t.ink);
        g.text(&format!("{day} {} {year}, {}", sys::month_name(month), sys::weekday_name(sys::weekday(today))), Rect::new(x, y + 32.0, INNER, 18.0), BODY, t.dim);
        let (year, shown, _) = sys::split_day(self.0);
        for (r, hit) in parts {
            let over = hover == Some(*hit);
            if hit.1 == 0 {
                g.text(&format!("{} {year}", sys::month_name(shown)), *r, NAME, if over { t.accent() } else { t.ink });
            } else {
                lit(g, t, *r, 8.0, over);
                g.icon(if hit.1 == 1 { '\u{E76B}' } else { '\u{E76C}' }, *r, 110, t.ink);
            }
        }
        let w = INNER / 7.0;
        let from = self.0 - (sys::weekday(self.0) - sys::first_weekday()).rem_euclid(7);
        for i in 0..42 {
            let (cx, at) = (x + (i % 7) as f32 * w, from + i);
            if i < 7 {
                g.text(sys::weekday_name(sys::weekday(at)), Rect::new(cx, y + 92.0, w, 18.0), TINY.align(Align::Center), t.dim);
            }
            let cell = Rect::new(cx, y + 112.0 + (i / 7) as f32 * DAY_H, w, DAY_H);
            let (_, m, d) = sys::split_day(at);
            if at == today {
                g.fill(Rect::new(cx + w / 2.0 - 13.0, cell.y + 2.0, 26.0, 26.0), 13.0, t.accent());
            }
            let ink = if at == today { t.surface } else if m == shown { t.ink } else { t.dim.a(0.4) };
            g.text(&d.to_string(), cell, SMALL.align(Align::Center), ink);
        }
    }

    fn press(&mut self, (_, i): Hit, right: bool, _: &Facts) -> After {
        match i {
            _ if right => {}
            0 => self.0 = this_month(),
            i => self.0 = month_after(self.0, i as i64 * 2 - 3),
        }
        After::Stay
    }

    fn scroll(&mut self, by: i64, _: Option<Hit>, _: &Facts) -> bool {
        self.0 = month_after(self.0, by);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn months_turn_over_the_year() {
        let january = sys::days(2027, 1, 1);
        assert_eq!((month_after(january, -1), month_after(january, 12)), (sys::days(2026, 12, 1), sys::days(2028, 1, 1)));
    }
}
