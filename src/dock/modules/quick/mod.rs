//! Quick settings: one button and one panel for the network, the sound, the microphone and the battery.
//!
//! Each of them is a feature of its own: it draws its sign on the shared button, and one that has a page is opened by
//! an arrow of the first page, in the same panel.

mod battery;
pub mod home;
mod mic;
mod network;
mod sound;
mod volume;

use super::*;
use crate::glide;
use crate::tile;

/// Width of a sign on the button, and the room before the first and after the last.
const SIGN: f32 = 28.0;
const ENDS: f32 = 6.0;
const BUTTON_H: f32 = 32.0;

/// These pages are nearer to the edge than the other panels: they are all cards.
const PAD: f32 = 12.0;
const INNER: f32 = W - 2.0 * PAD;
/// Title line of a page that was led to: its height, and with the space below it.
const LINE: f32 = 32.0;
const HEAD: f32 = LINE + 10.0;

/// The first page and those its arrows lead to: their places in `Quick::all`.
const HOME: usize = 0;
pub const NETWORK: usize = 1;
pub const SOUND: usize = 2;

/// The way back; the kinds of the pages stay below it.
const BACK: Hit = (u8::MAX, 0);

pub struct Quick {
    /// The first page, then those with a sign on the button, in its order.
    all: Vec<Box<dyn Module>>,
    /// The open page.
    page: usize,
}

impl Quick {
    pub fn new(w: &Wires) -> Self {
        Self { all: vec![Box::new(home::Home::new(w)), Box::new(network::Network::new(w)), Box::new(sound::Sound::new(w)), Box::new(mic::Mic::new(w)), Box::new(battery::Battery)], page: HOME }
    }

    fn now(&self) -> &dyn Module {
        &*self.all[self.page]
    }

    /// What has a sign on the button, with the left edge and the width of its place there.
    fn signs(&self, f: &Facts) -> Vec<(f32, f32, &dyn Module)> {
        let (mut x, mut all) = (ENDS, Vec::new());
        for m in &self.all {
            if let Some(w) = m.width(f) {
                all.push((x, w, &**m));
                x += w;
            }
        }
        all
    }

    /// The sign at `x` on the button; the ends belong to the nearest one.
    fn sign_at(&self, f: &Facts, x: f32) -> Option<&dyn Module> {
        let signs = self.signs(f);
        signs.iter().find(|(from, w, _)| x < from + w).or(signs.last()).map(|s| s.2)
    }

    fn turn(&mut self, page: usize) {
        self.page = page;
        self.all[page].opened();
        self.serve(true);
    }
}

impl Module for Quick {
    fn name(&self) -> &'static str {
        "quick"
    }

    fn width(&self, f: &Facts) -> Option<f32> {
        Some(self.all.iter().filter_map(|m| m.width(f)).sum::<f32>() + 2.0 * ENDS)
    }

    fn plate(&self) -> f32 {
        BUTTON_H
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, f: &Facts, open: bool) {
        // Always there, so that the signs are seen to belong together.
        g.fill(Rect::new(r.x + 1.0, r.y + (r.h - BUTTON_H) / 2.0, r.w - 2.0, BUTTON_H), R_SMALL, t.veil.a(if t.light { 0.05 } else { 0.07 }));
        for (x, w, m) in self.signs(f) {
            m.button(g, t, Rect::new(r.x + x, r.y, w, r.h), f, open);
        }
    }

    fn label(&self, f: &Facts, x: f32) -> String {
        self.sign_at(f, x).map_or_else(String::new, |m| m.label(f, x))
    }

    fn right_click(&self, f: &Facts, x: f32) -> bool {
        self.sign_at(f, x).is_some_and(|m| m.right_click(f, x))
    }

    fn news(&mut self, n: &News) {
        self.all.iter_mut().for_each(|m| m.news(n));
    }

    /// Only the open page has its service running.
    fn serve(&self, on: bool) {
        self.all.iter().enumerate().for_each(|(i, m)| m.serve(on && i == self.page));
    }

    fn opened(&mut self) {
        self.page = HOME;
        self.all[HOME].opened();
    }

    fn closed(&mut self) {
        self.page = HOME;
    }

    fn size(&self, f: &Facts) -> (f32, f32) {
        self.now().size(f)
    }

    fn parts(&self, f: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let mut z = self.now().parts(f, p);
        z.extend((self.page != HOME).then(|| (back(p), BACK)));
        z
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, f: &Facts, p: Rect, parts: &[(Rect, Hit)], hover: Option<Hit>) {
        // A page comes in from the side it is on.
        let (k, side) = glide::turn("page", self.page as i32);
        glide::scope(("quick", self.page));
        let whole = g.alpha;
        g.alpha = whole * glide::shown(k);
        g.shifted(side * 26.0 * (1.0 - k), 0.0, |g| {
            if self.page != HOME {
                plate::card(g, t, back(p), R_MEDIUM);
                plate::hover(g, t, back(p), R_MEDIUM, hover == Some(BACK));
                g.icon('\u{E72B}', back(p), 130, t.ink);
            }
            self.now().draw(g, t, f, p, &parts[..parts.len() - (self.page != HOME) as usize], hover);
        });
        g.alpha = whole;
    }

    fn tip(&self, hit: Hit) -> Option<String> {
        self.now().tip(hit)
    }

    fn press(&mut self, hit: Hit, right: bool, f: &Facts) -> After {
        match hit {
            BACK if !right => self.turn(HOME),
            (home::MORE, page) if self.page == HOME && !right => self.turn(page),
            _ => return self.all[self.page].press(hit, right, f),
        }
        After::Stay
    }

    fn slides(&self, hit: Hit) -> bool {
        self.now().slides(hit)
    }

    fn slide(&mut self, hit: Hit, v: f32, f: &mut Facts) {
        self.all[self.page].slide(hit, v, f);
    }

    fn released(&self) {
        self.now().released();
    }

    fn scroll(&mut self, by: i64, hover: Option<Hit>, f: &Facts) -> bool {
        self.all[self.page].scroll(by, hover, f)
    }
}

fn back(p: Rect) -> Rect {
    Rect::new(p.x + PAD, p.y + PAD, LINE, LINE)
}

/// Name of a page that was led to, beside the way back.
fn title(g: &mut Gfx, t: &Theme, p: Rect, name: &str) {
    g.text(name, Rect::new(p.x + PAD + LINE + 10.0, p.y + PAD, INNER - LINE - 74.0, LINE), TITLE, t.ink);
}

/// What stands at the right end of the title line.
fn corner(p: Rect, w: f32) -> Rect {
    Rect::new(p.x + p.w - PAD - w, p.y + PAD, w, LINE)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{facts, fits, sample};
    use super::*;
    use crate::{audio, brightness, wifi};
    use std::sync::mpsc::channel;

    #[test]
    fn every_page_fits_and_its_buttons_stay_inside() {
        for (apps, devices, networks) in [(0, 0, 0), (1, 1, 1), (30, 12, 40), (3, 5, 6)] {
            for net in [Net::Wired, Net::Wifi, Net::Offline] {
                let f = Facts { net, ..facts(true) };
                for page in [HOME, NETWORK, SOUND] {
                    let mut m = sample(0, apps, devices, 0, networks).into_iter().find(|m| m.name() == "quick").unwrap();
                    if page != HOME {
                        m.press((home::MORE, page), false, &f);
                    }
                    fits(&mut *m, &f);
                }
            }
        }
    }

    #[test]
    fn a_service_runs_only_while_its_page_is_open() {
        let ((wifi, networks), (audio, sounds), (brightness, light)) = (channel(), channel(), channel());
        let mut q = Quick::new(&Wires { wifi, audio, brightness, ..Wires::unheard() });
        let f = facts(true);
        // The last word each service has heard: is it to run?
        let runs = || {
            let networks = networks.try_iter().filter_map(|c| if let wifi::Cmd::Show(on) = c { Some(on) } else { None }).last();
            let sounds = sounds.try_iter().filter_map(|c| if let audio::Cmd::Watch(on) = c { Some(on) } else { None }).last();
            (networks, sounds)
        };
        q.serve(true);
        q.opened();
        assert_eq!(runs(), (Some(false), Some(false)));
        assert!(light.try_iter().any(|c| matches!(c, brightness::Cmd::Read)));
        q.press((home::MORE, NETWORK), false, &f);
        assert_eq!(runs(), (Some(true), Some(false)));
        q.press(BACK, false, &f);
        assert_eq!(runs(), (Some(false), Some(false)));
        q.press((home::MORE, SOUND), false, &f);
        assert_eq!(runs(), (Some(false), Some(true)));
        // Closed from an inner page: it stays while the panel fades, the next opening begins at the first one.
        q.serve(false);
        assert_eq!((runs(), q.page), ((Some(false), Some(false)), SOUND));
        q.closed();
        assert_eq!(q.page, HOME);
    }

    #[test]
    fn each_sign_answers_for_itself() {
        let (audio, heard) = channel();
        let q = Quick::new(&Wires { audio, ..Wires::unheard() });
        let mut f = facts(true);
        let at = |i: usize| ENDS + (i as f32 + 0.5) * SIGN;
        assert!(q.label(&f, at(1)).contains("62") && q.label(&f, at(3)).contains("84"));
        assert_ne!(q.label(&f, at(0)), q.label(&f, at(2)));
        // The ends belong to the nearest sign.
        assert_eq!((q.label(&f, 0.0), q.label(&f, 500.0)), (q.label(&f, at(0)), q.label(&f, at(3))));
        assert_eq!([0, 1, 2, 3].map(|i| q.right_click(&f, at(i))), [false, true, true, false]);
        assert!(matches!(heard.try_iter().collect::<Vec<_>>()[..], [audio::Cmd::Mute, audio::Cmd::Mic]));
        // What this computer lacks has no sign.
        let whole = q.width(&f).unwrap();
        (f.mic, f.battery) = (None, None);
        assert!(q.width(&f).unwrap() < whole && q.width(&f) == Some(2.0 * SIGN + 2.0 * ENDS));
        assert!(q.label(&f, at(2)).contains("62"));
    }
}