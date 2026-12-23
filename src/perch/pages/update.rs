//! A newer version: what it is, and the button that installs it. Opened from its bubble and from settings.

use super::*;
use crate::update::{self, State};

pub struct Update;

const CARD: Rect = Rect::new(LEFT, TOP_Y, INNER, 122.0);
const TEXT: Rect = Rect::new(LEFT + 50.0, TOP_Y + 14.0, INNER - 66.0, 22.0);
const NOTE: Rect = Rect::new(TEXT.x, TEXT.y + 23.0, TEXT.w, 18.0);
const BAR: Rect = Rect::new(LEFT + 16.0, TOP_Y + 74.0, INNER - 32.0, 6.0);
const BELOW: Rect = Rect::new(LEFT + 16.0, TOP_Y + 90.0, INNER - 32.0, 18.0);

/// Button `i` from the left; the first is the widest.
fn button(i: usize) -> Rect {
    const WIDE: f32 = 168.0;
    const W: f32 = 110.0;
    let x = if i == 0 { 0.0 } else { WIDE + 8.0 + (i - 1) as f32 * (W + 8.0) };
    Rect::new(LEFT + 16.0 + x, TOP_Y + 74.0, if i == 0 { WIDE } else { W }, 32.0)
}

/// Text and action of the buttons; the first is the main one.
fn buttons(s: &Scene) -> Vec<(&'static str, Act)> {
    let install = if update::installed() { i18n::t("update.install") } else { i18n::t("update.open_page") };
    let rest = [(i18n::t("update.notes"), Act::UpdateNotes), (i18n::t("update.later"), Act::UpdateLater)];
    match s.update {
        State::Available(_) => [(install, Act::InstallUpdate)].into_iter().chain(rest).collect(),
        State::Failed(..) => [(i18n::t("update.retry"), Act::InstallUpdate)].into_iter().chain(rest).collect(),
        State::Downloading { .. } | State::Checking => Vec::new(),
        _ => vec![(i18n::t("update.check"), Act::CheckUpdate)],
    }
}

/// How the last look went, for the settings.
pub fn status(s: &Scene) -> String {
    let note = match &s.update {
        State::Unknown => return update::CURRENT.into(),
        State::Checking => i18n::t("update.checking").into(),
        State::CheckFailed => i18n::t("update.check_failed").into(),
        State::Latest => i18n::t("update.latest").into(),
        State::Available(v) | State::Failed(v, _) => i18n::tf("update.available", &[("version", v)]),
        State::Downloading { version, .. } => i18n::tf("update.downloading", &[("version", version)]),
    };
    format!("{} · {note}", update::CURRENT)
}

impl Page for Update {
    fn view(&self) -> View {
        View::Update
    }

    fn name(&self) -> &'static str {
        i18n::t("update.title")
    }

    fn icon(&self) -> Option<char> {
        None
    }

    fn tab(&self) -> View {
        View::Settings
    }

    fn height(&self, _: &Scene) -> f32 {
        CARD.y + CARD.h + 16.0
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        z.extend(buttons(s).into_iter().enumerate().map(|(i, b)| (button(i), b.1)));
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        let t = &s.theme();
        card(g, t, CARD, R_LARGE);
        g.icon('\u{E896}', Rect::new(LEFT + 14.0, TOP_Y + 14.0, 26.0, 40.0), 190, s.accent());
        let (title, note) = match &s.update {
            State::Failed(_, why) => (i18n::t("update.failed").into(), why.clone()),
            State::Available(v) => (i18n::tf("update.available", &[("version", v)]), i18n::tf("update.current", &[("version", &update::CURRENT)])),
            State::Downloading { version, .. } => (i18n::tf("update.downloading", &[("version", version)]), i18n::t("update.downloading_note").into()),
            _ => ("WinPerch".into(), status(s)),
        };
        g.text(&title, TEXT, TITLE, t.ink);
        g.text(&note, NOTE, SMALL, t.dim);
        if let State::Downloading { done, whole, .. } = s.update {
            return progress(g, s, done, whole);
        }
        for (i, (name, act)) in buttons(s).into_iter().enumerate() {
            let (r, over) = (button(i), s.hover == Some(act));
            if i == 0 {
                g.fill(r, R_SMALL, t.accent());
                plate::hover(g, t, r, R_SMALL, over);
                g.text(name, r, SMALL.align(Align::Center), t.surface);
            } else {
                plate::button(g, t, r, name, over);
            }
        }
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        match (act, &app.scene.update) {
            (Act::CheckUpdate, _) => update::check_now(),
            (Act::InstallUpdate, State::Available(v) | State::Failed(v, _)) => update::install(*v),
            (Act::UpdateNotes, State::Available(v) | State::Failed(v, _)) => update::open_page(*v),
            (Act::UpdateLater, _) => app.close(false),
            _ => return false,
        }
        true
    }
}

fn progress(g: &mut Gfx, s: &Scene, done: u64, whole: u64) {
    let t = &s.theme();
    g.fill(BAR, 3.0, t.veil.a(0.14));
    if whole > 0 {
        let part = (done as f32 / whole as f32).clamp(0.0, 1.0);
        g.fill(Rect::new(BAR.x, BAR.y, (BAR.w * part).max(BAR.h), BAR.h), 3.0, s.accent());
        let mb = |n: u64| n as f32 / 1_048_576.0;
        g.text(&format!("{:.1} / {:.1} MB", mb(done), mb(whole)), BELOW, SMALL.align(Align::Right), t.dim);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perch::view::{self, tests::scene};
    use crate::update::Version;

    fn states() -> [(&'static str, State); 4] {
        let v = Version::parse("1.1.0").unwrap();
        [
            ("available", State::Available(v)),
            ("downloading", State::Downloading { version: v, done: 1_468_006, whole: 2_411_724 }),
            ("failed", State::Failed(v, "404".into())),
            ("latest", State::Latest),
        ]
    }

    #[test]
    fn buttons_stand_apart_inside_the_card() {
        for (name, state) in states() {
            let mut s = scene(View::Update);
            s.update = state;
            let mut z = Vec::new();
            Update.zones(&s, &mut z);
            assert_eq!(z.is_empty(), name == "downloading");
            assert!(z.iter().all(|(r, _)| r.x + r.w <= CARD.x + CARD.w && r.y + r.h <= CARD.y + CARD.h), "{name}");
            assert!(z.windows(2).all(|p| p[0].0.x + p[0].0.w < p[1].0.x), "{name}");
        }
    }

    /// `cargo test update_screens -- --ignored`
    #[test]
    #[ignore = "writes images into target/screens"]
    fn update_screens() {
        for (dark, (name, state)) in [true, false].into_iter().flat_map(|d| states().map(|s| (d, s))) {
            for view in [View::Update, View::Settings] {
                let mut s = scene(view);
                (s.dark, s.update, s.section, s.top) = (dark, state.clone(), Section::General, 99);
                let file = format!("update-{view:?}-{name}{}", if dark { "" } else { "-light" });
                crate::theme::snapshot(&file, view::CANVAS_W, view::CANVAS_H, |g| {
                    g.shadow(&view::cast(&view::shape(&s)));
                    view::draw(g, &s, &view::shape(&s), 1.0);
                });
            }
        }
    }
}
