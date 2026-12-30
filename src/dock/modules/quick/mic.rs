//! Microphone: its sign on the button, with a mark while it is muted.

use super::*;
use crate::audio::Cmd;
use crate::i18n;
use std::sync::mpsc::Sender;

pub struct Mic(Sender<Cmd>);

impl Mic {
    pub fn new(w: &Wires) -> Self {
        Self(w.audio.clone())
    }
}

pub fn icon(f: &Facts) -> char {
    if f.mic == Some(true) { '\u{EC54}' } else { '\u{E720}' }
}

impl Module for Mic {
    fn name(&self) -> &'static str {
        "microphone"
    }

    fn width(&self, f: &Facts) -> Option<f32> {
        f.mic.map(|_| SIGN)
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, f: &Facts, _: bool) {
        const DOT: f32 = 7.0;
        g.icon(icon(f), r, 150, t.ink);
        if f.mic == Some(true) {
            g.fill(Rect::new(r.x + r.w / 2.0 + 4.0, r.y + r.h / 2.0 - 11.0, DOT, DOT), DOT / 2.0, RED);
        }
    }

    fn label(&self, f: &Facts, _: f32) -> String {
        format!("{} · {}", i18n::t("dock.modules.quick.microphone"), tile::state(f.mic.map(|muted| !muted)))
    }

    fn right_click(&self, _: &Facts, _: f32) -> bool {
        let _ = self.0.send(Cmd::Mic);
        true
    }
}