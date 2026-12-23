//! Programs that come with WinPerch, a click away.

use super::*;
use crate::i18n;
use crate::image::Pixels;
use crate::options::{self, Opt};
use crate::own::{self, Own};
use std::sync::Arc;

const BY: usize = 3;
/// Narrower than the other panels: there is little in it.
const WIDTH: f32 = 300.0;
const CELL_W: f32 = (WIDTH - 2.0 * PAD) / BY as f32;
const CELL_H: f32 = 69.0;
const ICON: f32 = 32.0;
/// Enough for the icon on a screen at 200%.
const SIDE: u32 = 64;

#[derive(Default)]
pub struct Tools {
    icons: Vec<Option<Arc<Pixels>>>,
}

impl Module for Tools {
    fn name(&self) -> &'static str {
        "tools"
    }

    fn width(&self, _: &Facts) -> Option<f32> {
        options::on(Opt::Tools).then_some(BUTTON)
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, _: &Facts, _: bool) {
        g.icon('\u{E74C}', r, 150, t.ink);
    }

    fn label(&self, _: &Facts) -> String {
        i18n::t("dock.modules.tools.apps").into()
    }

    fn opened(&mut self) {
        if self.icons.is_empty() {
            self.icons = own::ALL.map(|o| o.icon(SIDE)).into();
        }
    }

    fn size(&self, _: &Facts) -> (f32, f32) {
        (WIDTH, 2.0 * PAD + HEAD + own::ALL.len().div_ceil(BY) as f32 * CELL_H - 4.0)
    }

    fn parts(&self, _: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let cell = |i: usize| Rect::new(p.x + PAD + (i % BY) as f32 * CELL_W, p.y + PAD + HEAD + (i / BY) as f32 * CELL_H, CELL_W, CELL_H);
        (0..own::ALL.len()).map(|i| (cell(i), (0, i))).collect()
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, _: &Facts, p: Rect, parts: &[(Rect, Hit)], hover: Option<Hit>) {
        head(g, t, p, i18n::t("dock.modules.tools.apps"));
        for (r, hit) in parts {
            let Some(own) = own::ALL.get(hit.1) else { continue };
            lit(g, t, r.inset(2.0), R_MEDIUM, hover == Some(*hit));
            if let Some(Some(icon)) = self.icons.get(hit.1) {
                g.image(icon, Rect::new((r.x + (r.w - ICON) / 2.0).round(), r.y + 9.0, ICON, ICON), 0.0);
            }
            g.text(own.name(), Rect::new(r.x, r.y + 46.0, r.w, 16.0), TINY.align(Align::Center), t.ink);
        }
    }

    fn press(&mut self, hit: Hit, right: bool, _: &Facts) -> After {
        match own::ALL.get(hit.1).copied().map(Own::target) {
            Some(target) if !right => After::Open(target.into()),
            _ => After::Stay,
        }
    }
}
