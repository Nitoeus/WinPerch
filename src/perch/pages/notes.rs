//! Notifications: those in the Windows notification centre. Content stays in memory only while the page is
//! open.

use super::*;
use crate::notes::{self, Cmd};

pub const SHOWN: usize = 5;

const HEAD_Y: f32 = TOP_Y;
const HEAD_H: f32 = 26.0;
const LIST_Y: f32 = HEAD_Y + HEAD_H + 6.0;
const NOTE_H: f32 = 54.0;
const EMPTY_H: f32 = 110.0;
const FOOT_H: f32 = 28.0;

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
        (foot_y(s) + FOOT_H + 8.0).max(228.0)
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        if !s.notes.all.is_empty() {
            z.push((clear_btn(), Act::ClearNotes));
        }
        for (at, i) in shown(s) {
            let card = card_rect(at);
            // The small close button is on the card: it is searched first.
            z.extend([(drop_rect(card), Act::DropNote(i)), (card, Act::OpenNote(i))]);
        }
        z.push((foot_rect(s), Act::Open("ms-settings:notifications")));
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

    fn scroll(&self, app: &mut App, up: bool) -> bool {
        let n = app.scene.notes.all.len();
        if n <= SHOWN {
            return false;
        }
        let s = &mut app.scene;
        let next = if up { s.top.saturating_sub(1) } else { (s.top + 1).min(n.saturating_sub(SHOWN)) };
        if next == s.top {
            return false;
        }
        s.top = next;
        s.hover = None;
        app.dirty = true;
        true
    }
}

fn shown(s: &Scene) -> impl Iterator<Item = (usize, usize)> + use<> {
    (s.top..s.notes.all.len()).take(SHOWN).enumerate()
}

fn clear_btn() -> Rect {
    Rect::new(LEFT + INNER - 84.0, HEAD_Y, 84.0, 26.0)
}

fn card_rect(at: usize) -> Rect {
    Rect::new(LEFT, LIST_Y + at as f32 * NOTE_H, INNER, NOTE_H - 4.0)
}

fn drop_rect(card: Rect) -> Rect {
    Rect::new(card.x + card.w - 30.0, card.y + 4.0, 26.0, 26.0)
}

fn foot_y(s: &Scene) -> f32 {
    let body = if s.notes.all.is_empty() { EMPTY_H } else { s.notes.all.len().min(SHOWN) as f32 * NOTE_H };
    LIST_Y + body + 4.0
}

fn foot_rect(s: &Scene) -> Rect {
    Rect::new(LEFT, foot_y(s), INNER, FOOT_H)
}

fn draw_notes(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    g.text(i18n::t("perch.pages.notes.notifications"), Rect::new(LEFT, HEAD_Y, 220.0, HEAD_H), TITLE, t.ink);
    if !s.notes.all.is_empty() {
        plate::button(g, t, clear_btn(), i18n::t("perch.pages.notes.clear_all"), s.hover == Some(Act::ClearNotes));
    }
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
            let icon = Rect::new(card.x + 12.0, card.y + 14.0, 22.0, 22.0);
            match &n.icon {
                Some(p) => g.image(p, icon, 0.0),
                None => g.icon('\u{EA8F}', icon, 140, t.dim),
            }
            let line = |y: f32, h: f32| Rect::new(card.x + 44.0, card.y + y, card.w - 58.0, h);
            g.text(&n.name, Rect { w: card.w - 134.0, ..line(4.0, 15.0) }, TINY, t.dim);
            if inside {
                g.icon('\u{E711}', drop_rect(card), 110, if s.hover == Some(Act::DropNote(i)) { t.late } else { t.dim });
            } else {
                g.text(&notes::ago(n.at, now), line(4.0, 15.0), TINY.align(Align::Right), t.dim);
            }
            let has_text = !n.text.is_empty();
            g.text(&n.title, if has_text { line(18.0, 17.0) } else { line(20.0, 24.0) }, HEADING, t.ink);
            if has_text {
                g.text(&n.text, line(33.0, 15.0), SMALL, t.dim);
            }
        }
        let n = s.notes.all.len();
        if n > SHOWN {
            let all = SHOWN as f32 * NOTE_H - 12.0;
            let x = LEFT + INNER + 6.0;
            g.fill(Rect::new(x, LIST_Y + 4.0 + all * s.top as f32 / n as f32, 3.0, all * SHOWN as f32 / n as f32), 1.5, t.veil.a(0.25));
        }
    }
    let over = s.hover == Some(Act::Open("ms-settings:notifications"));
    plate::button(g, t, foot_rect(s), i18n::t("perch.pages.notes.notification_settings"), over);
}
