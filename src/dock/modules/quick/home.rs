//! First page of quick settings: switches, volume and brightness.

use super::volume::Volume;
use super::*;
use crate::tile::{Bar, GAP, MORE as ARROW, OUTSIDE, TILE_H, Tile};
use crate::window::{self, WM_SETTINGS};
use crate::{audio, brightness, i18n, radios};
use std::sync::mpsc::Sender;

/// Leads to another page: its place in `Quick::all`.
pub const MORE: u8 = 0;
const SWITCH: u8 = 1;
/// A page of Windows' settings: its place in `PAGES`.
const OPEN: u8 = 2;
const SETTINGS: u8 = 3;
const LIGHT: u8 = 4;

const WIFI: usize = 0;
const BLUETOOTH: usize = 1;
const MICROPHONE: usize = 2;
const DARK: usize = 3;

const PAGES: [&str; 2] = ["ms-settings:bluetooth", "ms-settings:nightlight"];

const TILE_W: f32 = (INNER - GAP) / 2.0;
/// What the tiles take, with the space below them.
const TILES_H: f32 = 3.0 * (TILE_H + GAP);

pub struct Home {
    radios: Sender<radios::Cmd>,
    audio: Sender<audio::Cmd>,
    screen: Sender<brightness::Cmd>,
    volume: Volume,
    wifi: Option<bool>,
    /// The Wi-Fi network this computer is on.
    network: Option<String>,
    bluetooth: Option<bool>,
    /// None if the screen does not let its brightness be set: then it is not offered.
    light: Option<f32>,
}

/// A tile, what a press on it does and what one on the sign at its right end does.
type Spot<'a> = (Tile<'a>, Hit, Option<Hit>);

impl Home {
    pub fn new(w: &Wires) -> Self {
        let volume = Volume::new(w.audio.clone(), Some((MORE, SOUND)));
        Self { radios: w.radios.clone(), audio: w.audio.clone(), screen: w.brightness.clone(), volume, wifi: None, network: None, bluetooth: None, light: None }
    }

    fn tiles(&self, f: &Facts) -> [Spot<'_>; 6] {
        let switch = |icon, name, on: Option<bool>, end| Tile { icon, name, state: tile::state(on), on, there: on.is_some(), end };
        let plain = |icon, name, state, end| Tile { icon, name, state, on: None, there: true, end };
        let link = network::look(f.net);
        let mut wifi = switch('\u{E701}', "Wi-Fi", self.wifi, Some(ARROW));
        if let (Some(true), Some(name)) = (self.wifi, &self.network) {
            wifi.state = name;
        }
        let wifi = match self.wifi {
            Some(_) => (wifi, (SWITCH, WIFI), Some((MORE, NETWORK))),
            // Without Wi-Fi there is nothing to switch, only a connection to tell about.
            None => (plain(link.icon, i18n::t("dock.modules.network.network"), link.word, Some(ARROW)), (MORE, NETWORK), None),
        };
        [
            wifi,
            (switch('\u{E702}', "Bluetooth", self.bluetooth, Some(OUTSIDE)), (SWITCH, BLUETOOTH), Some((OPEN, 0))),
            (switch(mic::icon(f), i18n::t("dock.modules.quick.microphone"), f.mic.map(|muted| !muted), None), (SWITCH, MICROPHONE), None),
            (switch('\u{E708}', i18n::t("dock.modules.quick.dark_mode"), Some(f.dark), None), (SWITCH, DARK), None),
            // Windows does not tell whether it is on; its page is opened.
            (plain('\u{F08C}', i18n::t("perch.pages.controls.night_light"), i18n::t("dock.modules.quick.open_setting"), Some(OUTSIDE)), (OPEN, 1), None),
            (plain('\u{E713}', i18n::t("perch.pages.settings.settings"), "WinPerch", None), (SETTINGS, 0), None),
        ]
    }

    fn sound_card(p: Rect) -> Rect {
        Rect::new(p.x + PAD, p.y + PAD + TILES_H, INNER, tile::BAR_H)
    }

    fn light_card(p: Rect) -> Rect {
        let r = Self::sound_card(p);
        Rect { y: r.y + tile::BAR_H + GAP, ..r }
    }
}

fn place(p: Rect, i: usize) -> Rect {
    Rect::new(p.x + PAD + (i % 2) as f32 * (TILE_W + GAP), p.y + PAD + (i / 2) as f32 * (TILE_H + GAP), TILE_W, TILE_H)
}

impl Module for Home {
    fn name(&self) -> &'static str {
        "home"
    }

    fn width(&self, _: &Facts) -> Option<f32> {
        None
    }

    fn button(&self, _: &mut Gfx, _: &Theme, _: Rect, _: &Facts, _: bool) {}

    fn label(&self, _: &Facts, _: f32) -> String {
        String::new()
    }

    fn news(&mut self, n: &News) {
        match n {
            News::Radios { wifi, network, bluetooth } => (self.wifi, self.network, self.bluetooth) = (*wifi, network.clone(), *bluetooth),
            News::Brightness(v) => self.light = *v,
            _ => {}
        }
    }

    fn opened(&mut self) {
        let _ = self.screen.send(brightness::Cmd::Read);
    }

    fn size(&self, _: &Facts) -> (f32, f32) {
        let light = if self.light.is_some() { GAP + tile::BAR_H } else { 0.0 };
        (W, 2.0 * PAD + TILES_H + tile::BAR_H + light)
    }

    fn parts(&self, f: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let mut z = Vec::new();
        for (i, (_, hit, end)) in self.tiles(f).into_iter().enumerate().filter(|(_, s)| s.0.there) {
            let r = place(p, i);
            match end {
                Some(more) => z.extend([(tile::end(r), more), (Rect { w: r.w - tile::end(r).w, ..r }, hit)]),
                None => z.push((r, hit)),
            }
        }
        z.extend(self.volume.parts(Self::sound_card(p)));
        z.extend(self.light.map(|_| (tile::grip(Self::light_card(p), false), (LIGHT, 0))));
        z
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, f: &Facts, p: Rect, _: &[(Rect, Hit)], hover: Option<Hit>) {
        for (i, (k, hit, end)) in self.tiles(f).into_iter().enumerate() {
            tile::tile(g, t, place(p, i), &k, (k.there && hover == Some(hit), end.is_some() && hover == end));
        }
        self.volume.draw(g, t, f, Self::sound_card(p), hover);
        if self.light.is_some() {
            tile::bar(g, t, Self::light_card(p), &Bar { icon: '\u{E706}', value: self.light, none: "", button: false, more: false }, (false, false));
        }
    }

    fn tip(&self, hit: Hit) -> Option<String> {
        (hit == (OPEN, 0)).then(|| i18n::t("dock.modules.quick.bluetooth_devices").into())
    }

    fn press(&mut self, hit: Hit, right: bool, f: &Facts) -> After {
        match hit {
            _ if right => {}
            (SWITCH, WIFI) => drop(self.radios.send(radios::Cmd::Wifi)),
            (SWITCH, BLUETOOTH) => drop(self.radios.send(radios::Cmd::Bluetooth)),
            (SWITCH, MICROPHONE) => drop(self.audio.send(audio::Cmd::Mic)),
            (SWITCH, _) => sys::set_dark_mode(!f.dark),
            (OPEN, i) => return After::Open(PAGES[i].into()),
            (SETTINGS, _) => {
                // Tests must not reach a running WinPerch.
                if !cfg!(test) {
                    window::tell(crate::perch::CLASS, WM_SETTINGS, 0);
                }
                return After::Close;
            }
            _ => self.volume.press(hit),
        }
        After::Stay
    }

    fn slides(&self, hit: Hit) -> bool {
        hit.0 == LIGHT || Volume::holds(hit)
    }

    fn slide(&mut self, hit: Hit, v: f32, f: &mut Facts) {
        if hit.0 == LIGHT {
            self.light = Some(v);
            let _ = self.screen.send(brightness::Cmd::Set(v));
        } else {
            self.volume.set(v, f);
        }
    }

    /// News that came while dragging was skipped; a fresh one is requested.
    fn released(&self) {
        let _ = self.audio.send(audio::Cmd::Read);
    }
}