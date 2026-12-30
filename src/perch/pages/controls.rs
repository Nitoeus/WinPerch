//! Quick settings: toggles, volume and brightness.

use super::*;
use crate::tile::{self, BAR_H, Bar, GAP, OUTSIDE, TILE_H, Tile};
use crate::{audio, brightness, radios};

pub struct Controls;

impl Page for Controls {
    fn view(&self) -> View {
        View::Controls
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.controls.controls")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{E9E9}')
    }

    fn height(&self, s: &Scene) -> f32 {
        SOUND.y + SOUND.h + if s.battery.is_some() { 34.0 } else { PAD }
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        if s.volume.is_some() {
            z.extend([(tile::sign(SOUND), Act::Mute), (tile::arrow(SOUND), Act::Page(View::Mixer)), (tile::grip(SOUND, true), Act::Volume)]);
        }
        if s.brightness.is_some() {
            z.push((tile::grip(LIGHT, false), Act::Brightness));
        }
        z.extend(tiles(s).into_iter().enumerate().filter(|(_, (k, _))| k.there).map(|(i, (_, act))| (place(i), act)));
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        controls(g, s);
    }

    fn volume_bar(&self) -> Option<Rect> {
        Some(tile::line(SOUND, true))
    }

    fn opened(&self, app: &mut App) {
        let _ = app.bright_tx.send(brightness::Cmd::Read);
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        match act {
            Act::Mic => drop(app.audio_tx.send(audio::Cmd::Mic)),
            Act::Wifi => drop(app.radio_tx.send(radios::Cmd::Wifi)),
            Act::Bluetooth => drop(app.radio_tx.send(radios::Cmd::Bluetooth)),
            Act::Dark => {
                app.scene.dark = !app.scene.dark;
                sys::set_dark_mode(app.scene.dark);
                app.dirty = true;
            }
            _ => return false,
        }
        true
    }

    fn drag(&self, app: &mut App, act: Act, x: f32) {
        if act == Act::Brightness {
            let v = part(tile::line(LIGHT, false), x);
            app.scene.brightness = Some(v);
            let _ = app.bright_tx.send(brightness::Cmd::Set(v));
        }
    }
}

const BARS_Y: f32 = TOP_Y + 2.0 * (TILE_H + GAP);
const BAR_W: f32 = (INNER - GAP) / 2.0;
const SOUND: Rect = Rect::new(LEFT, BARS_Y, BAR_W, BAR_H);
const LIGHT: Rect = Rect::new(LEFT + BAR_W + GAP, BARS_Y, BAR_W, BAR_H);

fn place(i: usize) -> Rect {
    const W: f32 = (INNER - 2.0 * GAP) / 3.0;
    Rect::new(LEFT + (i % 3) as f32 * (W + GAP), TOP_Y + (i / 3) as f32 * (TILE_H + GAP), W, TILE_H)
}

fn tiles(s: &Scene) -> [(Tile<'_>, Act); 6] {
    let switch = |icon, name, on: Option<bool>| Tile { icon, name, state: tile::state(on), on, there: on.is_some(), end: None };
    // Windows does not tell whether the night light is on.
    let outside = |icon, name| Tile { icon, name, state: i18n::t("common.open_in_windows"), on: None, there: true, end: Some(OUTSIDE) };
    let mut wifi = switch('\u{E701}', "Wi-Fi", s.wifi);
    if let (Some(true), Some(name)) = (s.wifi, &s.network) {
        wifi.state = name;
    }
    [
        (wifi, Act::Wifi),
        (switch('\u{E702}', "Bluetooth", s.bluetooth), Act::Bluetooth),
        (switch(if s.mic_muted == Some(true) { '\u{EC54}' } else { '\u{E720}' }, i18n::t("perch.pages.controls.microphone"), s.mic_muted.map(|m| !m)), Act::Mic),
        (switch('\u{E708}', i18n::t("perch.pages.controls.dark_theme"), Some(s.dark)), Act::Dark),
        (outside('\u{F08C}', i18n::t("perch.pages.controls.night_light")), Act::Open("ms-settings:nightlight")),
        (outside('\u{E770}', i18n::t("perch.pages.settings.settings")), Act::Open("ms-settings:")),
    ]
}

fn controls(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    for (i, (k, act)) in tiles(s).into_iter().enumerate() {
        tile::tile(g, t, place(i), &k, (s.hover == Some(act), false));
    }
    let (level, muted) = s.volume.unwrap_or((0.0, true));
    let there = s.volume.is_some();
    let sound = Bar { icon: speaker_icon(level, muted), value: s.volume.map(|(l, m)| if m { 0.0 } else { l }), none: i18n::t("perch.pages.controls.no_audio_device"), button: there, more: true };
    tile::bar(g, t, SOUND, &sound, (s.hover == Some(Act::Mute), s.hover == Some(Act::Page(View::Mixer))));
    let light = Bar { icon: '\u{E706}', value: s.brightness, none: i18n::t("perch.pages.controls.not_available_on_this"), button: false, more: false };
    tile::bar(g, t, LIGHT, &light, (false, false));
    if let Some(b) = s.battery {
        let text = format!("{} {}", i18n::t("perch.pages.controls.battery"), percent(b.percent as f32 / 100.0));
        g.text(&text, Rect::new(LEFT + 4.0, SOUND.y + SOUND.h + 7.0, INNER - 8.0, 18.0), SMALL.align(Align::Center), t.dim);
    }
}
