//! App volumes and output device; a subpage of quick settings.

use super::*;
use crate::audio;

pub struct Mixer;

impl Page for Mixer {
    fn view(&self) -> View {
        View::Mixer
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.mixer.mixer")
    }

    fn icon(&self) -> Option<char> {
        None
    }

    fn height(&self, s: &Scene) -> f32 {
        let rows = (1 + s.rows().clamp(1, ROWS)).max(s.mixer.devices.len().min(ROWS + 1)).max(4);
        MIX_Y + rows as f32 * ROW + 14.0
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        if s.volume.is_some() {
            z.extend([(mix_icon(0), Act::Mute), (grip(mix_bar(0)), Act::Volume)]);
        }
        z.extend((0..s.mixer.devices.len().min(ROWS + 1)).map(|i| (device_row(i), Act::Device(i))));
        z.extend(s.shown().flat_map(|(at, i)| [(mix_icon(at + 1), Act::AppMute(i)), (grip(mix_bar(at + 1)), Act::AppVolume(i))]));
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        mixer(g, s);
    }

    fn tab(&self) -> View {
        View::Controls
    }

    fn volume_bar(&self) -> Option<Rect> {
        Some(mix_bar(0))
    }

    fn rows(&self, s: &Scene) -> Option<usize> {
        Some(s.mixer.apps.len())
    }

    fn opened(&self, app: &mut App) {
        others::watch(app.hwnd, others::MIXER, true);
        let _ = app.audio_tx.send(audio::Cmd::Watch(true));
    }

    fn closed(&self, app: &mut App) {
        if others::watch(app.hwnd, others::MIXER, false) {
            let _ = app.audio_tx.send(audio::Cmd::Watch(false));
        }
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        let cmd = match act {
            Act::Device(i) => app.scene.mixer.devices.get(i).filter(|d| !d.on).map(|d| audio::Cmd::Use(d.id.clone())),
            Act::AppMute(i) => app.scene.mixer.apps.get(i).map(|a| audio::Cmd::AppMute(a.key.clone())),
            _ => return false,
        };
        if let Some(c) = cmd {
            let _ = app.audio_tx.send(c);
        }
        true
    }

    fn drag(&self, app: &mut App, act: Act, x: f32) {
        let Act::AppVolume(i) = act else { return };
        let v = part(app_bar(&app.scene, i), x);
        if let Some(a) = app.scene.mixer.apps.get_mut(i) {
            (a.level, a.muted) = (v, false);
            let _ = app.audio_tx.send(audio::Cmd::AppLevel(a.key.clone(), v));
        }
    }

    /// Lists that came while dragging were skipped; a fresh one is requested.
    fn dropped(&self, app: &mut App, act: Act) {
        if let Act::AppVolume(_) = act {
            let _ = app.audio_tx.send(audio::Cmd::Watch(app.scene.view == View::Mixer));
        }
    }
}

const MIX_Y: f32 = TOP_Y;
const MIX_X: f32 = LEFT + CARD_W + 16.0;
const MIX_W: f32 = INNER - CARD_W - 16.0;

fn device_row(i: usize) -> Rect {
    Rect::new(LEFT, MIX_Y + i as f32 * ROW, CARD_W, ROW - 6.0)
}

/// Mixer row: 0 master volume, then apps.
fn mix_row(at: usize) -> Rect {
    Rect::new(MIX_X, MIX_Y + at as f32 * ROW, MIX_W, ROW)
}

fn mix_icon(at: usize) -> Rect {
    let r = mix_row(at);
    Rect::new(r.x, r.y + 5.0, 32.0, 32.0)
}

fn mix_bar(at: usize) -> Rect {
    let r = mix_row(at);
    Rect::new(r.x + 43.0, r.y + 20.0, r.w - 48.0, 20.0)
}

pub fn app_bar(s: &Scene, i: usize) -> Rect {
    mix_bar(1 + i.saturating_sub(s.top))
}

/// Output devices on the left, master volume and apps on the right.
fn mixer(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    for (i, d) in s.mixer.devices.iter().take(ROWS + 1).enumerate() {
        let r = device_row(i);
        if d.on {
            plate::chosen_of(g, t, "devices", r, R_MEDIUM);
        } else {
            card(g, t, r, R_MEDIUM);
        }
        plate::hover(g, t, r, R_MEDIUM, s.hover == Some(Act::Device(i)));
        g.icon('\u{E7F5}', Rect::new(r.x + 8.0, r.y, 24.0, r.h), 150, if d.on { s.accent() } else { t.ink });
        g.text(&d.name, Rect::new(r.x + 40.0, r.y, r.w - 50.0, r.h), SMALL, t.ink);
    }
    let line = |at: usize| {
        let r = mix_row(at);
        Rect::new(r.x + 42.0, r.y + 3.0, r.w - 46.0, 18.0)
    };
    let note = |level: f32, muted: bool| if muted { i18n::t("perch.pages.mixer.muted").to_string() } else { percent(level) };
    let name = NAME;
    if let Some((level, muted)) = s.volume {
        plate::hover(g, t, mix_icon(0), R_SMALL, s.hover == Some(Act::Mute));
        g.icon(speaker_icon(level, muted), mix_icon(0), 170, t.ink);
        g.text(i18n::t("perch.pages.mixer.main_volume"), line(0), name, t.ink);
        g.text(&note(level, muted), line(0), TINY.align(Align::Right), t.dim);
        slider(g, s, mix_bar(0), if muted { 0.0 } else { level });
    }
    if s.mixer.apps.is_empty() {
        return g.text(i18n::t("perch.pages.mixer.no_app_is_playing"), mix_row(1), SMALL.align(Align::Center), t.dim);
    }
    for (at, i) in s.shown() {
        let (a, r) = (&s.mixer.apps[i], mix_icon(at + 1));
        plate::hover(g, t, r, R_SMALL, s.hover == Some(Act::AppMute(i)));
        let fade = g.alpha;
        g.alpha = fade * if a.muted { 0.35 } else { 1.0 };
        match &a.icon {
            Some(p) => g.image(p, Rect::new(r.x + 5.0, r.y + 5.0, 22.0, 22.0), 0.0),
            None => g.icon('\u{E770}', r, 160, t.ink),
        }
        g.alpha = fade;
        let l = line(at + 1);
        g.text(&a.name, Rect::new(l.x, l.y, l.w - 48.0, l.h), name, if a.muted { t.dim } else { t.ink });
        g.text(&note(a.level, a.muted), l, TINY.align(Align::Right), t.dim);
        slider(g, s, mix_bar(at + 1), if a.muted { 0.0 } else { a.level });
    }
    let n = s.rows();
    if n > ROWS {
        let all = ROWS as f32 * ROW - 12.0;
        let r = mix_row(1);
        g.fill(Rect::new(r.x + r.w + 5.0, r.y + 6.0 + all * s.top as f32 / n as f32, 3.0, all * ROWS as f32 / n as f32), 1.5, t.veil.a(0.25));
    }
}
