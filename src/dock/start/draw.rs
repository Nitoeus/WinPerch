//! Drawing of the start menu. Does not change state.

use super::*;
use crate::gfx::Align;
use crate::sys;
use crate::measure::{self, NAME, R_LARGE, R_MEDIUM, R_SMALL, SMALL, TINY};
use crate::{glide, plate};
use crate::theme::Theme;

impl Menu {
    pub fn draw(&self, g: &mut Gfx, t: &Theme, p: Rect, hover: Option<Part>) {
        self.field(g, t, Rect::new(p.x + PAD, p.y + PAD, self.look.inner(), FIELD));
        for (r, part) in self.fixed(p) {
            self.fixed_part(g, t, r, part, hover == Some(part));
        }
        if let Some(i) = self.armed {
            let r = Rect::new(p.x + PAD + 4.0, p.y + p.h - FOOT + 6.0, self.look.inner() - 152.0, 36.0);
            g.text(&format!("{}: {}", i18n::t(POWER[i].1), i18n::t("dock.start.draw.click_again_to_confirm")), r, Font::new(120, 400), t.late);
        }
        // A page comes in from the side it is on; results of a search are simply there.
        let page = self.page();
        let (k, side) = page.map_or((1.0, 1.0), |n| glide::turn("page", n));
        glide::scope(("page", page));
        let whole = g.alpha;
        g.alpha = whole * glide::shown(k);
        g.shifted(side * 26.0 * (1.0 - k), 0.0, |g| self.contents(g, t, p, hover));
        g.alpha = whole;
        if let Some(d) = &self.drag {
            let side = self.look.side() + 4.0;
            self.icon(g, t, Rect::new(d.x - side / 2.0, d.y - side / 2.0, side, side), d.part);
        }
    }

    /// Place of the open page among the others; none while searching.
    fn page(&self) -> Option<i32> {
        let place = match self.view {
            View::Home => 0,
            View::Folder(_) => 1,
            View::Pick(_) => 2,
            View::All => 3,
            View::Options => 4,
        };
        (!self.searching()).then_some(place)
    }

    /// The part that scrolls.
    fn contents(&self, g: &mut Gfx, t: &Theme, p: Rect, hover: Option<Part>) {
        let (body, (blocks, high)) = (self.body(p), self.blocks());
        // Dragging scrolls by itself, and what is under the hand must not lag behind.
        let top = if self.drag.is_some() { self.top } else { glide::to("top", self.top, glide::SCROLL).max(0.0) };
        // What goes on beyond the edge fades instead of being cut.
        g.push_soft(Rect::new(p.x, body.y, p.w, body.h), top.clamp(0.0, 18.0), (high - body.h - top).clamp(0.0, 26.0));
        for b in &blocks {
            let r = Rect::new(body.x + b.r.x, body.y + b.r.y - top, b.r.w, b.r.h);
            if r.y + r.h < body.y || r.y > body.y + body.h {
                continue;
            }
            match &b.what {
                What::Card => plate::card(g, t, r, R_LARGE),
                What::Split => g.fill(r, 0.0, t.veil.a(0.07)),
                What::Tray => g.fill(Rect::new(r.x, r.y + 6.0, r.w, r.h - 12.0), R_MEDIUM, t.veil.a(0.06)),
                What::Heading(text) => g.text(text, r, measure::HEADING, t.ink),
                What::Note(text) => g.text(text, r, NAME.align(Align::Center), t.dim),
                What::Label(text) => g.text(text, r, NAME, t.ink),
                What::Sample(part) => self.part(g, t, r, *part, false),
                What::Part(part) => self.part(g, t, r, *part, hover == Some(*part) && self.drag.is_none()),
            }
        }
        g.pop_clip();
        if high > body.h && self.view != View::All {
            let k = body.h / high;
            g.fill(Rect::new(p.x + p.w - 8.0, body.y + top * k, 3.0, body.h * k), 1.5, t.veil.a(0.25));
        }
    }

    fn field(&self, g: &mut Gfx, t: &Theme, field: Rect) {
        let accent = t.accent();
        plate::card(g, t, field, 20.0);
        g.icon('\u{E721}', Rect::new(field.x + 12.0, field.y, 20.0, field.h), 140, if self.text.is_empty() { t.dim } else { accent });
        let line = field_line(field);
        if self.text.is_empty() {
            let hint = if matches!(self.view, View::Pick(_)) { i18n::t("dock.start.draw.search_programs") } else { i18n::t("dock.start.draw.search_apps_settings_and") };
            g.text(hint, Rect::new(line.x + 5.0, line.y, line.w - 5.0, line.h), TYPED, t.dim);
        }
        self.text.draw(g, line, TYPED, t.ink, (!self.naming).then_some(accent));
    }

    fn fixed_part(&self, g: &mut Gfx, t: &Theme, r: Rect, part: Part, over: bool) {
        match part {
            Part::Tab(i) => {
                let here = self.view != View::Options && (self.view == View::All) == (i == 1);
                if here {
                    plate::chosen_of(g, t, "tabs", r, R_MEDIUM);
                } else {
                    plate::hover(g, t, r, R_MEDIUM, over);
                }
                g.text([i18n::t("dock.start.draw.home"), i18n::t("dock.start.draw.all_programs")][i], r, SMALL.align(Align::Center), if here { t.ink } else { t.dim });
            }
            Part::Options => {
                let here = self.view == View::Options;
                if here {
                    plate::chosen(g, t, r.inset(2.0), R_SMALL);
                } else {
                    plate::hover(g, t, r.inset(2.0), R_SMALL, over);
                }
                g.icon('\u{E771}', r, 140, if here { t.accent() } else { t.dim });
            }
            Part::Letter(i) => g.text(&self.letters[i].to_string(), r, Font::new(90, 600).align(Align::Center), if over { t.accent() } else { t.dim }),
            Part::User => {
                plate::hover(g, t, r.inset(2.0), R_SMALL, over);
                g.icon('\u{E77B}', Rect::new(r.x + 8.0, r.y, 22.0, r.h), 150, t.ink);
                g.text(&std::env::var("USERNAME").unwrap_or_default(), Rect::new(r.x + 38.0, r.y, r.w - 44.0, r.h), NAME, t.ink);
            }
            Part::Place(i) => {
                plate::hover(g, t, r.inset(2.0), R_SMALL, over);
                g.icon(PLACES[i].0, r, 150, t.ink);
            }
            Part::Power(i) => {
                let armed = self.armed == Some(i);
                if armed {
                    g.fill(r.inset(2.0), R_SMALL, t.late.a(0.25));
                } else {
                    plate::hover(g, t, r.inset(2.0), R_SMALL, over);
                }
                g.icon(POWER[i].0, r, 150, if armed { t.late } else { t.ink });
            }
            _ => {}
        }
    }

    fn part(&self, g: &mut Gfx, t: &Theme, r: Rect, part: Part, over: bool) {
        let accent = t.accent();
        let picked = self.picked == Some(part) || (self.picked.is_none() && self.searching() && part == Part::Hit(0));
        if !matches!(part, Part::NewFolder | Part::AddApps | Part::Reset | Part::Choice(..)) {
            let plate = r.inset(2.0);
            if picked {
                plate::chosen(g, t, plate, R_MEDIUM);
            } else {
                plate::hover_app(g, t, plate, R_MEDIUM, over);
            }
        }
        // The one the keyboard is on answers like the one under the mouse.
        let near = over || self.picked == Some(part);
        match part {
            Part::Choice(row, to) => {
                let here = self.look.picks[row] == to;
                let pill = Rect::new(r.x, r.y + 9.0, r.w, r.h - 18.0);
                plate::choice(g, t, pill, look::ROWS[row].choices().nth(to).unwrap_or(""), here, over);
                // The keyboard is on it.
                if picked {
                    g.stroke(pill, R_SMALL, 1.5, accent);
                }
            }
            Part::Switch(i) => {
                g.text(look::switch_name(i), Rect::new(r.x + SIDE, r.y, r.w - 70.0, r.h), NAME, t.ink);
                plate::switch(g, t, Rect::new(r.x + r.w - SIDE - 36.0, r.y + r.h / 2.0 - 10.0, 36.0, 20.0), self.look.on[i], over);
            }
            Part::NewFolder | Part::AddApps | Part::Reset => {
                plate::button(g, t, r, "", over);
                let (icon, text) = match (part, self.view) {
                    (Part::Reset, _) => ('\u{E7A7}', i18n::t("dock.start.draw.reset")),
                    (Part::NewFolder, _) => ('\u{E8F4}', i18n::t("dock.start.draw.new_folder")),
                    (_, View::Pick(_)) => ('\u{E73E}', i18n::t("dock.start.draw.done")),
                    _ => ('\u{E710}', i18n::t("dock.start.draw.add_programs")),
                };
                let w = g.width(text, SMALL) + 22.0;
                let x = r.x + (r.w - w) / 2.0;
                g.icon(icon, Rect::new(x, r.y, 16.0, r.h), 120, accent);
                g.text(text, Rect::new(x + 22.0, r.y, w, r.h), SMALL, t.ink);
            }
            Part::Back => {
                if self.drag.as_ref().is_some_and(|d| d.aim == Aim::Out) {
                    g.fill(r.inset(2.0), 10.0, accent.a(0.35));
                }
                g.icon('\u{E72B}', r, 130, t.ink);
            }
            Part::Name => {
                let (View::Folder(f) | View::Pick(f)) = self.view else { return };
                let (name, line) = (self.pins.name(f), name_line(r));
                if self.naming {
                    if self.whole {
                        let w = g.width(name, TITLE).min(line.w);
                        g.fill(Rect::new(line.x - 2.0, r.y + 6.0, w + 4.0, r.h - 12.0), 4.0, accent.a(0.35));
                    }
                    self.name.draw(g, line, TITLE, t.ink, Some(accent));
                    return g.stroke(r.inset(1.0), 10.0, 1.5, accent);
                }
                g.text(name, line, TITLE, t.ink);
                if over && matches!(self.view, View::Folder(_)) {
                    let w = g.width(name, TITLE);
                    g.icon('\u{E70F}', Rect::new(line.x + w + 8.0, r.y, 16.0, r.h), 110, t.dim);
                }
            }
            Part::Pin(i) | Part::Inside(i) => {
                let fade = g.alpha;
                if let Some(d) = &self.drag {
                    let edge = |g: &mut Gfx, x: f32| g.fill(Rect::new(x - 1.0, r.y + 10.0, 2.0, r.h - 20.0), 1.0, accent);
                    match d.aim {
                        _ if d.part == part => g.alpha = fade * 0.3,
                        Aim::Into(to) if to == i => g.fill(r.inset(2.0), 10.0, accent.a(0.25)),
                        Aim::Before(to) if to == i => edge(g, r.x),
                        // End of the row and of the list.
                        Aim::Before(to) if to == i + 1 => edge(g, r.x + r.w),
                        _ => {}
                    }
                }
                let side = self.look.side();
                let at = Rect::new(r.x + (r.w - side) / 2.0, r.y + if self.look.names() { 12.0 } else { 14.0 }, side, side);
                self.icon(g, t, plate::grown(at, near), part);
                let name = match self.pins.0.get(i) {
                    Some(Pin::Folder { name, .. }) if matches!(part, Part::Pin(_)) => name.as_str(),
                    _ => self.hit(part).map_or("", |h| &h.name),
                };
                if self.look.names() {
                    let room = r.w - 2.0;
                    // A name a little too long is written smaller before it is cut.
                    let font = if g.width(name, SMALL) > room { TINY } else { SMALL };
                    g.text(name, Rect::new(r.x + 1.0, r.y + 20.0 + side, room, 18.0), font.align(Align::Center), t.ink);
                }
                g.alpha = fade;
            }
            _ => {
                let Some(h) = self.hit(part) else { return };
                let side = self.look.small_side();
                let at = Rect::new(r.x + 10.0, r.y + (r.h - side) / 2.0, side, side);
                self.icon(g, t, plate::grown(at, near), part);
                let (x, middle) = (r.x + side + 20.0, r.y + r.h / 2.0);
                let detail = match part {
                    Part::Fresh(i) => crate::notes::ago(self.all.fresh[i].1, sys::now()),
                    Part::Hit(_) | Part::File(_) => h.detail.clone(),
                    _ => String::new(),
                };
                let marked = matches!((part, self.view), (Part::Pick(_), View::Pick(f)) if self.pins.apps(f).contains(&h.target));
                let w = r.w - side - 28.0 - if marked { 22.0 } else { 0.0 };
                if detail.is_empty() {
                    g.text(&h.name, Rect::new(x, r.y, w, r.h), SMALL, t.ink);
                } else {
                    g.text(&h.name, Rect::new(x, middle - 17.0, w, 18.0), if part_is_hit(part) { NAME } else { SMALL }, t.ink);
                    g.text(&detail, Rect::new(x, middle, w, 16.0), TINY, t.dim);
                }
                if marked {
                    g.icon('\u{E73E}', Rect::new(r.x + r.w - 28.0, r.y, 20.0, r.h), 130, accent);
                }
            }
        }
    }

    /// The program's icon; for a folder, the first four in miniature.
    fn icon(&self, g: &mut Gfx, t: &Theme, r: Rect, part: Part) {
        if let (Part::Pin(i), None) = (part, self.hit(part)) {
            g.fill(r.inset(-4.0), 10.0, t.veil.a(0.12));
            let side = (r.w - 4.0) / 2.0;
            let some = self.pins.apps(i).iter().filter_map(|a| self.app(a)).take(4);
            for (n, h) in some.enumerate() {
                let at = Rect::new(r.x + (n % 2) as f32 * (side + 4.0), r.y + (n / 2) as f32 * (side + 4.0), side, side);
                if let Some(p) = &h.icon {
                    g.image(p, at, 0.0);
                }
            }
            if self.pins.apps(i).is_empty() {
                g.icon('\u{E8B7}', r, 180, t.dim);
            }
            return;
        }
        let Some(h) = self.hit(part) else { return };
        match &h.icon {
            Some(p) => g.image(p, r, 0.0),
            None => g.icon(h.kind.glyph(), r, r.w as u32 * 7, t.dim),
        }
    }
}

fn part_is_hit(p: Part) -> bool {
    matches!(p, Part::Hit(_))
}
