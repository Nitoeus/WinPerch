//! File converter: drop, choose a format, open the result.

use super::*;
use crate::convert::{self, Job};
use crate::drop as drops;
use std::sync::atomic::Ordering;
use std::time::Instant;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow};

pub struct Convert;

impl Page for Convert {
    fn view(&self) -> View {
        View::Convert
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.convert.converter")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{E8AB}')
    }

    fn height(&self, _: &Scene) -> f32 {
        224.0
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        if s.job != Job::Empty {
            z.push((DESK_CLOSE, Act::DropJob));
        }
        match &s.job {
            Job::Ready(f) => {
                let all = f.offers();
                z.extend(all.iter().enumerate().map(|(i, to)| (chip(i, all.len()), Act::Make(*to))));
            }
            Job::Done(o) => {
                let all = after(o);
                z.extend(all.iter().enumerate().map(|(i, a)| (chip(i, all.len()), a.2)));
            }
            _ => {}
        }
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        desk(g, s);
    }

    /// A seen result is not shown again.
    fn closed(&self, app: &mut App) {
        if matches!(app.scene.job, Job::Done(_)) {
            app.scene.job = Job::Empty;
        }
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        match act {
            Act::Make(to) => app.make(to),
            Act::DropJob => app.drop_job(),
            Act::Reveal => app.open_made(true),
            Act::OpenMade => app.open_made(false),
            _ => return false,
        }
        true
    }
}

impl App {
    pub(in crate::perch) fn make(&mut self, to: convert::To) {
        let Job::Ready(files) = std::mem::take(&mut self.scene.job) else { return };
        self.job_id += 1;
        drops::BUSY.store(true, Ordering::Relaxed);
        self.job_stop = convert::start(self.job_id, files.clone(), to, self.out.clone());
        self.scene.job = Job::Running { files, to, part: 0.0 };
        self.scene.hover = None;
        self.dirty = true;
    }

    pub(in crate::perch) fn drop_job(&mut self) {
        self.job_stop.store(true, Ordering::Relaxed);
        // Late news of a stopped job does not count.
        self.job_id += 1;
        drops::BUSY.store(false, Ordering::Relaxed);
        self.scene.job = Job::Empty;
        self.scene.hover = None;
        self.dirty = true;
    }

    pub(in crate::perch) fn open_made(&mut self, reveal: bool) {
        let Job::Done(o) = &self.scene.job else { return };
        let Some(p) = o.made.first() else { return };
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        sys::open(p.to_string_lossy().into_owned(), reveal);
        self.close(false);
    }

    /// Puts files on the conversion page; does not touch a running job.
    pub(in crate::perch) fn put_on_desk(&mut self, all: Vec<std::path::PathBuf>) {
        if let Some(files) = convert::pick(all).filter(|_| !matches!(self.scene.job, Job::Running { .. })) {
            self.scene.job = Job::Ready(files);
            self.dropped = Instant::now();
        }
        self.open_page(View::Convert);
        self.hold = HOLD;
    }
}

const DESK_CLOSE: Rect = Rect::new(LEFT + INNER - 44.0, 60.0, 32.0, 32.0);

/// Button `i` of `n` side by side on the conversion page.
fn chip(i: usize, n: usize) -> Rect {
    let w = (DESK.w - 32.0 - (n as f32 - 1.0) * 8.0) / n as f32;
    Rect::new(DESK.x + 16.0 + i as f32 * (w + 8.0), 122.0, w, 42.0)
}

/// Buttons offered when the job is done.
fn after(o: &convert::Outcome) -> Vec<(char, &'static str, Act)> {
    let show = ('\u{E838}', i18n::t("perch.pages.convert.show_in_folder"), Act::Reveal);
    match o.made.len() {
        0 => Vec::new(),
        1 => vec![show, ('\u{E8A7}', i18n::t("perch.pages.convert.open"), Act::OpenMade)],
        _ => vec![show],
    }
}

/// File converter: drop, choose format, progress, result.
fn desk(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    card(g, t, DESK, R_LARGE);
    let over = s.over.filter(|_| !matches!(s.job, Job::Running { .. }));
    if s.job == Job::Empty || over.is_some() {
        let middle = |y: f32| Rect::new(DESK.x + 16.0, y, DESK.w - 32.0, 22.0);
        let (line, title, note) = match over {
            Some(true) => (s.accent(), i18n::t("perch.pages.convert.drop_to_convert"), ""),
            Some(false) => (t.late, i18n::t("perch.pages.convert.this_file_cant_be"), i18n::t("perch.pages.convert.pictures_sound_video_pdf")),
            None => (t.veil.a(0.25), i18n::t("perch.pages.convert.drag_a_file_here"), i18n::t("perch.pages.convert.pictures_sound_video_pdf_2")),
        };
        g.stroke(DESK.inset(8.0), R_MEDIUM, 1.5, line);
        g.icon('\u{E896}', Rect::new(DESK.x, 72.0, DESK.w, 36.0), 280, if over.is_some() { line } else { t.dim });
        g.text(title, middle(116.0), STRONG.align(Align::Center), t.ink);
        return g.text(note, middle(140.0), SMALL.align(Align::Center), t.dim);
    }
    let bottom = Rect::new(DESK.x + 16.0, 176.0, DESK.w - 32.0, 18.0);
    let head = |g: &mut Gfx, icon: char, title: &str, note: &str, note_ink: Color| {
        let sign = Rect::new(DESK.x + 16.0, 62.0, 42.0, 42.0);
        g.fill(sign, R_MEDIUM, t.veil.a(0.07));
        g.icon(icon, sign, 200, s.accent());
        g.text(title, Rect::new(DESK.x + 72.0, 62.0, DESK.w - 130.0, 22.0), TITLE, t.ink);
        g.text(note, Rect::new(DESK.x + 72.0, 84.0, DESK.w - 130.0, 18.0), SMALL, note_ink);
        plate::hover(g, t, DESK_CLOSE, R_MEDIUM, s.hover == Some(Act::DropJob));
        g.icon('\u{E711}', DESK_CLOSE, 120, t.dim);
    };
    let button = |g: &mut Gfx, r: Rect, act: Act| {
        g.fill(r, R_MEDIUM, t.veil.a(0.08));
        plate::hover(g, t, r, R_MEDIUM, s.hover == Some(act));
    };
    match &s.job {
        Job::Empty => {}
        Job::Ready(f) => {
            head(g, kind_icon(f.kind), &f.title(), if f.lacks_office { "" } else { i18n::t("perch.pages.convert.make_it") }, t.dim);
            if f.lacks_office {
                let middle = |y: f32| Rect::new(DESK.x + 16.0, y, DESK.w - 32.0, 22.0);
                g.text(i18n::t("perch.pages.convert.this_needs_microsoft_office"), middle(126.0), BODY.align(Align::Center), t.ink);
                return g.text(i18n::t("perch.pages.convert.libreoffice_is_free_windows"), middle(148.0), SMALL.align(Align::Center), t.dim);
            }
            let all = f.offers();
            for (i, to) in all.iter().enumerate() {
                let r = chip(i, all.len());
                button(g, r, Act::Make(*to));
                g.text(to.label(), r, STRONG.align(Align::Center), t.ink);
            }
            let note = match f.skipped {
                0 if f.kind == convert::Kind::Picture && f.paths.len() > 1 => i18n::t("perch.pages.convert.pdf_puts_them_all").to_string(),
                0 => i18n::t("perch.pages.convert.the_new_file_is").to_string(),
                n => i18n::tf("perch.pages.convert.n_left_out", &[("n", &n)]),
            };
            g.text(&note, bottom, SMALL, t.dim);
        }
        Job::Running { files, to, part } => {
            head(g, kind_icon(files.kind), &files.title(), &i18n::tf("perch.pages.convert.making", &[("to", &to.label())]), t.dim);
            let bar = Rect::new(DESK.x + 16.0, 140.0, DESK.w - 32.0, 6.0);
            g.fill(bar, 3.0, s.accent().a(0.25));
            g.fill(Rect::new(bar.x, bar.y, (bar.w * part).max(6.0), bar.h), 3.0, s.accent());
            // Office does not say how much it has finished.
            let note = if files.kind.needs_office() && *part == 0.0 { i18n::t("perch.pages.convert.office_is_working_in").to_string() } else { percent(*part) };
            g.text(&note, Rect::new(bar.x, 152.0, bar.w, 18.0), SMALL.align(Align::Right), t.dim);
        }
        Job::Done(o) => {
            let note = match (o.failed, o.made.len()) {
                (0, _) => i18n::t("perch.pages.convert.saved_next_to_the").to_string(),
                (_, 0) => o.why.to_string(),
                (n, _) => i18n::tf("perch.pages.convert.n_failed", &[("n", &n), ("why", &o.why)]),
            };
            head(g, if o.made.is_empty() { '\u{E783}' } else { '\u{E73E}' }, &done_title(o), &note, if o.failed > 0 { t.late } else { t.dim });
            let all = after(o);
            for (i, (icon, name, act)) in all.iter().enumerate() {
                let r = chip(i, all.len());
                button(g, r, *act);
                let w = g.width(name, STRONG) + 26.0;
                let x = r.x + (r.w - w) / 2.0;
                g.icon(*icon, Rect::new(x, r.y, 18.0, r.h), 150, t.ink);
                g.text(name, Rect::new(x + 26.0, r.y, w, r.h), STRONG, t.ink);
            }
        }
    }
}

fn kind_icon(k: convert::Kind) -> char {
    match k {
        convert::Kind::Picture => PICTURE,
        convert::Kind::Sound => '\u{EC4F}',
        convert::Kind::Video => '\u{E714}',
        convert::Kind::Pdf | convert::Kind::Document => '\u{E8A5}',
        convert::Kind::Sheet => '\u{E80A}',
        convert::Kind::Slides => '\u{E8A1}',
    }
}

pub fn done_title(o: &convert::Outcome) -> String {
    match &o.made[..] {
        [] => i18n::t("perch.pages.convert.couldnt_convert").into(),
        [one] => convert::name_of(one),
        many => i18n::tf("perch.pages.convert.n_ready", &[("n", &many.len())]),
    }
}
