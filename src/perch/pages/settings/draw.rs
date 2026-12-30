//! Drawing of the settings. Does not change state.

use super::layout::*;
use super::rows::{Control, Line, groups};
use super::*;

pub fn settings(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    sections(g, s, t);
    // The section comes up from below or down from above, as it stands in the list.
    let (k, side) = glide::turn("section", s.section as i32);
    let whole = g.alpha;
    g.alpha = whole * glide::shown(k);
    glide::scope(("section", s.section as i32));
    g.shifted(0.0, side * 14.0 * (1.0 - k), |g| section(g, s, t));
    g.alpha = whole;
}

fn section(g: &mut Gfx, s: &Scene, t: &Theme) {
    head(g, s, t);
    if s.section == Section::Wave {
        wave::draw(g, s, t);
    }
    if let Some(p) = &s.tint {
        return tint::draw(g, s, p);
    }
    match s.section {
        Section::Look => return look::draw(g, s),
        Section::Tabs => return tabs::tab_grid(g, s, t),
        _ => {}
    }
    let (view, l) = (view(s.section), laid(s, groups(s)));
    let left = l.high - view.h - l.gone;
    // Wider than the cards: their shadow is not cut. What goes on beyond the edge fades.
    g.push_soft(Rect::new(view.x - 4.0, view.y - 2.0, view.w + 8.0, view.h + 4.0), l.gone.clamp(0.0, 14.0), left.clamp(0.0, 20.0));
    for (r, title) in &l.titles {
        g.text(title, *r, CAPTION, t.dim);
    }
    l.cards.iter().for_each(|r| card(g, t, *r, R_LARGE));
    for (r, line) in &l.rows {
        if !l.cards.iter().any(|c| c.y == r.y) {
            split(g, t, *r);
        }
        row(g, s, t, *r, line);
    }
    g.pop_clip();
    if l.high > view.h {
        let k = view.h / l.high;
        g.fill(Rect::new(view.x + view.w + 4.0, view.y + l.gone * k, 3.0, view.h * k), 1.5, t.veil.a(0.25));
    }
}

/// Thin line above a row, inside its card.
pub fn split(g: &mut Gfx, t: &Theme, r: Rect) {
    g.fill(Rect::new(r.x + SIDE, r.y, r.w - 2.0 * SIDE, 1.0), 0.0, t.veil.a(0.07));
}

fn section_name(s: Section) -> (char, &'static str) {
    match s {
        Section::Look => ('\u{E790}', i18n::t("perch.pages.settings.look")),
        Section::Perch => ('\u{E75B}', i18n::t("perch.pages.settings.perch")),
        Section::Popups => ('\u{E91C}', i18n::t("perch.pages.settings.popups")),
        Section::Tabs => ('\u{E8A9}', i18n::t("perch.pages.settings.tabs")),
        Section::Dock => ('\u{E90E}', "Dock"),
        Section::Wave => ('\u{E8D6}', i18n::t("perch.pages.settings.sound_bars")),
        Section::Screens => ('\u{E7F4}', i18n::t("perch.pages.settings.displays")),
        Section::Defaults => ('\u{E8FB}', i18n::t("perch.pages.settings.defaults")),
        Section::General => ('\u{E713}', i18n::t("perch.pages.settings.general")),
    }
}

fn sections(g: &mut Gfx, s: &Scene, t: &Theme) {
    let Nav { titles, items } = nav();
    let names = ["", i18n::t("perch.pages.settings.perch"), "Dock", i18n::t("perch.pages.settings.system")];
    for (r, i) in titles {
        g.text(names[i], r, CAPTION, t.dim);
    }
    for (r, n) in items {
        let ((icon, name), here) = (section_name(n), s.section == n);
        if here {
            plate::chosen_of(g, t, "sections", r, R_MEDIUM);
        } else {
            plate::hover(g, t, r, R_MEDIUM, s.hover == Some(Act::Section(n)));
        }
        g.icon(icon, Rect::new(r.x + 10.0, r.y, 22.0, r.h), 145, if here { s.accent() } else { t.dim });
        g.text(name, Rect::new(r.x + 40.0, r.y, r.w - 44.0, r.h), if here { HEADING } else { NAME }, if here { t.ink } else { t.dim });
    }
}

/// Name of the section and, where there is something to put back, the button for it.
fn head(g: &mut Gfx, s: &Scene, t: &Theme) {
    g.text(section_name(s.section).1, head_title(), TITLE, t.ink);
    let Some((act, name, stays)) = put_back(s.section) else { return };
    let over = s.hover == Some(act);
    plate::button(g, t, head_button(), name, over);
    if over {
        g.text(stays, head_note(), TINY.align(Align::Right), t.dim);
    }
}

/// The button's action, its text and what it does not touch.
pub fn put_back(s: Section) -> Option<(Act, &'static str, &'static str)> {
    match s {
        Section::Look => Some((Act::ResetLook, i18n::t("perch.pages.settings.reset_look"), "")),
        Section::General => Some((Act::ResetOptions, i18n::t("perch.pages.settings.reset_options"), i18n::t("perch.pages.settings.look_and_displays_stay"))),
        _ => None,
    }
}

fn row(g: &mut Gfx, s: &Scene, t: &Theme, r: Rect, l: &Line) {
    let whole = g.alpha;
    g.alpha = whole * (0.4 + 0.6 * glide::on(("live", glide::spot(r)), l.on, glide::CROSS));
    let w = match &l.control {
        Control::Switch(..) => 36.0,
        Control::Pick(all) => tray(r, all.len()).w,
        // The pictures stand below the title.
        Control::Show(..) => 0.0,
        Control::Button(..) => 96.0,
    };
    let text = Rect::new(r.x + SIDE, r.y, r.w - 2.0 * SIDE - w - 8.0, if l.rows() > 1 { 26.0 } else { r.h });
    if l.note.is_empty() {
        g.text(&l.title, text, NAME, t.ink);
    } else {
        g.text(&l.title, Rect::new(text.x, r.y + 3.0, text.w, 18.0), NAME, t.ink);
        g.text(&l.note, Rect::new(text.x, r.y + 20.0, text.w, 16.0), SMALL, t.dim);
    }
    let over = |act: &Act| s.hover == Some(*act);
    match &l.control {
        Control::Switch(on, act) => plate::switch(g, t, right(r, 36.0, 20.0), *on, over(act)),
        Control::Pick(all) => {
            g.fill(tray(r, all.len()), R_MEDIUM, t.veil.a(0.06));
            for (i, (name, picked, act)) in all.iter().enumerate() {
                plate::choice(g, t, pill(r, all.len(), i), name, *picked, over(act));
            }
        }
        Control::Show(all, sketch) => {
            for (i, (name, picked, act)) in all.iter().enumerate() {
                sketch::choice(g, t, picture(r, all.len(), i), name, (*picked, over(act)), |g, screen| sketch(g, t, screen, i));
            }
        }
        Control::Button(name, act) => plate::button(g, t, button(r), name, over(act)),
    }
    g.alpha = whole;
}
