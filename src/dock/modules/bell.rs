//! Notifications: bell with counter and Windows notifications. Content is kept in memory only while the panel
//! is open.

use super::*;
use crate::badges;
use crate::notes::{self, Cmd, State};
use crate::i18n;
use crate::sys;
use std::sync::mpsc::Sender;

pub const NAME_OF: &str = "bell";

const NOTE: f32 = 66.0;
const NOTES: usize = 5;
const EMPTY: f32 = 76.0;

const OPEN: u8 = 0;
pub const DROP: u8 = 1;
const CLEAR: u8 = 2;
const SETTINGS: u8 = 3;

pub struct Bell {
    notes: Sender<Cmd>,
    badges: Sender<badges::Cmd>,
    open: bool,
    state: State,
    top: usize,
}

impl Bell {
    pub fn new(w: &Wires) -> Self {
        Self { notes: w.notes.clone(), badges: w.badges.clone(), open: false, state: State::default(), top: 0 }
    }

    fn list(&self) -> List {
        List::new(self.state.all.len(), NOTES, self.top)
    }

    fn note(&self, g: &mut Gfx, t: &Theme, r: Rect, i: usize, hover: Option<Hit>) {
        let n = &self.state.all[i];
        let inside = matches!(hover, Some((OPEN | DROP, at)) if at == i);
        plate::card(g, t, r, R_MEDIUM);
        lit(g, t, r, R_MEDIUM, inside);
        let icon = Rect::new(r.x + 10.0, r.y + 10.0, 20.0, 20.0);
        match &n.icon {
            Some(p) => g.image(p, icon, 0.0),
            None => g.icon('\u{EA8F}', icon, 140, t.dim),
        }
        let line = |y: f32, h: f32| Rect::new(r.x + 40.0, r.y + y, r.w - 52.0, h);
        g.text(&n.name, Rect { w: r.w - 130.0, ..line(5.0, 16.0) }, TINY, t.dim);
        if !inside {
            g.text(&notes::ago(n.at, sys::now()), line(5.0, 16.0), TINY.align(Align::Right), t.dim);
        }
        g.text(&n.title, if n.text.is_empty() { line(22.0, 32.0) } else { line(21.0, 18.0) }, NAME, t.ink);
        g.text(&n.text, line(38.0, 18.0), SMALL, t.dim);
    }
}

impl Module for Bell {
    fn name(&self) -> &'static str {
        NAME_OF
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, f: &Facts, _: bool) {
        g.icon('\u{EA8F}', r, 150, t.ink);
        if let Some(n) = badges::label(f.counts.get(badges::BELL).copied().unwrap_or(0)) {
            red_label(g, &n, r, r.x + r.w / 2.0 + 1.0, r.y + r.h / 2.0 - 15.0);
        }
    }

    fn label(&self, _: &Facts, _: f32) -> String {
        i18n::t("dock.modules.bell.notifications").into()
    }

    fn news(&mut self, n: &News) {
        match n {
            // When the service stops it sends an empty list; what is at hand stays until the panel fades.
            News::Notes(s) if s.ready || !self.open => self.state = s.clone(),
            _ => {}
        }
    }

    fn serve(&self, on: bool) {
        let _ = self.notes.send(Cmd::Show(on));
    }

    fn opened(&mut self) {
        (self.open, self.top) = (true, 0);
        let _ = self.badges.send(badges::Cmd::Bell);
    }

    fn closed(&mut self) {
        (self.open, self.state) = (false, State::default());
        // Those arriving while the panel is open have been seen too.
        let _ = self.badges.send(badges::Cmd::Bell);
    }

    fn size(&self, _: &Facts) -> (f32, f32) {
        let rows = match self.list().shown {
            0 => EMPTY,
            n => n as f32 * NOTE,
        };
        (W, 2.0 * PAD + HEAD + rows - 6.0 + FOOT)
    }

    fn parts(&self, _: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let (x, y) = (p.x + PAD, p.y + PAD);
        let mut z = Vec::new();
        if !self.state.all.is_empty() {
            z.push((Rect::new(x + INNER - 84.0, y - 1.0, 84.0, 26.0), (CLEAR, 0)));
        }
        for (at, i) in self.list().rows() {
            let r = Rect::new(x, y + HEAD + at as f32 * NOTE, INNER, NOTE - 6.0);
            // The small button sits on the big one: it is searched first.
            z.extend([(Rect::new(r.x + r.w - 30.0, r.y + 4.0, 26.0, 26.0), (DROP, i)), (r, (OPEN, i))]);
        }
        z.push((foot(p, 0, 1), (SETTINGS, 0)));
        z
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, _: &Facts, p: Rect, parts: &[(Rect, Hit)], hover: Option<Hit>) {
        let (x, y) = (p.x + PAD, p.y + PAD);
        head(g, t, p, i18n::t("dock.modules.bell.notifications"));
        let list = self.list();
        if list.all == 0 {
            let text = match &self.state {
                n if !n.ready => i18n::t("dock.modules.bell.reading"),
                n if n.denied => i18n::t("dock.modules.bell.windows_doesnt_allow_reading"),
                _ => i18n::t("dock.modules.bell.no_notifications"),
            };
            g.text(text, Rect::new(x, y + HEAD, INNER, EMPTY), BODY.align(Align::Center), t.dim);
        }
        list.mark(g, t, p, y + HEAD, list.shown as f32 * NOTE - 6.0);
        // The big card is drawn before the small button on it.
        for (r, hit) in parts.iter().rev() {
            let (r, over) = (*r, hover == Some(*hit));
            match *hit {
                (OPEN, i) => self.note(g, t, r, i, hover),
                // The cross, in place of the time, shows only while the cursor is on that notification.
                (DROP, i) => {
                    lit(g, t, r, 8.0, over);
                    if over || hover == Some((OPEN, i)) {
                        g.icon('\u{E711}', r, 100, t.ink);
                    }
                }
                (CLEAR, _) => plate::button(g, t, r, i18n::t("dock.modules.bell.clear_all"), over),
                _ => plate::button(g, t, r, i18n::t("dock.modules.bell.notification_settings"), over),
            }
        }
    }

    fn press(&mut self, hit: Hit, right: bool, _: &Facts) -> After {
        match hit {
            _ if right => {}
            (CLEAR, _) => {
                self.state.all.clear();
                let _ = self.notes.send(Cmd::Clear);
            }
            (OPEN | DROP, i) if i < self.state.all.len() => {
                let n = self.state.all.remove(i);
                let _ = self.notes.send(Cmd::Drop(n.id));
                if hit.0 == OPEN && !n.app.is_empty() {
                    return After::Show(n.app);
                }
            }
            (SETTINGS, _) => return After::Open("ms-settings:notifications".into()),
            _ => {}
        }
        After::Stay
    }

    fn scroll(&mut self, by: i64, _: Option<Hit>, _: &Facts) -> bool {
        let top = self.list().scroll(by);
        self.top = top.unwrap_or(self.top);
        top.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_stay_until_the_panel_has_faded() {
        let mut b = Bell::new(&Wires::unheard());
        let note = notes::Note { id: 1, app: String::new(), name: String::new(), icon: None, title: "a".into(), text: String::new(), at: 0 };
        b.opened();
        b.news(&News::Notes(State { ready: true, denied: false, all: vec![note] }));
        b.news(&News::Notes(State::default()));
        assert_eq!(b.state.all.len(), 1);
        b.closed();
        assert!(b.state.all.is_empty() && !b.state.ready);
    }
}
