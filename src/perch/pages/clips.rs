//! Clipboard history.

use super::*;
use crate::clips::{self, Clip, Cmd, What};

pub struct Clips;

impl Page for Clips {
    fn view(&self) -> View {
        View::Clips
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.clips.clipboard")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{E77F}')
    }

    fn height(&self, s: &Scene) -> f32 {
        list_height(View::Clips, s.clips.len())
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        for (at, i) in s.shown() {
            z.extend([(row_button(s.view, at), Act::DropClip(i)), (pin_button(s.view, at), Act::PinClip(i)), (row(s.view, at), Act::Clip(i))]);
        }
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        clip_list(g, s);
    }

    fn rows(&self, s: &Scene) -> Option<usize> {
        Some(s.clips.len())
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        match act {
            Act::Clip(i) => {
                if let Some(c) = app.scene.clips.get(i).cloned() {
                    app.close(false);
                    let _ = app.clip_tx.send(Cmd::Paste(c.what));
                }
            }
            Act::DropClip(i) => {
                if i < app.scene.clips.len() {
                    let gone = app.scene.clips.remove(i);
                    if gone.pinned {
                        let _ = app.clip_tx.send(Cmd::Forget(gone.id));
                    }
                    clips_changed(app);
                }
            }
            Act::PinClip(i) => {
                if let Some(todo) = clips::turn_pin(&mut app.scene.clips, i) {
                    let _ = app.clip_tx.send(todo);
                    clips_changed(app);
                }
            }
            _ => return false,
        }
        true
    }
}

fn clips_changed(app: &mut App) {
    others::pass(app.hwnd, News::Clips(app.scene.clips.clone()));
    app.list_changed();
}

/// To the left of the delete button.
fn pin_button(v: View, at: usize) -> Rect {
    let r = row_button(v, at);
    Rect::new(r.x - r.w, r.y, r.w, r.h)
}

fn clip_list(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    if s.clips.is_empty() {
        return g.text(i18n::t("perch.pages.clips.what_you_copy_collects"), row(s.view, 0), BODY.align(Align::Center), t.dim);
    }
    for (at, i) in s.shown() {
        // The row stays lit while the cursor is on its pin.
        let act = if s.hover == Some(Act::PinClip(i)) { Act::PinClip(i) } else { Act::Clip(i) };
        let over = row_base(g, s, at, act, Act::DropClip(i));
        clip_row(g, s, &s.clips[i], row(s.view, at), over);
        pin(g, s, at, i, over);
    }
    scroll_mark(g, s);
}

fn pin(g: &mut Gfx, s: &Scene, at: usize, i: usize, over: bool) {
    let (t, pinned, here) = (&s.theme(), s.clips[i].pinned, s.hover == Some(Act::PinClip(i)));
    let icon = match (pinned, here) {
        (true, true) => '\u{E77A}',
        (true, false) => '\u{E842}',
        _ if over => '\u{E718}',
        _ => return,
    };
    g.icon(icon, pin_button(s.view, at), 130, if here || pinned { s.accent() } else { t.dim });
}

fn clip_row(g: &mut Gfx, s: &Scene, c: &Clip, r: Rect, over: bool) {
    let t = &s.theme();
    let (indent, title, note) = match &c.what {
        What::Text(text) => {
            let (first, lines) = clips::preview(text);
            g.icon('\u{E8C8}', Rect::new(r.x + 12.0, r.y, 22.0, r.h), 150, t.dim);
            (46.0, first, if lines > 1 { i18n::tf("perch.pages.clips.n_lines", &[("n", &lines)]) } else { String::new() })
        }
        What::Picture(p) => {
            // The thumbnail fits its box without distortion.
            let (w, h) = (p.look.w as f32, p.look.h as f32);
            let k = (56.0 / w).min(36.0 / h).min(1.0);
            let at = Rect::new(r.x + 12.0 + (56.0 - w * k) / 2.0, r.y + (r.h - h * k) / 2.0, w * k, h * k);
            g.image(&p.look, at, 4.0);
            (80.0, i18n::t("perch.pages.clips.picture").to_string(), format!("{} × {}", p.w, p.h))
        }
    };
    g.text(&title, Rect::new(r.x + indent, r.y, r.w - indent - 184.0, r.h), BODY, t.ink);
    let note = if over { i18n::t("perch.pages.clips.click_to_paste") } else { &note };
    g.text(note, Rect::new(r.x + r.w - 180.0, r.y, 102.0, r.h), TINY.align(Align::Right), t.dim);
}
