//! The boxes that show, hide and order the tabs of the perch.

use super::layout::{BODY, TITLE_H};
use super::*;

/// Pages that have a tab; settings is always visible.
pub fn tab_pages() -> impl Iterator<Item = (View, char, &'static str)> {
    movable().filter_map(|p| Some((p.view(), p.icon()?, p.name())))
}

pub fn tab_chip(i: usize) -> Rect {
    const W: f32 = (BODY.w - 8.0) / 2.0;
    Rect::new(BODY.x + (i % 2) as f32 * (W + 8.0), BODY.y + TITLE_H + 4.0 + (i / 2) as f32 * 48.0, W, 40.0)
}

/// Position of the held box; does not leave the panel.
fn lifted(l: &Lift) -> Rect {
    let r = tab_chip(0);
    Rect::new((l.at.0 - l.grab.0).clamp(BODY.x, BODY.x + BODY.w - r.w), (l.at.1 - l.grab.1).clamp(BODY.y, BODY.y + BODY.h - r.h), r.w, r.h)
}

/// Closest slot to the held box.
fn slot_at(r: Rect, n: usize) -> usize {
    let far = |i: usize| (tab_chip(i).x - r.x).powi(2) + (tab_chip(i).y - r.y).powi(2);
    (0..n).min_by(|a, b| far(*a).total_cmp(&far(*b))).unwrap_or(0)
}

/// Box pressed: lifts after moving a little and moves to where it goes over.
pub fn lift(s: &mut Scene, v: View, at: (f32, f32)) {
    let Some(i) = tab_pages().position(|p| p.0 == v) else { return };
    let l = s.lift.get_or_insert_with(|| {
        let r = tab_chip(i);
        Lift { view: v, grab: (at.0 - r.x, at.1 - r.y), from: at, at, moved: false }
    });
    l.at = at;
    l.moved |= (at.0 - l.from.0).hypot(at.1 - l.from.1) > 6.0;
    if l.moved {
        let to = slot_at(lifted(l), tab_pages().count());
        if to != i {
            move_tab(v, to);
        }
    }
}

/// Tabs to show on the perch.
pub fn tab_grid(g: &mut Gfx, s: &Scene, t: &Theme) {
    g.text(i18n::t("perch.pages.settings.click_to_show_or"), Rect::new(BODY.x + 2.0, BODY.y, BODY.w - 4.0, TITLE_H), CAPTION, t.dim);
    let held = s.lift.as_ref().filter(|l| l.moved);
    let mut top = None;
    for (i, page) in tab_pages().enumerate() {
        if held.is_some_and(|l| l.view == page.0) {
            // The gap it goes back to.
            g.fill(tab_chip(i), R_MEDIUM, t.veil.a(0.03));
            top = Some(page);
        } else {
            tab_card(g, s, t, tab_chip(i), page);
        }
    }
    // The held one passes over the others.
    if let (Some(l), Some(page)) = (held, top) {
        let r = lifted(l);
        g.fill(r, R_MEDIUM, t.surface);
        tab_card(g, s, t, r, page);
        plate::chosen(g, t, r, R_MEDIUM);
    }
}

fn tab_card(g: &mut Gfx, s: &Scene, t: &Theme, r: Rect, (v, icon, name): (View, char, &str)) {
    let on = tab_on(v);
    if on {
        card(g, t, r, R_MEDIUM);
    } else {
        g.fill(r, R_MEDIUM, t.veil.a(0.03));
    }
    plate::hover(g, t, r, R_MEDIUM, s.hover == Some(Act::Tab(v)));
    g.icon(icon, Rect::new(r.x + 10.0, r.y, 22.0, r.h), 145, if on { s.accent() } else { t.dim.a(0.5) });
    g.text(name, Rect::new(r.x + 40.0, r.y, r.w - 70.0, r.h), SMALL, if on { t.ink } else { t.dim.a(0.6) });
    if on {
        g.icon('\u{E73E}', Rect::new(r.x + r.w - 30.0, r.y, 20.0, r.h), 105, t.dim);
    }
}
