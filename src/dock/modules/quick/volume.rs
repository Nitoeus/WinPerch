//! The main volume: a card that is the same on two pages.

use super::*;
use crate::audio::Cmd;
use crate::theme::speaker_icon;
use crate::tile::Bar;
use std::sync::mpsc::Sender;

/// Kinds of its parts; those of the pages stay below them.
const MUTE: u8 = 100;
const LEVEL: u8 = 101;

pub struct Volume {
    audio: Sender<Cmd>,
    /// Where its arrow leads.
    more: Option<Hit>,
}

impl Volume {
    pub fn new(audio: Sender<Cmd>, more: Option<Hit>) -> Self {
        Self { audio, more }
    }

    pub fn parts(&self, r: Rect) -> impl Iterator<Item = (Rect, Hit)> {
        let own = [(tile::sign(r), (MUTE, 0)), (tile::grip(r, self.more.is_some()), (LEVEL, 0))];
        own.into_iter().chain(self.more.map(|to| (tile::arrow(r), to)))
    }

    pub fn draw(&self, g: &mut Gfx, t: &Theme, f: &Facts, r: Rect, hover: Option<Hit>) {
        let (level, muted) = f.sound;
        let bar = Bar { icon: speaker_icon(level, muted), value: Some(if muted { 0.0 } else { level }), none: "", button: true, more: self.more.is_some() };
        tile::bar(g, t, r, &bar, (hover == Some((MUTE, 0)), hover.is_some() && hover == self.more));
    }

    pub fn press(&self, hit: Hit) {
        if hit.0 == MUTE {
            let _ = self.audio.send(Cmd::Mute);
        }
    }

    pub fn holds(hit: Hit) -> bool {
        hit.0 == LEVEL
    }

    pub fn set(&self, v: f32, f: &mut Facts) {
        f.sound = (v, v <= 0.0);
        let _ = self.audio.send(Cmd::Level(v));
    }
}