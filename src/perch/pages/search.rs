//! Search for apps, files and settings.

use super::*;
use crate::{clips, own};
use crate::search::{self, Kind};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

pub struct Search;

impl Page for Search {
    fn view(&self) -> View {
        View::Search
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.search.search")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{E721}')
    }

    fn height(&self, s: &Scene) -> f32 {
        list_height(View::Search, s.hits.len())
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        z.extend((0..s.hits.len()).map(|i| (row(s.view, i), Act::Hit(i))));
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        field(g, s);
        results(g, s);
    }

    fn types(&self) -> bool {
        true
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        match act {
            Act::Hit(i) => app.launch(i, false),
            Act::Page(View::Search) => app.open_search(),
            _ => return false,
        }
        true
    }
}

impl App {
    pub(in crate::perch) fn open_search(&mut self) {
        self.scene.query.clear();
        self.scene.hits.clear();
        search::send(search::Cmd::Warm);
        self.ask();
        self.show(View::Search);
        self.take_focus();
    }

    pub(in crate::perch) fn ask(&mut self) {
        self.query_id += 1;
        self.scene.picked = 0;
        search::send(search::Cmd::Query(self.query_id, self.scene.query.to_string(), self.out.clone()));
        self.dirty = true;
    }

    pub(in crate::perch) fn launch(&mut self, i: usize, reveal: bool) {
        let Some(h) = self.scene.hits.get(i).cloned() else { return };
        if h.kind == Kind::Answer {
            // Stays open if the clipboard is busy: the result can be tried again.
            if clips::give_text(self.hwnd.0 as isize, &h.target) {
                self.close(true);
                self.say(h.kind.glyph(), i18n::t("perch.pages.search.result_copied"));
            }
            return;
        }
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        search::send(search::Cmd::Used(h.target.clone()));
        if reveal && h.kind == Kind::File {
            sys::open(h.target, true);
        } else {
            own::launch(h.target);
        }
        self.close(false);
    }
}

fn results(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    if s.hits.is_empty() {
        let text = if s.query.trim().is_empty() { i18n::t("perch.pages.search.start_typing_what_you") } else { i18n::t("perch.pages.search.no_results_try_a") };
        return g.text(text, row(s.view, 0), BODY.align(Align::Center), t.dim);
    }
    for (i, h) in s.hits.iter().enumerate() {
        let r = row(s.view, i);
        let (picked, over) = (i == s.picked, s.hover == Some(Act::Hit(i)));
        if picked {
            plate::chosen_of(g, t, "hits", r, R_MEDIUM);
        } else {
            plate::hover_app(g, t, r, R_MEDIUM, over);
        }
        let icon = plate::grown(Rect::new(r.x + 12.0, r.y + 10.0, 24.0, 24.0), over);
        match &h.icon {
            Some(p) => g.image(p, icon, 0.0),
            None => g.icon(if h.kind == Kind::File { '\u{E8A5}' } else { h.kind.glyph() }, icon, 180, if h.kind == Kind::Answer { s.accent() } else { t.dim }),
        }
        let hint = if picked { 110.0 } else { 0.0 };
        g.text(&h.name, Rect::new(r.x + 48.0, r.y + 4.0, r.w - 64.0 - hint, 20.0), STRONG, t.ink);
        g.text(&h.detail, Rect::new(r.x + 48.0, r.y + 22.0, r.w - 64.0 - hint, 16.0), SMALL, t.dim);
        if picked {
            let text = i18n::t(match h.kind {
                Kind::File => "perch.pages.search.ctrl_enter_folder",
                Kind::Answer => "perch.pages.search.enter_copy",
                _ => "perch.pages.search.enter_open",
            });
            g.text(text, Rect::new(r.x + r.w - 122.0, r.y, 110.0, r.h), TINY.align(Align::Right), t.dim);
        }
    }
}
