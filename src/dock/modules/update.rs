//! A newer WinPerch is there: shown only then, opens its page on the perch.

use super::{BUTTON, Facts, Module};
use crate::gfx::{Gfx, Rect};
use crate::i18n;
use crate::service::News;
use crate::theme::Theme;
use crate::update::State;
use crate::window::{self, WM_SETTINGS};

#[derive(Default)]
pub struct Update(State);

impl Module for Update {
    fn name(&self) -> &'static str {
        "update"
    }

    fn width(&self, _: &Facts) -> Option<f32> {
        matches!(self.0, State::Available(_) | State::Downloading { .. } | State::Failed(..)).then_some(BUTTON)
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, _: &Facts, _: bool) {
        g.icon('\u{E896}', r, 150, t.accent());
    }

    fn label(&self, _: &Facts, _: f32) -> String {
        match &self.0 {
            State::Available(v) => i18n::tf("update.available", &[("version", v)]),
            State::Downloading { version, .. } => i18n::tf("update.downloading", &[("version", version)]),
            State::Failed(..) => i18n::t("update.failed").into(),
            _ => i18n::t("update.title").into(),
        }
    }

    fn click(&self) -> Option<&'static str> {
        // Tests must not reach a running WinPerch.
        if !cfg!(test) {
            window::tell(crate::perch::CLASS, WM_SETTINGS, crate::perch::OPEN_UPDATE);
        }
        None
    }

    fn news(&mut self, n: &News) {
        // Looking again in the daily check must not make the button blink.
        if let News::Update(state) = n
            && !matches!(state, State::Checking | State::CheckFailed)
        {
            self.0 = state.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dock::modules::tests::facts;
    use crate::update::Version;

    #[test]
    fn takes_room_only_while_there_is_an_update() {
        let (mut m, f) = (Update::default(), facts(true));
        assert_eq!(m.width(&f), None);
        m.news(&News::Update(State::Available(Version::parse("9.0.0").unwrap())));
        assert!(m.width(&f).is_some() && m.label(&f, 0.0).contains("9.0.0"));
        m.news(&News::Update(State::Checking));
        assert!(m.width(&f).is_some());
        m.news(&News::Update(State::Latest));
        assert_eq!(m.width(&f), None);
    }
}
