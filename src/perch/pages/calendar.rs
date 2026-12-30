//! Calendar and the selected day's to-dos.

use super::*;
use crate::tasks::Task;
use crate::theme::DAY;

pub struct Calendar;

impl Page for Calendar {
    fn view(&self) -> View {
        View::Calendar
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.calendar.calendar")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{E787}')
    }

    fn height(&self, _: &Scene) -> f32 {
        296.0
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        let start = grid_start(s);
        z.extend((0..2).map(|i| (month_arrow(i), Act::Month(i as i64 * 2 - 1))));
        z.extend((0..42).map(|i| (day_cell(i), Act::Day(start + i as i64))));
        z.extend(can_plan(s).then_some((PLAN, Act::Plan)));
        z.extend(tasks_on(s, s.day).take(AGENDA_ROWS).enumerate().map(|(at, (i, _))| (agenda_row(at), Act::Check(i))));
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        calendar(g, s);
    }

    fn opened(&self, app: &mut App) {
        app.scene.day = sys::now().div_euclid(DAY);
        app.scene.month = app.scene.day;
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        match act {
            Act::Month(step) => app.turn_month(step),
            Act::Day(d) => {
                app.scene.day = d;
                // Pressing a day of a neighbouring month opens that month.
                app.scene.month = d;
                app.dirty = true;
            }
            Act::Plan => {
                let date = sys::date_of(app.scene.day * DAY);
                app.open_page(View::Tasks);
                app.scene.query = format!("{date} ").into();
            }
            _ => return false,
        }
        true
    }

    fn wheel(&self, _: &Scene) -> bool {
        true
    }

    fn scroll(&self, app: &mut App, up: bool) {
        app.turn_month(if up { -1 } else { 1 });
    }
}

impl App {
    /// `step` months forward or back in the calendar.
    pub(in crate::perch) fn turn_month(&mut self, step: i64) {
        let (y, m, _) = sys::split_day(self.scene.month);
        let n = y * 12 + m - 1 + step;
        self.scene.month = sys::days(n.div_euclid(12), n.rem_euclid(12) + 1, 1);
        self.scene.hover = None;
        self.dirty = true;
    }
}

/// The selected day's to-dos on the right.
const AGENDA: Rect = Rect::new(LEFT + 268.0, TOP_Y, INNER - 268.0, 232.0);
const PLAN: Rect = Rect::new(AGENDA.x + AGENDA.w - 38.0, AGENDA.y + 6.0, 30.0, 30.0);
const AGENDA_ROWS: usize = 5;

/// Day cells of the calendar: seven columns, six rows.
fn day_cell(i: usize) -> Rect {
    Rect::new(LEFT + (i % 7) as f32 * 36.0, 100.0 + (i / 7) as f32 * 31.0, 36.0, 31.0)
}

/// Arrows to change month.
fn month_arrow(i: usize) -> Rect {
    Rect::new(LEFT + 188.0 + i as f32 * 32.0, TOP_Y, 30.0, 28.0)
}

fn agenda_row(i: usize) -> Rect {
    Rect::new(AGENDA.x + 6.0, AGENDA.y + 42.0 + i as f32 * 34.0, AGENDA.w - 12.0, 34.0)
}

/// First day in the open month's grid; may be from the previous month.
fn grid_start(s: &Scene) -> i64 {
    let (y, m, _) = sys::split_day(s.month);
    let first = sys::days(y, m, 1);
    first - (sys::weekday(first) - sys::first_weekday()).rem_euclid(7)
}

/// That day's tasks in the list, with their indices in the list.
fn tasks_on(s: &Scene, day: i64) -> impl Iterator<Item = (usize, &Task)> {
    s.tasks.iter().enumerate().filter(move |(_, t)| t.due.is_some_and(|d| d.div_euclid(DAY) == day))
}

/// Reminders cannot be set in the past or more than a year ahead: the year is not shown in the list.
fn can_plan(s: &Scene) -> bool {
    let today = sys::now().div_euclid(DAY);
    (today..today + 365).contains(&s.day)
}

fn calendar(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    let today = sys::now().div_euclid(DAY);
    let (y, m, _) = sys::split_day(s.month);
    g.text(&format!("{} {y}", sys::month_name(m)), Rect::new(LEFT + 10.0, TOP_Y, 176.0, 28.0), TITLE, t.ink);
    for (i, icon) in ['\u{E76B}', '\u{E76C}'].into_iter().enumerate() {
        plate::hover(g, t, month_arrow(i), R_SMALL, s.hover == Some(Act::Month(i as i64 * 2 - 1)));
        g.icon(icon, month_arrow(i), 110, t.ink);
    }
    let start = grid_start(s);
    for i in 0..7 {
        let c = day_cell(i);
        g.text(sys::weekday_name(sys::weekday(start + i as i64)), Rect::new(c.x, 80.0, c.w, 18.0), TINY.align(Align::Center), t.dim);
    }
    for i in 0..42 {
        let (c, day) = (day_cell(i), start + i as i64);
        let (_, month, d) = sys::split_day(day);
        let plate = around(c, 28.0);
        let ink = match day {
            _ if day == today => t.surface,
            _ if month == m => t.ink,
            _ => t.dim.a(0.45),
        };
        if day == today {
            g.fill(plate, 14.0, s.accent());
        } else {
            plate::hover(g, t, plate, 14.0, s.hover == Some(Act::Day(day)));
        }
        if day == s.day {
            g.stroke(plate.inset(-1.5), 15.5, 1.5, if day == today { t.ink.a(0.6) } else { s.accent() });
        }
        g.text(&d.to_string(), Rect::new(c.x, c.y - 1.0, c.w, c.h), Font::new(125, if day == today { 700 } else { 400 }).align(Align::Center), ink);
        // Dots under the day: at most three tasks.
        let marks: Vec<bool> = tasks_on(s, day).map(|(_, t)| t.done).take(3).collect();
        let x = c.x + c.w / 2.0 - (marks.len() as f32 * 5.0 - 2.0) / 2.0;
        for (n, done) in marks.into_iter().enumerate() {
            let dot = if day == today { t.surface } else if done { t.dim.a(0.5) } else { s.accent() };
            g.fill(Rect::new(x + n as f32 * 5.0, c.y + c.h - 8.0, 3.0, 3.0), 1.5, dot);
        }
    }
    card(g, t, AGENDA, R_LARGE);
    let (_, month, d) = sys::split_day(s.day);
    let title = match s.day - today {
        0 => i18n::t("perch.pages.calendar.today").to_string(),
        1 => i18n::t("perch.pages.calendar.tomorrow").to_string(),
        _ => format!("{d} {}, {}", sys::month_name(month), sys::weekday_name(sys::weekday(s.day))),
    };
    g.text(&title, Rect::new(AGENDA.x + 14.0, AGENDA.y + 8.0, AGENDA.w - 60.0, 26.0), STRONG, t.ink);
    if can_plan(s) {
        plate::hover(g, t, PLAN, R_SMALL, s.hover == Some(Act::Plan));
        g.icon('\u{E710}', PLAN, 130, s.accent());
    }
    let n = tasks_on(s, s.day).count();
    if n == 0 {
        let text = if can_plan(s) { i18n::t("perch.pages.calendar.nothing_here_add_with") } else { i18n::t("perch.pages.calendar.nothing_here") };
        return g.text(text, Rect::new(AGENDA.x, AGENDA.y + 90.0, AGENDA.w, 22.0), SMALL.align(Align::Center), t.dim);
    }
    for (at, (i, task)) in tasks_on(s, s.day).take(AGENDA_ROWS).enumerate() {
        let r = agenda_row(at);
        plate::hover(g, t, r, R_MEDIUM, s.hover == Some(Act::Check(i)));
        let dot = Rect::new(r.x + 9.0, r.y + 10.0, 14.0, 14.0);
        if task.done {
            g.fill(dot, 7.0, s.accent().a(0.55));
            g.icon('\u{E73E}', dot, 80, t.surface);
        } else {
            g.stroke(dot, 7.0, 1.5, t.dim);
        }
        let due = task.due.unwrap_or(0);
        let time = sys::time_text(due.rem_euclid(DAY) / 60);
        let w = g.width(&time, TINY).max(32.0) + 8.0;
        g.text(&time, Rect::new(r.x + 32.0, r.y, w, r.h), TINY, if !task.done && due <= sys::now() { t.late } else { s.accent() });
        g.text(&task.text, Rect::new(r.x + 32.0 + w, r.y, r.w - 40.0 - w, r.h), SMALL, if task.done { t.dim } else { t.ink });
    }
    if n > AGENDA_ROWS {
        let more = n - AGENDA_ROWS;
        g.text(&i18n::tf("perch.pages.calendar.n_more", &[("n", &more)]), Rect::new(AGENDA.x, AGENDA.y + AGENDA.h - 21.0, AGENDA.w - 14.0, 16.0), TINY.align(Align::Right), t.dim);
    }
}
