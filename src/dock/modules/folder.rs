//! Panel of a folder on the dock: its name and the apps inside. It has no button of its own on the bar; it
//! opens from the folder's icon, and `Facts::folder` says which folder it is.

use super::{After, Facts, HEAD, Hit, Module, PAD, SMALL};
use crate::measure::R_SMALL;
use crate::apps::FOLDER_MOST;
use crate::gfx::{Align, Font, Gfx, Rect};
use crate::i18n;
use crate::theme::Theme;

pub const NAME: &str = "folder";

const CELL_W: f32 = 96.0;
const CELL_H: f32 = 74.0;
const ICON: f32 = 32.0;
pub const TITLE: Hit = (1, 0);
/// Font of the folder's name.
pub const STRONG: Font = super::TITLE;

pub struct Folder;

pub fn title_line(r: Rect) -> Rect {
    Rect::new(r.x + 8.0, r.y, r.w - 16.0, r.h)
}

fn count(f: &Facts) -> usize {
    f.folder.as_ref().map_or(0, |a| a.inside.len()).min(FOLDER_MOST)
}

fn columns(n: usize) -> usize {
    match n {
        0..=9 => 3,
        10..=16 => 4,
        _ => 6,
    }
}

impl Module for Folder {
    fn name(&self) -> &'static str {
        NAME
    }

    fn width(&self, _: &Facts) -> Option<f32> {
        None
    }

    fn button(&self, _: &mut Gfx, _: &Theme, _: Rect, _: &Facts, _: bool) {}

    fn label(&self, _: &Facts, _: f32) -> String {
        String::new()
    }

    fn size(&self, f: &Facts) -> (f32, f32) {
        let n = count(f).max(1);
        (columns(n) as f32 * CELL_W + 2.0 * PAD, HEAD + n.div_ceil(columns(n)) as f32 * CELL_H + 2.0 * PAD)
    }

    fn parts(&self, f: &Facts, p: Rect) -> Vec<(Rect, Hit)> {
        let n = count(f);
        let by = columns(n);
        let cell = |i: usize| Rect::new(p.x + PAD + (i % by) as f32 * CELL_W, p.y + PAD + HEAD + (i / by) as f32 * CELL_H, CELL_W, CELL_H);
        std::iter::once((Rect::new(p.x + PAD - 8.0, p.y + PAD - 3.0, p.w - 2.0 * PAD + 16.0, HEAD - 4.0), TITLE)).chain((0..n).map(|i| (cell(i), (0, i)))).collect()
    }

    fn draw(&self, g: &mut Gfx, t: &Theme, f: &Facts, _: Rect, parts: &[(Rect, Hit)], hover: Option<Hit>) {
        let Some(folder) = &f.folder else { return };
        for (r, hit) in parts {
            let over = hover == Some(*hit);
            if *hit == TITLE {
                let line = title_line(*r);
                let typed = f.naming.as_ref();
                if over || typed.is_some() {
                    g.fill(*r, R_SMALL, t.card());
                }
                match typed {
                    Some(n) => {
                        // The old name stays faint until something is typed.
                        if n.is_empty() {
                            g.text(&folder.name, line, STRONG, t.dim.a(0.6));
                        }
                        n.draw(g, line, STRONG, t.ink, Some(t.accent()));
                    }
                    None => g.text(&folder.name, line, STRONG, t.ink),
                }
                if over && typed.is_none() {
                    g.icon('\u{E70F}', Rect::new(r.x + r.w - 24.0, r.y, 16.0, r.h), 110, t.dim);
                }
                continue;
            }
            let Some(a) = folder.inside.get(hit.1) else { continue };
            super::lit(g, t, r.inset(2.0), 10.0, over);
            let at = Rect::new((r.x + (r.w - ICON) / 2.0).round(), r.y + 10.0, ICON, ICON);
            match &a.icon {
                Some(p) => g.image(p, at, 0.0),
                None => g.icon('\u{ECAA}', at, 220, t.dim),
            }
            g.text(&a.name, Rect::new(r.x + 4.0, r.y + 46.0, r.w - 8.0, 16.0), SMALL.align(Align::Center), t.ink);
            if !a.windows.is_empty() {
                g.fill(Rect::new(r.x + r.w / 2.0 - 3.0, r.y + r.h - 8.0, 6.0, 3.0), 1.5, t.dim);
            }
        }
    }

    fn tip(&self, hit: Hit) -> Option<String> {
        (hit == TITLE).then(|| i18n::t("dock.modules.folder.rename").into())
    }

    fn press(&mut self, hit: Hit, right: bool, f: &Facts) -> After {
        if hit == TITLE {
            return if right { After::Stay } else { After::Rename };
        }
        match f.folder.as_ref().and_then(|a| a.inside.get(hit.1)) {
            Some(a) if right => After::Menu(a.target.clone()),
            Some(a) => After::App(a.target.clone()),
            None => After::Stay,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{place, tests::{MOST, facts}};
    use super::*;
    use crate::apps::App;

    #[test]
    fn a_full_folder_fits() {
        for n in [0, 1, 9, 10, 17, FOLDER_MOST, FOLDER_MOST + 5] {
            let app = |i: usize| App { target: i.to_string(), name: i.to_string(), ..App::default() };
            let mut f = facts(true);
            f.folder = Some(App { inside: (0..n).map(app).collect(), ..App::default() });
            let mut m = Folder;
            let p = place(m.size(&f), 600.0, 600.0, 1280.0);
            assert!(p.h <= MOST, "{n} {}", p.h);
            let parts = m.parts(&f, p);
            assert_eq!(parts.len(), n.min(FOLDER_MOST) + 1);
            assert!(parts.iter().all(|(r, _)| r.x >= p.x && r.x + r.w <= p.x + p.w && r.y >= p.y && r.y + r.h <= p.y + p.h), "{n}");
            assert!(n == 0 || matches!(m.press((0, 0), false, &f), After::App(t) if t == "0"));
        }
    }
}
