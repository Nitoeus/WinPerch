//! Quick settings: Bluetooth, dark theme, microphone and night light buttons.

use super::*;
use crate::options::{self, Opt};
use crate::{audio, i18n, radios};
use std::sync::mpsc::Sender;

pub const NAME_OF: &str = "quick";

const TILE_H: f32 = 62.0;

/// 0 Bluetooth, 1 dark theme, 2 microphone, 3 night light
const TILE: u8 = 0;
const SETTINGS: u8 = 1;

pub struct Quick {
    radios: Sender<radios::Cmd>,
    audio: Sender<audio::Cmd>,
    bluetooth: Option<bool>,
}

impl Quick {
    pub fn new(w: &Wires) -> Self {
        Self { radios: w.radios.clone(), audio: w.audio.clone(), bluetooth: None }
    }

    fn tile(&self, g: &mut Gfx, t: &Theme, f: &Facts, r: Rect, i: usize, over: bool) {
        let (icon, name, on) = match i {
            0 => ('\u{E702}', "Bluetooth", self.bluetooth == Some(true)),
            1 => ('\u{E708}', i18n::t("dock.modules.quick.dark_mode"), f.dark),
            2 => (mic::icon(f), i18n::t("dock.modules.quick.microphone"), !mic::muted(f)),
            // Windows does not tell whether it is on; its page is opened.
            _ => ('\u{F08C}', i18n::t("perch.pages.controls.night_light"), false),
        };
        plate::tile(g, t, r, (icon, name), on, over, true);
    }
}

impl Module for Quick {
    fn name(&self) -> &'static str {
        NAME_OF
    }

    fn width(&self, _: &Facts) -> Option<f32> {
        options::on(Opt::Quick).then_some(BUTTON)
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, f: &Facts, _: bool) {
        g.icon('\u{E9E9}', r, 150, t.ink);
        if mic::muted(f) {
            mic::mark(g, r);
        }
    }

    fn label(&self, f: &Facts) -> String {
        let name = i18n::t("dock.modules.quick.quick_settings");
        if mic::muted(f) { format!("{name} · {}", i18n::t("dock.modules.quick.microphone_off")) } else { name.into() }
    }

    fn news(&mut self, n: &News) {
        if let News::Radios { bluetooth, .. } = n {
            self.bluetooth = *bluetooth;
        }
    }

    fn size(&self, _: &Facts) -> (f32, f32) {
        (W, 2.0 * PAD + HEAD + TILE_H + FOOT)
    }

    fn parts(&self, f: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let there = [self.bluetooth.is_some(), true, f.mic.is_some(), true];
        let tiles: Vec<usize> = (0..there.len()).filter(|i| there[*i]).collect();
        let w = (INNER + 8.0) / tiles.len() as f32;
        let mut z: Vec<(Rect, Hit)> = tiles.into_iter().enumerate().map(|(at, i)| (Rect::new(p.x + PAD + at as f32 * w, p.y + PAD + HEAD, w - 8.0, TILE_H), (TILE, i))).collect();
        z.push((foot(p, 0, 1), (SETTINGS, 0)));
        z
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, f: &Facts, p: Rect, parts: &[(Rect, Hit)], hover: Option<Hit>) {
        head(g, t, p, i18n::t("dock.modules.quick.quick_settings"));
        for (r, hit) in parts {
            let over = hover == Some(*hit);
            match *hit {
                (TILE, i) => self.tile(g, t, f, *r, i, over),
                _ => plate::button(g, t, *r, i18n::t("dock.modules.quick.bluetooth_devices"), over),
            }
        }
    }

    fn press(&mut self, hit: Hit, right: bool, f: &Facts) -> After {
        match hit {
            _ if right => {}
            (TILE, 0) => drop(self.radios.send(radios::Cmd::Bluetooth)),
            (TILE, 1) => sys::set_dark_mode(!f.dark),
            (TILE, 2) => drop(self.audio.send(audio::Cmd::Mic)),
            (TILE, _) => return After::Open("ms-settings:nightlight".into()),
            _ => return After::Open("ms-settings:bluetooth".into()),
        }
        After::Stay
    }
}
