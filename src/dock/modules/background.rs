//! Background apps: the arrow button and the icon panel.

use super::{After, Facts, Hit, Module, SMALL};
use crate::gfx::{Align, Gfx, Rect};
use crate::service::News;
use crate::i18n;
use crate::theme::Theme;
use crate::tray::{self, Click, Icon};
use std::time::Instant;
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::GetDoubleClickTime;
use windows::Win32::UI::WindowsAndMessaging::GetCursorPos;

pub const NAME: &str = "background";

const COLUMNS: usize = 8;
const CELL: f32 = 32.0;
/// Only icons are here, so it is closer to the edge than in the other panels.
const PAD: f32 = 8.0;
/// Room for the line shown when there are no icons.
const EMPTY_W: f32 = 200.0;
const ICON: f32 = 14.0;
/// More does not fit on the canvas.
const MOST: usize = COLUMNS * 10;

#[derive(Default)]
pub struct Background {
    icons: Vec<Icon>,
    last: Option<(usize, Instant)>,
}

impl Module for Background {
    fn name(&self) -> &'static str {
        NAME
    }

    fn main_only(&self) -> bool {
        true
    }

    fn width(&self, _: &Facts) -> Option<f32> {
        Some(26.0)
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, _: &Facts, open: bool) {
        g.icon(if open { '\u{E70D}' } else { '\u{E70E}' }, r, 120, t.ink);
    }

    fn label(&self, _: &Facts, _: f32) -> String {
        i18n::t("dock.modules.background.background_apps").into()
    }

    fn news(&mut self, n: &News) {
        if let News::Tray(icons) = n {
            self.icons = icons.iter().take(MOST).cloned().collect();
        }
    }

    fn opened(&mut self) {
        tray::refresh();
    }

    fn size(&self, _: &Facts) -> (f32, f32) {
        let n = self.icons.len();
        let w = if n == 0 { EMPTY_W } else { n.min(COLUMNS) as f32 * CELL + 2.0 * PAD };
        (w, n.div_ceil(COLUMNS).max(1) as f32 * CELL + 2.0 * PAD)
    }

    fn parts(&self, _: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let cell = |i: usize| Rect::new(p.x + PAD + (i % COLUMNS) as f32 * CELL, p.y + PAD + (i / COLUMNS) as f32 * CELL, CELL, CELL);
        (0..self.icons.len()).map(|i| (cell(i), (0, i))).collect()
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, _: &Facts, p: Rect, parts: &[(Rect, Hit)], hover: Option<Hit>) {
        if self.icons.is_empty() {
            g.text(i18n::t("dock.modules.background.no_background_apps"), Rect { y: p.y + PAD, h: CELL, ..p }, SMALL.align(Align::Center), t.dim);
        }
        for (r, hit) in parts {
            super::lit(g, t, r.inset(2.0), 8.0, hover == Some(*hit));
            if let Some(p) = &self.icons[hit.1].image {
                let side = (p.w as f32).min(ICON);
                let x = (r.x + (r.w - side) / 2.0).round();
                let y = (r.y + (r.h - side) / 2.0).round();
                g.image(p, Rect::new(x, y, side, side), 0.0);
            }
        }
    }

    fn tip(&self, hit: Hit) -> Option<String> {
        self.icons.get(hit.1)?.tip.lines().next().filter(|t| !t.is_empty()).map(String::from)
    }

    fn press(&mut self, (_, i): Hit, right: bool, _: &Facts) -> After {
        let Some(icon) = self.icons.get(i) else { return After::Stay };
        let twice = self.last.take().is_some_and(|(n, at)| n == i && at.elapsed().as_millis() < unsafe { GetDoubleClickTime() } as u128);
        let click = match (right, twice) {
            (true, _) => Click::Right,
            (_, true) => Click::Double,
            _ => Click::Left,
        };
        if click == Click::Left {
            self.last = Some((i, Instant::now()));
        }
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        icon.click(click, p);
        After::Stay
    }
}
