//! Programs that come with WinPerch, a box for a quick note and the last notes.

use super::*;
use crate::own::{self, Own};
use crate::theme::NOTE_COLORS;
use crate::tools;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

/// Notes listed below the box.
const NOTES: usize = 3;
const TILE_H: f32 = 86.0;
const ICON: f32 = 40.0;
/// Enough for the icon on a screen at 200%.
const SIDE: u32 = 80;

pub struct Apps;

impl Page for Apps {
    fn view(&self) -> View {
        View::Apps
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.apps.apps")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{E74C}')
    }

    fn height(&self, s: &Scene) -> f32 {
        body_y(View::Apps) + s.jots.len().max(1) as f32 * ROW + 12.0
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        z.extend(own::ALL.into_iter().enumerate().map(|(i, o)| (tile(i), Act::Own(o))));
        z.extend(s.jots.iter().enumerate().map(|(i, n)| (row(s.view, i), Act::Jot(n.id))));
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        let t = &s.theme();
        for (i, o) in own::ALL.into_iter().enumerate() {
            let r = tile(i);
            card(g, t, r, R_MEDIUM);
            let over = s.hover == Some(Act::Own(o));
            plate::hover_app(g, t, r, R_MEDIUM, over);
            if let Some(Some(icon)) = s.own_icons.get(i) {
                let at = Rect::new((r.x + (r.w - ICON) / 2.0).round(), r.y + 11.0, ICON, ICON);
                g.image(icon, plate::grown(at, over), 0.0);
            }
            g.text(o.short_name(), Rect::new(r.x + 4.0, r.y + 57.0, r.w - 8.0, 20.0), TINY.align(Align::Center), t.ink);
        }
        field(g, s);
        last_notes(g, s);
    }

    fn types(&self) -> bool {
        true
    }

    fn field_y(&self) -> f32 {
        TOP_Y + TILE_H + 10.0
    }

    fn opened(&self, app: &mut App) {
        if app.scene.own_icons.is_empty() {
            app.scene.own_icons = own::ALL.map(|o| o.icon(SIDE)).into();
        }
        app.scene.jots = tools::last_notes(NOTES);
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        if !matches!(act, Act::Own(_) | Act::Jot(_)) {
            return false;
        }
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        match act {
            Act::Jot(id) => own::open_note(id),
            Act::Own(o) => own::launch(Own::target(o).into()),
            _ => {}
        }
        app.close(false);
        true
    }
}

impl App {
    /// Enter in the box. What could not be saved stays there.
    pub(in crate::perch) fn jot(&mut self) {
        if self.scene.query.trim().is_empty() {
            return;
        }
        if tools::jot(&self.scene.query) {
            self.scene.query.clear();
            self.scene.jots = tools::last_notes(NOTES);
            self.list_changed();
        } else {
            self.scene.trouble = Some(i18n::t("perch.pages.apps.couldnt_save"));
            self.dirty = true;
        }
    }
}

fn tile(i: usize) -> Rect {
    let n = own::ALL.len() as f32;
    let w = (INNER - (n - 1.0) * 10.0) / n;
    Rect::new(LEFT + i as f32 * (w + 10.0), TOP_Y, w, TILE_H)
}

fn last_notes(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    if s.jots.is_empty() {
        return g.text(i18n::t("perch.pages.apps.no_notes"), row(s.view, 0), BODY.align(Align::Center), t.dim);
    }
    for (i, n) in s.jots.iter().enumerate() {
        let r = row(s.view, i);
        plate::hover(g, t, r, R_MEDIUM, s.hover == Some(Act::Jot(n.id)));
        let color = NOTE_COLORS.get(n.color.wrapping_sub(1)).map_or(t.veil.a(0.3), |c| Color::hex(*c));
        g.fill(Rect::new(r.x + 18.0, r.y + (r.h - 9.0) / 2.0, 9.0, 9.0), 4.5, color);
        let (x, right) = (r.x + 46.0, r.x + r.w - 16.0);
        let when = g.width(&n.when, TINY) + 2.0;
        g.text(&n.when, Rect::new(right - when, r.y, when, r.h), TINY.align(Align::Right), t.dim);
        let room = right - when - 14.0 - x;
        let title = (g.width(&n.title, STRONG) + 2.0).min(room);
        g.text(&n.title, Rect::new(x, r.y, title, r.h), STRONG, t.ink);
        if room - title > 50.0 {
            g.text(&n.more, Rect::new(x + title + 10.0, r.y, room - title - 10.0, r.h), SMALL, t.dim);
        }
    }
}
