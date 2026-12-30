//! To-dos and reminders.

use super::*;
use crate::tasks;

pub struct Tasks;

impl Page for Tasks {
    fn view(&self) -> View {
        View::Tasks
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.tasks.tasks")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{E73A}')
    }

    fn height(&self, s: &Scene) -> f32 {
        list_height(View::Tasks, s.tasks.len())
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        for (at, i) in s.shown() {
            z.extend([(row_button(s.view, at), Act::DropTask(i)), (row(s.view, at), Act::Check(i))]);
        }
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        field(g, s);
        task_list(g, s);
    }

    fn types(&self) -> bool {
        true
    }

    fn rows(&self, s: &Scene) -> Option<usize> {
        Some(s.tasks.len())
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        match act {
            Act::Check(i) => {
                if let Some(t) = app.scene.tasks.get_mut(i) {
                    t.done = !t.done;
                    app.tasks_changed();
                }
            }
            Act::DropTask(i) => {
                if i < app.scene.tasks.len() {
                    app.scene.tasks.remove(i);
                    app.tasks_changed();
                }
            }
            _ => return false,
        }
        true
    }
}

impl App {
    pub(in crate::perch) fn tasks_changed(&mut self) {
        tasks::sort(&mut self.scene.tasks);
        tasks::save(&mut self.scene.tasks);
        others::pass(self.hwnd, News::Tasks(self.scene.tasks.clone()));
        self.list_changed();
        self.ring();
    }
}

fn task_list(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    if s.tasks.is_empty() {
        return g.text(i18n::t("perch.pages.tasks.nothing_here_type_and"), row(s.view, 0), BODY.align(Align::Center), t.dim);
    }
    let now = sys::now();
    for (at, i) in s.shown() {
        let (r, task) = (row(s.view, at), &s.tasks[i]);
        row_base(g, s, at, Act::Check(i), Act::DropTask(i));
        let dot = Rect::new(r.x + 14.0, r.y + 13.0, 18.0, 18.0);
        if task.done {
            g.fill(dot, 9.0, s.accent().a(0.55));
            g.icon('\u{E73E}', dot, 100, t.surface);
        } else {
            g.stroke(dot, 9.0, 1.6, if s.hover == Some(Act::Check(i)) { s.accent() } else { t.dim });
        }
        g.text(&task.text, Rect::new(r.x + 46.0, r.y, r.w - 220.0, r.h), BODY, if task.done { t.dim.a(0.7) } else { t.ink });
        if let Some(due) = task.due.filter(|_| !task.done) {
            g.text(&tasks::label(due, now), Rect::new(r.x + r.w - 170.0, r.y, 124.0, r.h), TINY.align(Align::Right), if due <= now { t.late } else { s.accent() });
        }
    }
    scroll_mark(g, s);
}
