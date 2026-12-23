//! Sound: output device and app volumes, with the master volume at the bottom, next to the dock.

use super::*;
use crate::audio::Cmd;
use crate::mixer::Mixer;
use crate::i18n;
use crate::theme::{percent, speaker_icon};
use std::sync::mpsc::Sender;

/// Row of the master volume, with the space above it.
const MASTER: f32 = 46.0;
const DEVICE: f32 = 34.0;
const APP: f32 = 44.0;
/// Minimum rows the apps take (so the device list fits) and maximum; the rest scrolls.
const APPS: (usize, usize) = (3, 5);

const MUTE: u8 = 0;
const VOLUME: u8 = 1;
const OUT: u8 = 2;
const APP_MUTE: u8 = 3;
const APP_BAR: u8 = 4;
const SETTINGS: u8 = 5;
const PICK: u8 = 6;

pub struct Sound {
    audio: Sender<Cmd>,
    mixer: Mixer,
    top: usize,
    /// The device list is open; it sits where the apps are, the panel height does not change.
    picking: bool,
}

impl Sound {
    pub fn new(w: &Wires) -> Self {
        Self { audio: w.audio.clone(), mixer: Mixer::default(), top: 0, picking: false }
    }

    /// Device the sound plays on.
    fn current(&self) -> usize {
        self.mixer.devices.iter().position(|d| d.on).unwrap_or(0)
    }

    fn device_h(&self) -> f32 {
        if self.mixer.devices.is_empty() { 0.0 } else { CAPTION_H + DEVICE + 8.0 }
    }

    fn device_row(&self, p: Rect) -> Rect {
        Rect::new(p.x + PAD, p.y + PAD + HEAD + CAPTION_H, INNER, DEVICE)
    }

    fn master_row(p: Rect) -> Rect {
        Rect::new(p.x + PAD, p.y + p.h - PAD - 36.0, INNER, 36.0)
    }

    /// The link to the sound settings stands above the master volume.
    fn link_row(p: Rect) -> Rect {
        foot(Rect { h: p.h - MASTER, ..p }, 0, 1)
    }

    fn picking(&self) -> bool {
        self.picking && self.mixer.devices.len() > 1
    }

    /// Place of the apps, or of the devices while choosing one.
    fn body_h(&self) -> f32 {
        let least = if self.mixer.devices.len() > 1 { APPS.0 } else { 1 };
        CAPTION_H + self.mixer.apps.len().clamp(least, APPS.1) as f32 * APP
    }

    /// The open list: devices or apps.
    fn list(&self) -> List {
        if self.picking() { List::new(self.mixer.devices.len(), (self.body_h() / DEVICE) as usize, self.top) } else { List::new(self.mixer.apps.len(), APPS.1, self.top) }
    }
}

impl Module for Sound {
    fn name(&self) -> &'static str {
        "sound"
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, f: &Facts, _: bool) {
        g.icon(speaker_icon(f.sound.0, f.sound.1), r, 150, t.ink);
    }

    fn label(&self, f: &Facts) -> String {
        format!("{} {}", i18n::t("dock.modules.sound.volume"), percent(if f.sound.1 { 0.0 } else { f.sound.0 }))
    }

    fn right_click(&self) -> bool {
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
        (W, 2.0 * PAD + HEAD + MASTER + self.device_h() + self.body_h() + FOOT)
    }

    fn parts(&self, _: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let (x, y) = (p.x + PAD, p.y + PAD + HEAD);
        let master = Self::master_row(p);
        let mut z = vec![(Rect::new(x, master.y, 36.0, 36.0), (MUTE, 0)), (Rect::new(x + 42.0, master.y + 6.0, INNER - 88.0, 24.0), (VOLUME, 0))];
        if self.mixer.devices.len() > 1 {
            z.push((self.device_row(p), (PICK, 0)));
        }
        let from = y + self.device_h();
        for (at, i) in self.list().rows() {
            if self.picking() {
                z.push((Rect::new(x, from + at as f32 * DEVICE, INNER, DEVICE - 2.0), (OUT, i)));
                continue;
            }
            let y = from + CAPTION_H + at as f32 * APP;
            z.extend([(Rect::new(x, y + 4.0, 34.0, 34.0), (APP_MUTE, i)), (Rect::new(x + 42.0, y + 20.0, INNER - 49.0, 20.0), (APP_BAR, i))]);
        }
        z.push((Self::link_row(p), (SETTINGS, 0)));
        z
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, f: &Facts, p: Rect, parts: &[(Rect, Hit)], hover: Option<Hit>) {
        head(g, t, p, i18n::t("dock.modules.sound.volume"));
        let (x, y) = (p.x + PAD, p.y + PAD + HEAD);
        let caption = |g: &mut Gfx, text: &str, y: f32| g.text(text, Rect::new(x + 2.0, y, INNER, 18.0), CAPTION, t.dim);
        let level = if f.sound.1 { 0.0 } else { f.sound.0 };
        let master = Self::master_row(p);
        g.fill(Rect::new(x, master.y - 5.0, INNER, 1.0), 0.0, t.veil.a(0.10));
        g.text(&percent(level), Rect::new(x + INNER - 44.0, master.y, 44.0, 36.0), NAME.align(Align::Right), t.dim);
        if let Some(d) = self.mixer.devices.get(self.current()) {
            caption(g, i18n::t("dock.modules.sound.output"), y);
            let r = self.device_row(p);
            plate::card(g, t, r, R_MEDIUM);
            lit(g, t, r, R_MEDIUM, hover == Some((PICK, 0)));
            g.icon('\u{E7F5}', Rect::new(r.x + 4.0, r.y, 28.0, r.h), 150, t.accent());
            g.text(&d.name, Rect::new(r.x + 42.0, r.y, r.w - 76.0, r.h), NAME, t.ink);
            if self.mixer.devices.len() > 1 {
                let arrow = if self.picking() { '\u{E70E}' } else { '\u{E70D}' };
                g.icon(arrow, Rect::new(r.x + r.w - 32.0, r.y, 24.0, r.h), 110, t.dim);
            }
        }
        let from = y + self.device_h();
        let list = self.list();
        if self.picking() {
            list.mark(g, t, p, from, list.shown as f32 * DEVICE);
        } else {
            caption(g, i18n::t("dock.modules.sound.apps"), from);
            if list.all == 0 {
                g.text(i18n::t("dock.modules.sound.no_app_is_playing"), Rect::new(x, from + CAPTION_H, INNER, self.body_h() - CAPTION_H), SMALL.align(Align::Center), t.dim);
            }
            list.mark(g, t, p, from + CAPTION_H, list.shown as f32 * APP);
        }
        for (r, hit) in parts {
            let (r, over) = (*r, hover == Some(*hit));
            match *hit {
                (MUTE, _) => {
                    lit(g, t, r, R_SMALL, over);
                    g.icon(speaker_icon(f.sound.0, f.sound.1), r, 170, t.ink);
                }
                (VOLUME, _) => slider(g, t, r, level),
                (PICK, _) => {}
                (OUT, i) => {
                    let d = &self.mixer.devices[i];
                    if d.on {
                        plate::chosen(g, t, r, R_MEDIUM);
                    }
                    lit(g, t, r, R_MEDIUM, over && !d.on);
                    g.icon('\u{E7F5}', Rect::new(r.x + 4.0, r.y, 28.0, r.h), 150, if d.on { t.accent() } else { t.ink });
                    g.text(&d.name, Rect::new(r.x + 42.0, r.y, r.w - 74.0, r.h), if d.on { NAME } else { BODY }, t.ink);
                    if d.on {
                        g.icon('\u{E73E}', Rect::new(r.x + r.w - 28.0, r.y, 24.0, r.h), 120, t.accent());
                    }
                }
                (APP_MUTE, i) => {
                    let a = &self.mixer.apps[i];
                    lit(g, t, r, R_SMALL, over);
                    let fade = g.alpha;
                    g.alpha = fade * if a.muted { 0.35 } else { 1.0 };
                    match &a.icon {
                        Some(p) => g.image(p, Rect::new(r.x + 6.0, r.y + 6.0, 22.0, 22.0), 0.0),
                        None => g.icon('\u{E770}', r, 160, t.ink),
                    }
                    g.alpha = fade;
                }
                (APP_BAR, i) => {
                    let a = &self.mixer.apps[i];
                    let line = Rect::new(r.x, r.y - 17.0, r.w, 18.0);
                    g.text(&a.name, Rect { w: line.w - 50.0, ..line }, SMALL, if a.muted { t.dim } else { t.ink });
                    g.text(&if a.muted { i18n::t("dock.modules.sound.muted").to_string() } else { percent(a.level) }, line, TINY.align(Align::Right), t.dim);
                    slider(g, t, r, if a.muted { 0.0 } else { a.level });
                }
                _ => plate::button(g, t, r, i18n::t("dock.modules.sound.sound_settings"), over),
            }
        }
    }

    fn press(&mut self, hit: Hit, right: bool, _: &Facts) -> After {
        // The list changes in both: it opens, or closes on a choice.
        if let ((PICK | OUT, _), false) = (hit, right) {
            self.picking = hit.0 == PICK && !self.picking();
            self.top = if self.picking { self.current().saturating_sub(1) } else { 0 };
        }
        let cmd = match hit {
            _ if right => None,
            (MUTE, _) => Some(Cmd::Mute),
            (OUT, i) => self.mixer.devices.get(i).filter(|d| !d.on).map(|d| Cmd::Use(d.id.clone())),
            (APP_MUTE, i) => self.mixer.apps.get(i).map(|a| Cmd::AppMute(a.key.clone())),
            (SETTINGS, _) => return After::Open("ms-settings:sound".into()),
            _ => None,
        };
        if let Some(c) = cmd {
            let _ = self.audio.send(c);
        }
        After::Stay
    }

    fn slides(&self, (what, _): Hit) -> bool {
        matches!(what, VOLUME | APP_BAR)
    }

    fn slide(&mut self, (what, i): Hit, v: f32, f: &mut Facts) {
        if what == VOLUME {
            f.sound = (v, v <= 0.0);
            let _ = self.audio.send(Cmd::Level(v));
        } else if let Some(a) = self.mixer.apps.get_mut(i) {
            (a.level, a.muted) = (v, false);
            let _ = self.audio.send(Cmd::AppLevel(a.key.clone(), v));
        }
    }

    /// News that came while dragging was skipped; a fresh one is requested.
    fn released(&self) {
        let _ = self.audio.send(Cmd::Watch(true));
    }

    fn scroll(&mut self, by: i64, hover: Option<Hit>, _: &Facts) -> bool {
        let top = self.list().scroll(by).filter(|_| hover != Some((VOLUME, 0)));
        self.top = top.unwrap_or(self.top);
        top.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_devices_open_in_place_and_close_when_picked() {
        let f = super::super::tests::facts(true);
        let mut s = Sound::new(&Wires::unheard());
        s.mixer.devices = (0..12).map(|i| crate::mixer::Device { id: i.to_string(), name: String::new(), on: i == 11 }).collect();
        let size = s.size(&f);
        let p = place(size, 600.0, 460.0, 1280.0);
        let outs = |s: &Sound| s.parts(&f, p).into_iter().filter(|(_, h)| h.0 == OUT).map(|(r, h)| (r, h.1)).collect::<Vec<_>>();
        assert!(outs(&s).is_empty());
        s.press((PICK, 0), false, &f);
        let all = outs(&s);
        // The device in use is visible, rows do not touch the link below, the panel does not grow.
        assert!(all.iter().any(|(_, i)| *i == 11) && s.size(&f) == size);
        assert!(all.iter().all(|(r, _)| r.y + r.h <= Sound::link_row(p).y));
        // The master volume is the lowest: closest to the dock.
        let parts = s.parts(&f, p);
        let volume = parts.iter().find(|(_, h)| h.0 == VOLUME).unwrap().0;
        assert!(parts.iter().all(|(r, h)| h.0 == MUTE || r.y <= volume.y));
        assert!(s.scroll(-99, None, &f) && outs(&s)[0].1 == 0);
        s.press((OUT, 2), false, &f);
        assert!(outs(&s).is_empty() && s.top == 0);
        // With a single device there is no list to open.
        s.mixer.devices.truncate(1);
        assert!(s.parts(&f, p).iter().all(|(_, h)| h.0 != PICK));
    }
}
