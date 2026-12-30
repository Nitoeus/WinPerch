//! Search for apps, files and settings.

use super::*;
use crate::{actions, clips, own};
use crate::search::{self, Hit, Kind};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

pub struct Search;

/// What to do with a result.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How {
    Open,
    /// As administrator; just opens what cannot be run so.
    Admin,
    /// Shows its file in the folder.
    Reveal,
}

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
            Act::Hit(i) => app.launch(i, if actions::admin_held() { How::Admin } else { How::Open }),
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
        self.scene.looking = true;
        search::send(search::Cmd::Warm);
        self.ask();
        self.show(View::Search);
        self.take_focus();
    }

    pub(in crate::perch) fn ask(&mut self) {
        self.query_id += 1;
        (self.scene.picked, self.enter) = (0, None);
        search::send(search::Cmd::Query(self.query_id, self.scene.query.to_string(), self.out.clone()));
        self.dirty = true;
    }

    /// Enter. Pressed before the answer is there, it counts as soon as that comes.
    pub(in crate::perch) fn launch_picked(&mut self, ctrl: bool) {
        self.enter = Some((actions::admin_held(), ctrl));
        if self.answered == self.query_id && !(self.scene.hits.is_empty() && self.scene.looking) {
            self.enter_picked();
        }
    }

    /// Opens the selected result: with Ctrl a file is shown in its folder, with Ctrl+Shift a program runs as
    /// administrator.
    fn enter_picked(&mut self) {
        let Some((admin, ctrl)) = self.enter.take() else { return };
        let i = self.scene.picked;
        let file = self.scene.hits.get(i).is_some_and(|h| h.kind == Kind::File);
        self.launch(i, if admin { How::Admin } else if ctrl && file { How::Reveal } else { How::Open });
    }

    /// Results have come; `more`: the right ones may still follow.
    pub(in crate::perch) fn found(&mut self, query: u64, hits: Vec<Hit>, more: bool) {
        if query != self.query_id || self.scene.view != View::Search {
            return;
        }
        let s = &mut self.scene;
        if std::mem::replace(&mut self.answered, query) == query {
            // A fuller answer to the same question: the selection stays on what it was on.
            let was = s.hits.get(s.picked).and_then(|w| hits.iter().position(|h| h.target == w.target));
            s.picked = was.unwrap_or(0);
        }
        let resized = hits.len() != s.hits.len();
        (s.hits, s.looking) = (hits, more);
        self.dirty = true;
        if resized {
            self.animate();
        }
        if !more {
            self.enter_picked();
        }
    }

    pub(in crate::perch) fn launch(&mut self, i: usize, how: How) {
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
        if h.kind != Kind::Command {
            search::send(search::Cmd::Used(h.target.clone()));
        }
        let file = if how == How::Reveal { actions::file_of(&h.target) } else { None };
        if let Some(file) = file {
            sys::open(file, true);
        } else if how == How::Admin && actions::elevates(&h.target) {
            actions::open_as_admin(h.target);
        } else {
            own::launch(h.target);
        }
        self.close(false);
    }
}

fn results(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    if s.hits.is_empty() {
        let text = i18n::t(match s.query.trim() {
            "" => "perch.pages.search.start_typing_what_you",
            _ if s.looking => "dock.start.searching",
            _ => "perch.pages.search.no_results_try_a",
        });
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
            None => g.icon(if h.kind == Kind::File && !search::is_package(&h.target) { '\u{E8A5}' } else { h.glyph() }, icon, 180, if h.kind == Kind::Answer { s.accent() } else { t.dim }),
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
