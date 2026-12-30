//! Notifications: those in the Windows notification centre. Content stays in memory only while the page is
//! open.

use super::*;
use crate::notes::{self, Cmd};

pub const SHOWN: usize = 5;

const LIST_Y: f32 = TOP_Y;
/// A card with the space below it.
const NOTE_H: f32 = 61.0;
const EMPTY_H: f32 = 126.0;
const FOOT_H: f32 = 30.0;

pub struct Notes;

impl Page for Notes {
    fn view(&self) -> View {
        View::Notes
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.notes.notifications")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{EA8F}')
    }

    fn height(&self, s: &Scene) -> f32 {
        foot_y(s) + FOOT_H + 14.0
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        for (at, i) in shown(s) {
            let card = card_rect(at);
            // The small close button is on the card: it is searched first.
            z.extend([(drop_rect(card), Act::DropNote(i)), (card, Act::OpenNote(i))]);
        }
        z.extend(feet(s).into_iter().map(|(r, _, act)| (r, act)));
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        draw_notes(g, s);
    }

    fn rows(&self, s: &Scene) -> Option<usize> {
        Some(s.notes.all.len())
    }

    fn opened(&self, app: &mut App) {
        others::watch(app.hwnd, others::NOTES, true);
        let _ = app.notes_tx.send(Cmd::Show(true));
        let _ = app.badges_tx.send(crate::badges::Cmd::Bell);
    }

    fn closed(&self, app: &mut App) {
        if others::watch(app.hwnd, others::NOTES, false) {
            let _ = app.notes_tx.send(Cmd::Show(false));
        }
        app.scene.notes = notes::State::default();
        let _ = app.badges_tx.send(crate::badges::Cmd::Bell);
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        match act {
            Act::ClearNotes => {
                app.scene.notes.all.clear();
                let _ = app.notes_tx.send(Cmd::Clear);
                app.notes_changed();
            }
            Act::DropNote(i) => {
                if i < app.scene.notes.all.len() {
                    let n = app.scene.notes.all.remove(i);
                    let _ = app.notes_tx.send(Cmd::Drop(n.id));
                    app.notes_changed();
                }
            }
            Act::OpenNote(i) => {
                if i < app.scene.notes.all.len() {
                    let n = app.scene.notes.all.remove(i);
                    let _ = app.notes_tx.send(Cmd::Drop(n.id));
                    app.close(false);
                    crate::apps::focus_or_open(&n.app);
                }
            }
            _ => return false,
        }
        true
    }

    fn seen(&self) -> usize {
        SHOWN
    }
}

fn shown(s: &Scene) -> impl Iterator<Item = (usize, usize)> + use<> {
    (s.top..s.notes.all.len()).take(SHOWN).enumerate()
}

fn card_rect(at: usize) -> Rect {
    Rect::new(LEFT, LIST_Y + at as f32 * NOTE_H, INNER, NOTE_H - 5.0)
}

fn drop_rect(card: Rect) -> Rect {
    Rect::new(card.x + card.w - 30.0, card.y + 4.0, 26.0, 26.0)
}

fn foot_y(s: &Scene) -> f32 {
    let body = if s.notes.all.is_empty() { EMPTY_H } else { s.notes.all.len().min(SHOWN) as f32 * NOTE_H };
    LIST_Y + body + 3.0
}

/// Buttons below the list; there is nothing to clear in an empty one.
fn feet(s: &Scene) -> Vec<(Rect, &'static str, Act)> {
    let clear = (!s.notes.all.is_empty()).then(|| (i18n::t("perch.pages.notes.clear_all"), Act::ClearNotes));
    let all: Vec<_> = clear.into_iter().chain([(i18n::t("perch.pages.notes.notification_settings"), Act::Open("ms-settings:notifications"))]).collect();
    let w = (INNER + 8.0) / all.len() as f32;
    all.into_iter().enumerate().map(|(i, (name, act))| (Rect::new(LEFT + i as f32 * w, foot_y(s), w - 8.0, FOOT_H), name, act)).collect()
}

fn draw_notes(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    if s.notes.all.is_empty() {
        let text = match &s.notes {
            n if !n.ready => i18n::t("perch.pages.notes.reading"),
            n if n.denied => i18n::t("perch.pages.notes.windows_doesnt_allow_reading"),
            _ => i18n::t("perch.pages.notes.no_notifications"),
        };
        g.text(text, Rect::new(LEFT, LIST_Y, INNER, EMPTY_H), BODY.align(Align::Center), t.dim);
    } else {
        let now = sys::now();
        for (at, i) in shown(s) {
            let n = &s.notes.all[i];
            let card = card_rect(at);
            let inside = s.hover == Some(Act::OpenNote(i)) || s.hover == Some(Act::DropNote(i));
            plate::card(g, t, card, R_MEDIUM);
            plate::hover(g, t, card, R_MEDIUM, inside);
            let icon = Rect::new(card.x + 13.0, card.y + (card.h - 24.0) / 2.0, 24.0, 24.0);
            match &n.icon {
                Some(p) => g.image(p, icon, 0.0),
                None => g.icon('\u{EA8F}', icon, 140, t.dim),
            }
            let line = |y: f32, h: f32| Rect::new(card.x + 50.0, card.y + y, card.w - 64.0, h);
            g.text(&n.name, Rect { w: card.w - 170.0, ..line(5.0, 16.0) }, SMALL, t.dim);
            if inside {
                g.icon('\u{E711}', drop_rect(card), 110, if s.hover == Some(Act::DropNote(i)) { t.late } else { t.dim });
            } else {
                g.text(&notes::ago(n.at, now), line(5.0, 16.0), SMALL.align(Align::Right), t.dim);
            }
            let has_text = !n.text.is_empty();
            g.text(&n.title, if has_text { line(20.0, 18.0) } else { line(23.0, 24.0) }, HEADING, t.ink);
            if has_text {
                g.text(&n.text, line(37.0, 16.0), SMALL, t.dim);
            }
        }
        let n = s.notes.all.len();
        if n > SHOWN {
            let all = SHOWN as f32 * NOTE_H - 12.0;
            let x = LEFT + INNER + 6.0;
            g.fill(Rect::new(x, LIST_Y + 4.0 + all * s.top as f32 / n as f32, 3.0, all * SHOWN as f32 / n as f32), 1.5, t.veil.a(0.25));
        }
    }
    for (r, name, act) in feet(s) {
        plate::button(g, t, r, name, s.hover == Some(act));
    }
}
