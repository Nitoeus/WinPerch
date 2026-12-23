//! Preview in the settings of the sound bars: a piece of dock with a made-up song playing on it.

use super::settings::layout;
use super::*;
use crate::bands;
use crate::dock::wave::look::{Look, TALLEST, song};
use crate::perch::T_WAVE;
use crate::options::{self, Opt};

/// Time between two pictures.
const FRAME_MS: u32 = 33;
const DOCK_H: f32 = 12.0;
/// Card of the preview, at the top of the section.
pub const HEIGHT: f32 = TALLEST + DOCK_H + 20.0;

pub fn draw(g: &mut Gfx, s: &Scene, t: &Theme) {
    let r = Rect { h: HEIGHT, ..layout::BODY };
    card(g, t, r, R_LARGE);
    let dock = Rect::new(r.x + layout::SIDE, r.y + 10.0 + TALLEST, r.w - 2.0 * layout::SIDE, DOCK_H);
    g.fill(dock, R_SMALL / 2.0, t.veil.a(0.16));
    if !options::on(Opt::Wave) {
        return;
    }
    if !sys::animated() {
        let r = Rect::new(dock.x, dock.y - 28.0, dock.w, 18.0);
        return g.text(i18n::t("perch.pages.wave.needs_animation"), r, SMALL.align(Align::Center), t.dim);
    }
    Look::now().draw(g, t, dock, R_SMALL / 2.0, &s.song);
}

impl App {
    /// Plays the preview while its section is open.
    pub(in crate::perch) fn play_preview(&mut self) {
        let open = self.scene.view == View::Settings && self.scene.section == Section::Wave;
        if !open || !options::on(Opt::Wave) || !sys::animated() {
            return self.stop_timer(T_WAVE);
        }
        let dt = FRAME_MS as f32 / 1000.0;
        self.scene.song_at += dt;
        let to = song(self.scene.song_at);
        self.scene.song.iter_mut().zip(to).for_each(|(v, to)| *v = bands::follow(*v, to, dt));
        self.dirty = true;
        self.timer(T_WAVE, FRAME_MS);
    }
}
