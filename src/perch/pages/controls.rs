//! Quick settings: volume, brightness and toggles.

use super::*;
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

    fn height(&self, _: &Scene) -> f32 {
        260.0
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        if s.volume.is_some() {
            z.push((badge(CARDS[0]), Act::Mute));
            z.push((VOLUME, Act::Volume));
            z.push((MORE_SOUND, Act::Page(View::Mixer)));
        }
        if s.brightness.is_some() {
            z.push((BRIGHT, Act::Brightness));
        }
        z.extend(tiles(s).into_iter().enumerate().filter(|(_, t)| t.2.is_some()).map(|(i, t)| (tile(i), t.3)));
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        controls(g, s);
    }

    fn volume_bar(&self) -> Option<Rect> {
        Some(VOLUME)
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
            let v = part(BRIGHT, x);
            app.scene.brightness = Some(v);
            let _ = app.bright_tx.send(brightness::Cmd::Set(v));
        }
    }
}

const CARD_H: f32 = 84.0;
const CARDS: [Rect; 2] = [Rect::new(LEFT, TOP_Y, CARD_W, CARD_H), Rect::new(LEFT, 142.0, CARD_W, CARD_H)];
const VOLUME: Rect = Rect::new(LEFT + 16.0, 104.0, CARD_W - 32.0, 20.0);
pub const BRIGHT: Rect = Rect::new(LEFT + 16.0, 196.0, CARD_W - 32.0, 20.0);
/// The volume card's title opens the mixer.
const MORE_SOUND: Rect = Rect::new(LEFT + 46.0, 58.0, CARD_W - 54.0, 34.0);

fn tile(i: usize) -> Rect {
    const GAP: f32 = 8.0;
    const W: f32 = (INNER - CARD_W - 3.0 * GAP) / 3.0;
    Rect::new(LEFT + CARD_W + GAP + (i % 3) as f32 * (W + GAP), CARDS[i / 3].y, W, CARD_H)
}

/// Round icon at the top left of the card.
fn badge(card: Rect) -> Rect {
    Rect::new(card.x + 10.0, card.y + 10.0, 30.0, 30.0)
}

/// (icon, name, on or not — None if neither, action)
fn tiles(s: &Scene) -> [(char, &'static str, Option<bool>, Act); 6] {
    [
        ('\u{E701}', "Wi-Fi", s.wifi, Act::Wifi),
        ('\u{E702}', "Bluetooth", s.bluetooth, Act::Bluetooth),
        (if s.mic_muted == Some(false) { '\u{E720}' } else { '\u{EC54}' }, i18n::t("perch.pages.controls.microphone"), s.mic_muted.map(|m| !m), Act::Mic),
        ('\u{E708}', i18n::t("perch.pages.controls.dark_theme"), Some(s.dark), Act::Dark),
        ('\u{F08C}', i18n::t("perch.pages.controls.night_light"), Some(false), Act::Open("ms-settings:nightlight")),
        ('\u{E770}', i18n::t("perch.pages.controls.windows_settings"), Some(false), Act::Open("ms-settings:")),
    ]
}

fn controls(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    let volume = s.volume.map(|(l, m)| if m { 0.0 } else { l });
    let (level, muted) = s.volume.unwrap_or((0.0, true));
    let cards = [
        (speaker_icon(level, muted), i18n::t("perch.pages.controls.volume"), volume, VOLUME, i18n::t("perch.pages.controls.no_audio_device")),
        ('\u{E706}', i18n::t("perch.pages.controls.brightness"), s.brightness, BRIGHT, i18n::t("perch.pages.controls.not_available_on_this")),
    ];
    for (card, (icon, name, value, bar, none)) in CARDS.into_iter().zip(cards) {
        plate::card(g, t, card, R_LARGE);
        g.fill(badge(card), 15.0, t.veil.a(0.07));
        g.icon(icon, badge(card), 150, t.ink);
        let line = Rect::new(card.x + 50.0, card.y + 10.0, card.w - 64.0, 30.0);
        g.text(name, line, STRONG, t.ink);
        if bar.y == VOLUME.y && value.is_some() {
            plate::hover(g, t, MORE_SOUND, R_MEDIUM, s.hover == Some(Act::Page(View::Mixer)));
            // Small arrow: app volumes are here.
            let w = g.width(name, STRONG);
            g.icon('\u{E76C}', Rect::new(line.x + w + 4.0, line.y + 1.0, 14.0, line.h), 90, t.dim);
        }
        match value {
            Some(v) => {
                g.text(&percent(v), line, BODY.align(Align::Right), t.dim);
                slider(g, s, bar, v);
            }
            None => g.text(none, bar, SMALL, t.dim),
        }
    }
    let note = s.battery.map(|b| format!("{}  ·  {} {}", sys::date(), i18n::t("perch.pages.controls.battery"), percent(b.percent as f32 / 100.0))).unwrap_or_else(sys::date);
    g.text(&note, Rect::new(LEFT + 4.0, 232.0, CARD_W - 8.0, 20.0), SMALL, t.dim);
    for (i, (icon, name, on, act)) in tiles(s).into_iter().enumerate() {
        plate::tile(g, t, tile(i), (icon, name), on == Some(true), s.hover == Some(act), on.is_some());
    }
}
