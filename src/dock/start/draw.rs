//! Drawing of the start menu. Does not change state.

use super::drag::Aim;
use super::layout::user;
use super::stack::SIDE;
use super::*;
use crate::gfx::{Align, Font};
use crate::measure::{self, BODY, CAPTION, NAME, R_LARGE, R_MEDIUM, R_SMALL, SMALL, TINY};
use crate::theme::Theme;
use crate::{glide, plate, sys, tile};

impl Menu {
    pub fn draw(&self, g: &mut Gfx, t: &Theme, p: Rect, hover: Option<Part>) {
        self.search(g, t, p, hover == Some(Part::Options));
        for (r, part) in self.foot(p) {
            self.foot_part(g, t, r, part, hover == Some(part));
        }
        // A page comes in from the side it is on; results of a search are simply there.
        let page = self.page();
        let (k, side) = page.map_or((1.0, 1.0), |n| glide::turn("page", n));
        glide::scope(("page", page));
        let whole = g.alpha;
        g.alpha = whole * glide::shown(k);
        g.shifted(side * 26.0 * (1.0 - k), 0.0, |g| {
            self.title(g, t, p);
            for (r, part) in self.head(p) {
                self.head_part(g, t, r, part, hover == Some(part));
            }
            self.contents(g, t, p, hover);
        });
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

    fn search(&self, g: &mut Gfx, t: &Theme, p: Rect, over: bool) {
        let accent = t.accent();
        let (all, typed, options) = self.search_box(p);
        plate::card(g, t, all, all.h / 2.0);
        g.icon('\u{E721}', Rect::new(all.x + 12.0, all.y, 20.0, all.h), 140, if self.text.is_empty() { t.dim } else { accent });
        let line = field_line(typed);
        let hint = if matches!(self.view, View::Pick(_)) { i18n::t("dock.start.draw.search_programs") } else { i18n::t("dock.start.draw.search_apps_settings_and") };
        self.text.hint(g, hint, line, TYPED, t.dim);
        self.text.draw(g, line, TYPED, t.ink, (!self.naming).then_some(accent));
        let here = self.view == View::Options;
        if here {
            plate::opened(g, t, options, options.h / 2.0);
        } else {
            plate::hover(g, t, options, options.h / 2.0, over);
        }
        g.icon('\u{E771}', options, 140, if here { accent } else { t.dim });
    }

    /// Title of the page; a folder's name is a part of its own.
    fn title(&self, g: &mut Gfx, t: &Theme, p: Rect) {
        let (x, name, font) = match self.view {
            _ if self.searching() => return,
            View::Home => (6.0, i18n::t("dock.start.pinned"), measure::HEADING),
            View::All => (44.0, i18n::t("dock.start.draw.all_programs"), TITLE),
            View::Options => (44.0, i18n::t("dock.start.customise_the_menu"), TITLE),
            View::Folder(_) | View::Pick(_) => return,
        };
        let line = self.head_line(p);
        g.text(name, Rect { x: line.x + x, w: line.w - x, ..line }, font, t.ink);
    }

    fn head_part(&self, g: &mut Gfx, t: &Theme, r: Rect, part: Part, over: bool) {
        let accent = t.accent();
        match part {
            Part::Back => {
                if self.drag.as_ref().is_some_and(|d| d.aim == Aim::Out) {
                    g.fill(r, R_SMALL, accent.a(0.35));
                }
                plate::hover(g, t, r, R_SMALL, over);
                g.icon('\u{E72B}', r, 130, t.ink);
            }
            Part::NewFolder => {
                plate::hover(g, t, r, R_SMALL, over);
                g.icon('\u{E8F4}', r, 150, t.ink);
            }
            Part::Name => {
                let (View::Folder(f) | View::Pick(f)) = self.view else { return };
                let (name, line) = (self.pins.name(f), name_line(r));
                if self.naming {
                    if self.whole {
                        let w = g.width(name, TITLE).min(line.w);
                        g.fill(Rect::new(line.x - 2.0, r.y + 4.0, w + 4.0, r.h - 8.0), 4.0, accent.a(0.35));
                    }
                    self.name.draw(g, line, TITLE, t.ink, Some(accent));
                    return g.stroke(r, R_SMALL, 1.5, accent);
                }
                g.text(name, line, TITLE, t.ink);
                if over && matches!(self.view, View::Folder(_)) {
                    let w = g.width(name, TITLE);
                    g.icon('\u{E70F}', Rect::new(line.x + w + 8.0, r.y, 16.0, r.h), 110, t.dim);
                }
            }
            _ => {
                plate::button(g, t, r, "", over);
                let (icon, name) = self.face(part);
                // The arrow stands on the side it leads to.
                let (sign, x) = if icon == tile::MORE { (r.x + r.w - 26.0, r.x + 14.0) } else { (r.x + 11.0, r.x + 34.0) };
                g.icon(icon, Rect::new(sign, r.y, 16.0, r.h), if icon == tile::MORE { 100 } else { 120 }, if icon == tile::MORE { t.dim } else { accent });
                g.text(name, Rect::new(x, r.y, r.x + r.w - x, r.h), NAME, t.ink);
            }
        }
    }

    fn foot_part(&self, g: &mut Gfx, t: &Theme, r: Rect, part: Part, over: bool) {
        match part {
            Part::User => {
                plate::hover(g, t, r, r.h / 2.0, over);
                let round = Rect::new(r.x + 3.0, r.y + 3.0, r.h - 6.0, r.h - 6.0);
                g.fill(round, round.h / 2.0, t.veil.a(0.10));
                g.icon('\u{E77B}', round, 140, t.ink);
                let x = round.w + 13.0;
                g.text(user(), Rect::new(r.x + x, r.y, r.w - x - 6.0, r.h), NAME, t.ink);
            }
            Part::Place(i) => {
                plate::hover(g, t, r.inset(1.0), R_SMALL, over);
                g.icon(PLACES[i].0, r, 150, t.ink);
            }
            Part::Power => {
                g.fill(r, R_MEDIUM, t.veil.a(if t.light { 0.06 } else { 0.08 }));
                plate::hover(g, t, r, R_MEDIUM, over);
                g.icon('\u{E7E8}', r, 150, t.ink);
            }
            _ => {}
        }
    }

    /// The part that scrolls, and the letters beside it.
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
                What::Tray => g.fill(Rect::new(r.x, r.y + 4.0, r.w, r.h - 8.0), R_MEDIUM, t.veil.a(0.06)),
                What::Heading(text) => g.text(text, r, measure::HEADING, t.accent()),
                What::Caption(text) => g.text(text, r, CAPTION, t.dim),
                What::Note(text) => g.text(text, r, NAME.align(Align::Center), t.dim),
                What::Label(text) => g.text(text, r, NAME, t.ink),
                What::Sample(part) => self.part(g, t, r, *part, false),
                What::Part(part) => self.part(g, t, r, *part, hover == Some(*part) && self.drag.is_none()),
            }
        }
        g.pop_clip();
        for (r, part) in self.letters(p) {
            if let Part::Letter(i) = part {
                g.text(&self.letters[i].to_string(), r, Font::new(90, 600).align(Align::Center), if hover == Some(part) { t.accent() } else { t.dim });
            }
        }
        if high > body.h && self.view != View::All {
            let k = body.h / high;
            g.fill(Rect::new(p.x + p.w - 8.0, body.y + top * k, 3.0, body.h * k), 1.5, t.veil.a(0.25));
        }
    }

    fn part(&self, g: &mut Gfx, t: &Theme, r: Rect, part: Part, over: bool) {
        let accent = t.accent();
        let picked = self.picked == Some(part) || (self.picked.is_none() && self.searching() && part == Part::Hit(0));
        if !matches!(part, Part::Choice(..)) {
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
                let pill = Rect::new(r.x, r.y + 7.0, r.w, r.h - 14.0);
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
            Part::Pin(i) | Part::Inside(i) => self.pin(g, t, r, (part, i), near),
            _ => self.row(g, t, r, part, near),
        }
    }

    /// A program or folder in the grid.
    fn pin(&self, g: &mut Gfx, t: &Theme, r: Rect, (part, i): (Part, usize), near: bool) {
        let (fade, accent) = (g.alpha, t.accent());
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
            g.text(name, Rect::new(r.x + 3.0, r.y + 21.0 + side, r.w - 6.0, 18.0), SMALL.align(Align::Center), t.ink);
        }
        g.alpha = fade;
    }

    /// A program, file or result in a list.
    fn row(&self, g: &mut Gfx, t: &Theme, r: Rect, part: Part, near: bool) {
        let Some(h) = self.hit(part) else { return };
        let side = self.look.small_side() - if matches!(part, Part::Fresh(_) | Part::File(_)) { 2.0 } else { 0.0 };
        self.icon(g, t, plate::grown(Rect::new(r.x + 10.0, r.y + (r.h - side) / 2.0, side, side), near), part);
        let x = r.x + side + 21.0;
        let mut right = r.x + r.w - 10.0;
        match part {
            Part::Fresh(_) | Part::File(_) => {
                let when = if let Part::Fresh(i) = part { crate::notes::ago(self.all.fresh[i].1, sys::now()) } else { h.detail.clone() };
                let w = g.width(&when, SMALL) + 2.0;
                g.text(&when, Rect::new(right - w, r.y, w, r.h), SMALL.align(Align::Right), t.dim);
                right -= w + 8.0;
            }
            Part::Hit(_) if !h.detail.is_empty() => {
                let middle = r.y + r.h / 2.0;
                g.text(&h.name, Rect::new(x, middle - 18.0, right - x, 19.0), NAME, t.ink);
                return g.text(&h.detail, Rect::new(x, middle, right - x, 16.0), TINY, t.dim);
            }
            Part::Pick(_) if matches!(self.view, View::Pick(f) if self.pins.apps(f).contains(&h.target)) => {
                right -= 20.0;
                g.icon('\u{E73E}', Rect::new(right, r.y, 20.0, r.h), 130, t.accent());
            }
            _ => {}
        }
        g.text(&h.name, Rect::new(x, r.y, right - x, r.h), BODY, t.ink);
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
            None => g.icon(h.glyph(), r, r.w as u32 * 7, t.dim),
        }
    }
}
