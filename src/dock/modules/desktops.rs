//! Virtual desktops: dots on the dock and a panel to switch, open and close them.

use super::*;
use crate::desks::{Cmd, State};
use crate::i18n;
use crate::options::{self, Opt};
use std::sync::mpsc::Sender;

const ROW: f32 = 38.0;
const ROWS: usize = 8;

/// With more than this a number replaces the dots.
const DOTS: usize = 5;
const DOT: f32 = 6.0;
const LONG: f32 = 15.0;
const STEP: f32 = DOT + 5.0;

const GO: u8 = 0;
const CLOSE: u8 = 1;
const NEW: u8 = 2;
const VIEW: u8 = 3;

pub struct Desktops {
    wire: Sender<Cmd>,
    state: State,
    top: usize,
}

impl Desktops {
    pub fn new(w: &Wires) -> Self {
        Self { wire: w.desks.clone(), state: State::default(), top: 0 }
    }

    fn count(&self) -> usize {
        self.state.names.len()
    }

    fn list(&self) -> List {
        List::new(self.count(), ROWS, self.top)
    }

    fn title(&self, i: usize) -> String {
        match self.state.names.get(i) {
            Some(n) if !n.is_empty() => n.clone(),
            _ => i18n::tf("dock.modules.desktops.desktop_n", &[("n", &(i + 1))]),
        }
    }

    /// Width of the dots side by side.
    fn dots(&self) -> f32 {
        LONG + (self.count() - 1) as f32 * STEP
    }
}

impl Module for Desktops {
    fn name(&self) -> &'static str {
        "desktops"
    }

    fn width(&self, _: &Facts) -> Option<f32> {
        let w = if self.count() > DOTS { 40.0 } else { self.dots() + 16.0 };
        options::on(Opt::Desktops).then_some(w)
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, _: &Facts, _: bool) {
        if self.count() > DOTS {
            return g.text(&format!("{}/{}", self.state.now + 1, self.count()), r, TINY.align(Align::Center), t.ink);
        }
        let mut x = r.x + (r.w - self.dots()) / 2.0;
        for i in 0..self.count() {
            let here = i == self.state.now;
            let w = if here { LONG } else { DOT };
            g.fill(Rect::new(x, r.y + (r.h - DOT) / 2.0, w, DOT), DOT / 2.0, if here { t.accent() } else { t.veil.a(0.4) });
            x += w + STEP - DOT;
        }
    }

    fn label(&self, _: &Facts, _: f32) -> String {
        self.title(self.state.now)
    }

    fn news(&mut self, n: &News) {
        if let News::Desktops(s) = n {
            self.state = s.clone();
        }
    }

    fn opened(&mut self) {
        // The current one is in view.
        self.top = (self.state.now + 1).saturating_sub(ROWS);
    }

    fn size(&self, _: &Facts) -> (f32, f32) {
        (W, 2.0 * PAD + HEAD + self.list().shown as f32 * ROW + FOOT)
    }

    fn parts(&self, _: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let mut z = Vec::new();
        for (at, i) in self.list().rows() {
            let r = Rect::new(p.x + PAD, p.y + PAD + HEAD + at as f32 * ROW, p.w - 2.0 * PAD, ROW - 2.0);
            // Windows can only close the desktop one is on.
            if i == self.state.now && self.count() > 1 {
                z.extend([(Rect::new(r.x + r.w - 34.0, r.y, 34.0, r.h), (CLOSE, i)), (Rect { w: r.w - 36.0, ..r }, (GO, i))]);
            } else {
                z.push((r, (GO, i)));
            }
        }
        z.extend([(foot(p, 0, 2), (NEW, 0)), (foot(p, 1, 2), (VIEW, 0))]);
        z
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, _: &Facts, p: Rect, parts: &[(Rect, Hit)], hover: Option<Hit>) {
        head(g, t, p, i18n::t("dock.modules.desktops.desktops"));
        let list = self.list();
        list.mark(g, t, p, p.y + PAD + HEAD, list.shown as f32 * ROW);
        for (r, hit) in parts {
            let (r, over) = (*r, hover == Some(*hit));
            match *hit {
                (GO, i) => {
                    let here = i == self.state.now;
                    if here {
                        plate::chosen(g, t, r, R_MEDIUM);
                    }
                    lit(g, t, r, R_MEDIUM, over && !here);
                    g.text(&format!("{}", i + 1), Rect::new(r.x + 8.0, r.y, 22.0, r.h), TINY.align(Align::Center), if here { t.accent() } else { t.dim });
                    g.text(&self.title(i), Rect::new(r.x + 38.0, r.y, r.w - 46.0, r.h), if here { NAME } else { BODY }, t.ink);
                }
                (CLOSE, _) => {
                    lit(g, t, r, R_MEDIUM, over);
                    g.icon('\u{E711}', r, 100, if over { t.ink } else { t.dim });
                }
                (NEW, _) => plate::button(g, t, r, i18n::t("dock.modules.desktops.new_desktop"), over),
                _ => plate::button(g, t, r, i18n::t("dock.modules.desktops.task_view"), over),
            }
        }
    }

    fn tip(&self, hit: Hit) -> Option<String> {
        (hit.0 == CLOSE).then(|| i18n::t("dock.modules.desktops.close_its_windows_move").into())
    }

    fn press(&mut self, (what, i): Hit, right: bool, _: &Facts) -> After {
        let cmd = match what {
            _ if right => return After::Stay,
            GO if i == self.state.now => return After::Close,
            GO => Cmd::Go(i),
            CLOSE => Cmd::Close,
            NEW => Cmd::New,
            _ => Cmd::View,
        };
        let _ = self.wire.send(cmd);
        // The list stays open while closing several in a row.
        if what == CLOSE { After::Stay } else { After::Close }
    }

    fn scroll(&mut self, by: i64, _: Option<Hit>, _: &Facts) -> bool {
        let top = self.list().scroll(by);
        self.top = top.unwrap_or(self.top);
        top.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::facts;
    use super::*;

    fn with(n: usize, now: usize) -> (Desktops, std::sync::mpsc::Receiver<Cmd>) {
        let (wire, rx) = std::sync::mpsc::channel();
        (Desktops { wire, state: State { names: vec![String::new(); n], now }, top: 0 }, rx)
    }

    #[test]
    fn only_the_current_one_of_several_can_be_closed() {
        let f = facts(true);
        let closes = |n, now| {
            let (d, _) = with(n, now);
            d.parts(&f, Rect::new(0.0, 0.0, 280.0, 500.0)).into_iter().filter(|(_, h)| h.0 == CLOSE).map(|(_, h)| h.1).collect::<Vec<_>>()
        };
        assert_eq!((closes(1, 0), closes(3, 1)), (vec![], vec![1]));
    }

    #[test]
    fn presses_reach_the_service() {
        let f = facts(true);
        let (mut d, rx) = with(3, 1);
        for hit in [(GO, 2), (GO, 1), (CLOSE, 1), (NEW, 0), (VIEW, 0)] {
            d.press(hit, false, &f);
        }
        d.press((GO, 0), true, &f);
        assert_eq!(rx.try_iter().collect::<Vec<_>>(), [Cmd::Go(2), Cmd::Close, Cmd::New, Cmd::View]);
    }

    #[test]
    fn a_long_list_opens_at_the_current_one() {
        let (mut d, _) = with(12, 11);
        d.opened();
        assert!(d.list().rows().any(|(_, i)| i == 11));
        assert_eq!(d.width(&facts(true)), Some(40.0));
    }
}
