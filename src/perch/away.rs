//! What happened while full screen; summed up in one line on returning to the desktop.

use crate::i18n;

pub struct Away {
    /// Notification count when going full screen.
    before: u32,
    /// Bubbles that could not be shown, such as conversion finished.
    said: Vec<String>,
}

impl Away {
    pub fn new(notes: u32) -> Self {
        Self { before: notes, said: Vec::new() }
    }

    pub fn missed(&mut self, title: String) {
        if !title.is_empty() && !self.said.contains(&title) {
            self.said.push(title);
        }
    }

    /// None if nothing was missed.
    pub fn summary(&self, notes: u32) -> Option<String> {
        let mut all = self.said.clone();
        let new = notes.saturating_sub(self.before);
        if new > 0 {
            all.insert(0, if new == 1 { i18n::t("perch.away.1_new_notification").into() } else { i18n::tf("common.n_new_notifications", &[("n", &new)]) });
        }
        (!all.is_empty()).then(|| all.join(" · "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tells_only_what_was_missed() {
        let mut a = Away::new(2);
        assert_eq!((a.summary(2), a.summary(0)), (None, None));
        assert!(a.summary(5).unwrap().starts_with('3'));
        a.missed("Bitti".into());
        a.missed("Bitti".into());
        assert_eq!(a.summary(2).as_deref(), Some("Bitti"));
        assert!(a.summary(3).unwrap().ends_with(" · Bitti"));
    }
}
