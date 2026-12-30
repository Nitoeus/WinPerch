//! Sound: its sign on the button; its page has the output device and the volumes of the apps, with the main volume at
//! the bottom, next to the dock.

use super::volume::Volume;
use super::*;
use crate::audio::Cmd;
use crate::i18n;
use crate::mixer::Mixer;
use crate::theme::{percent, speaker_icon};
use crate::tile::OUTSIDE;
use std::sync::mpsc::Sender;

/// The device in use, with the space below it, and a row of the open device list.
const DEVICE: f32 = 42.0 + 8.0;
const CHOICE: f32 = 38.0;
const APP: f32 = 44.0;
/// Minimum rows the apps take (so the device list fits) and maximum; the rest scrolls.
const APPS: (usize, usize) = (3, 5);
/// Card of the main volume, with the space above it.
const MASTER: f32 = tile::BAR_H + 6.0;

const PICK: u8 = 0;
const OUT: u8 = 1;
const APP_MUTE: u8 = 2;
const APP_BAR: u8 = 3;
const SETTINGS: u8 = 4;

pub struct Sound {
    audio: Sender<Cmd>,
    volume: Volume,
    mixer: Mixer,
    top: usize,
    /// The device list is open; it sits where the apps are, the panel height does not change.
    picking: bool,
}

impl Sound {
    pub fn new(w: &Wires) -> Self {
        Self { audio: w.audio.clone(), volume: Volume::new(w.audio.clone(), None), mixer: Mixer::default(), top: 0, picking: false }
    }

    /// Device the sound plays on.
    fn current(&self) -> usize {
        self.mixer.devices.iter().position(|d| d.on).unwrap_or(0)
    }

    fn device_h(&self) -> f32 {
        if self.mixer.devices.is_empty() { 0.0 } else { DEVICE }
    }

    fn device_row(p: Rect) -> Rect {
        Rect::new(p.x + PAD, p.y + PAD + HEAD, INNER, DEVICE - 8.0)
    }

    fn master_card(p: Rect) -> Rect {
        Rect::new(p.x + PAD, p.y + p.h - PAD - tile::BAR_H, INNER, tile::BAR_H)
    }

    fn picking(&self) -> bool {
        self.picking && self.mixer.devices.len() > 1
    }

    /// Place of the apps, or of the devices while choosing one.
    fn body_h(&self) -> f32 {
        let least = if self.mixer.devices.len() > 1 { APPS.0 } else { 1 };
        self.mixer.apps.len().clamp(least, APPS.1) as f32 * APP
    }

    /// The open list: devices or apps.
    fn list(&self) -> List {
        if self.picking() { List::new(self.mixer.devices.len(), (self.body_h() / CHOICE) as usize, self.top) } else { List::new(self.mixer.apps.len(), APPS.1, self.top) }
    }

    fn device(&self, g: &mut Gfx, t: &Theme, r: Rect, over: bool) {
        let Some(d) = self.mixer.devices.get(self.current()) else { return };
        plate::card(g, t, r, R_MEDIUM);
        lit(g, t, r, R_MEDIUM, over);
        g.icon('\u{E7F5}', Rect::new(r.x + 6.0, r.y, 28.0, r.h), 150, t.accent());
        let several = self.mixer.devices.len() > 1;
        g.text(&d.name, Rect::new(r.x + 44.0, r.y, r.w - if several { 82.0 } else { 54.0 }, r.h), NAME, t.ink);
        if several {
            g.icon(if self.picking() { '\u{E70E}' } else { '\u{E70D}' }, Rect::new(r.x + r.w - 32.0, r.y, 24.0, r.h), 110, t.dim);
        }
    }

    fn choice(&self, g: &mut Gfx, t: &Theme, r: Rect, i: usize, over: bool) {
        let d = &self.mixer.devices[i];
        if d.on {
            plate::chosen(g, t, r, R_MEDIUM);
        }
        lit(g, t, r, R_MEDIUM, over && !d.on);
        g.icon('\u{E7F5}', Rect::new(r.x + 6.0, r.y, 28.0, r.h), 150, if d.on { t.accent() } else { t.ink });
        g.text(&d.name, Rect::new(r.x + 44.0, r.y, r.w - 82.0, r.h), if d.on { NAME } else { BODY }, t.ink);
        if d.on {
            g.icon('\u{E73E}', Rect::new(r.x + r.w - 32.0, r.y, 24.0, r.h), 120, t.accent());
        }
    }

    /// Name and volume of an app; `r`: its line.
    fn app(&self, g: &mut Gfx, t: &Theme, r: Rect, i: usize) {
        let a = &self.mixer.apps[i];
        let name = Rect::new(r.x, r.y - 20.0, r.w, 18.0);
        let whole = g.alpha;
        g.alpha = whole * if a.muted { 0.55 } else { 1.0 };
        g.text(&a.name, Rect { w: name.w - 56.0, ..name }, BODY, t.ink);
        g.text(&if a.muted { i18n::t("dock.modules.sound.muted").to_string() } else { percent(a.level) }, name, SMALL.align(Align::Right), t.dim);
        plate::slider(g, t, r, if a.muted { 0.0 } else { a.level }, if a.muted { t.dim } else { t.accent() });
        g.alpha = whole;
    }
}

impl Module for Sound {
    fn name(&self) -> &'static str {
        "sound"
    }

    fn width(&self, _: &Facts) -> Option<f32> {
        Some(SIGN)
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, f: &Facts, _: bool) {
        g.icon(speaker_icon(f.sound.0, f.sound.1), r, 150, t.ink);
    }

    fn label(&self, f: &Facts, _: f32) -> String {
        let name = i18n::t("dock.modules.sound.volume");
        if f.sound.1 { format!("{name} · {}", i18n::t("dock.modules.sound.muted")) } else { format!("{name} {}", percent(f.sound.0)) }
    }

    fn right_click(&self, _: &Facts, _: f32) -> bool {
        let _ = self.audio.send(Cmd::Mute);
        true
    }

    fn news(&mut self, n: &News) {
        if let News::Mixer(m) = n {
            self.mixer = m.clone();
        }
    }

    fn serve(&self, on: bool) {
        let _ = self.audio.send(Cmd::Watch(on));
    }

    fn opened(&mut self) {
        (self.top, self.picking) = (0, false);
    }

    fn size(&self, _: &Facts) -> (f32, f32) {
        (W, 2.0 * PAD + HEAD + self.device_h() + self.body_h() + MASTER)
    }

    fn parts(&self, _: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let (x, from) = (p.x + PAD, p.y + PAD + HEAD + self.device_h());
        let mut z: Vec<(Rect, Hit)> = self.volume.parts(Self::master_card(p)).collect();
        z.push((corner(p, LINE), (SETTINGS, 0)));
        if self.mixer.devices.len() > 1 {
            z.push((Self::device_row(p), (PICK, 0)));
        }
        for (at, i) in self.list().rows() {
            if self.picking() {
                z.push((Rect::new(x, from + at as f32 * CHOICE, INNER, CHOICE - 2.0), (OUT, i)));
                continue;
            }
            let y = from + at as f32 * APP;
            z.extend([(Rect::new(x + 3.0, y + 5.0, 34.0, 34.0), (APP_MUTE, i)), (tile::reach(Rect::new(x + 46.0, y + 22.0, INNER - 54.0, 20.0)), (APP_BAR, i))]);
        }
        z
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, f: &Facts, p: Rect, parts: &[(Rect, Hit)], hover: Option<Hit>) {
        title(g, t, p, i18n::t("dock.modules.sound.volume"));
        self.device(g, t, Self::device_row(p), hover == Some((PICK, 0)));
        self.volume.draw(g, t, f, Self::master_card(p), hover);
        let from = p.y + PAD + HEAD + self.device_h();
        let list = self.list();
        list.mark(g, t, p, from, list.shown as f32 * if self.picking() { CHOICE } else { APP });
        if list.all == 0 {
            g.text(i18n::t("dock.modules.sound.no_app_is_playing"), Rect::new(p.x + PAD, from, INNER, self.body_h()), SMALL.align(Align::Center), t.dim);
        }
        for (r, hit) in parts {
            let (r, over) = (*r, hover == Some(*hit));
            match *hit {
                (OUT, i) => self.choice(g, t, r, i, over),
                (APP_MUTE, i) => {
                    let a = &self.mixer.apps[i];
                    lit(g, t, r, R_SMALL, over);
                    let whole = g.alpha;
                    g.alpha = whole * if a.muted { 0.35 } else { 1.0 };
                    match &a.icon {
                        Some(p) => g.image(p, r.inset(6.0), 0.0),
                        None => g.icon('\u{E770}', r, 160, t.ink),
                    }
                    g.alpha = whole;
                }
                (APP_BAR, i) => self.app(g, t, tile::held(r), i),
                (SETTINGS, _) => {
                    lit(g, t, r, R_MEDIUM, over);
                    g.icon(OUTSIDE, r, 130, t.dim);
                }
                _ => {}
            }
        }
    }

    fn tip(&self, hit: Hit) -> Option<String> {
        (hit.0 == SETTINGS).then(|| i18n::t("dock.modules.sound.sound_settings").into())
    }

    fn press(&mut self, hit: Hit, right: bool, _: &Facts) -> After {
        if right {
            return After::Stay;
        }
        // The list changes in both: it opens, or closes on a choice.
        if let PICK | OUT = hit.0 {
            self.picking = hit.0 == PICK && !self.picking();
            self.top = if self.picking { self.current().saturating_sub(1) } else { 0 };
        }
        let cmd = match hit {
            (OUT, i) => self.mixer.devices.get(i).filter(|d| !d.on).map(|d| Cmd::Use(d.id.clone())),
            (APP_MUTE, i) => self.mixer.apps.get(i).map(|a| Cmd::AppMute(a.key.clone())),
            (SETTINGS, _) => return After::Open("ms-settings:sound".into()),
            _ => {
                self.volume.press(hit);
                None
            }
        };
        if let Some(c) = cmd {
            let _ = self.audio.send(c);
        }
        After::Stay
    }

    fn slides(&self, hit: Hit) -> bool {
        hit.0 == APP_BAR || Volume::holds(hit)
    }

    fn slide(&mut self, hit: Hit, v: f32, f: &mut Facts) {
        if Volume::holds(hit) {
            self.volume.set(v, f);
        } else if let Some(a) = self.mixer.apps.get_mut(hit.1) {
            (a.level, a.muted) = (v, false);
            let _ = self.audio.send(Cmd::AppLevel(a.key.clone(), v));
        }
    }

    /// News that came while dragging was skipped; a fresh one is requested.
    fn released(&self) {
        let _ = self.audio.send(Cmd::Watch(true));
    }

    fn scroll(&mut self, by: i64, hover: Option<Hit>, _: &Facts) -> bool {
        let top = self.list().scroll(by).filter(|_| !hover.is_some_and(Volume::holds));
        self.top = top.unwrap_or(self.top);
        top.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_devices_open_in_place_and_close_when_picked() {
        let f = super::super::super::tests::facts(true);
        let mut s = Sound::new(&Wires::unheard());
        s.mixer.devices = (0..12).map(|i| crate::mixer::Device { id: i.to_string(), name: String::new(), on: i == 11 }).collect();
        let size = s.size(&f);
        let p = place(size, 600.0, 460.0, 1280.0);
        let outs = |s: &Sound| s.parts(&f, p).into_iter().filter(|(_, h)| h.0 == OUT).map(|(r, h)| (r, h.1)).collect::<Vec<_>>();
        assert!(outs(&s).is_empty());
        s.press((PICK, 0), false, &f);
        let all = outs(&s);
        // The device in use is visible, rows do not touch the card below, the panel does not grow.
        assert!(all.iter().any(|(_, i)| *i == 11) && s.size(&f) == size);
        let card = Sound::master_card(p);
        assert!(all.iter().all(|(r, _)| r.y + r.h <= card.y));
        // The master volume is the lowest: closest to the dock.
        assert!(s.parts(&f, p).iter().all(|(r, _)| r.y < card.y + card.h && (r.y >= card.y || r.y + r.h <= card.y)));
        assert!(s.scroll(-99, None, &f) && outs(&s)[0].1 == 0);
        s.press((OUT, 2), false, &f);
        assert!(outs(&s).is_empty() && s.top == 0);
        // With a single device there is no list to open.
        s.mixer.devices.truncate(1);
        assert!(s.parts(&f, p).iter().all(|(_, h)| h.0 != PICK));
    }
}