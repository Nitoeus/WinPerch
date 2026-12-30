//! Pins and folders: the start menu's are in `start-pins.txt`, the dock's in `dock-pins.txt`.

use crate::search::Hit;
use crate::{disk, i18n};
use std::path::PathBuf;

#[derive(Clone, PartialEq, Debug)]
pub enum Pin {
    /// Target of the program.
    App(String),
    Folder { name: String, apps: Vec<String> },
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Pins(pub Vec<Pin>);

fn path() -> PathBuf {
    crate::log::dir().join("start-pins.txt")
}

/// Shown in a menu never edited, after frequently used ones.
const FIRST: [&str; 14] = [
    "Microsoft.Windows.Explorer", "windows.immersivecontrolpanel", "MSEdge", "Chrome", "Brave", "Firefox", "Microsoft.WindowsNotepad", "notepad.exe", "Microsoft.WindowsCalculator", "win32calc.exe",
    "Microsoft.Paint", "mspaint.exe", "SnippingTool.exe", "Microsoft.Windows.ControlPanel",
];
const SEED: usize = 12;

impl Pins {
    /// None if never edited. While the file cannot be read there are none; they come back with `save`.
    pub fn load() -> Option<Self> {
        match disk::read(&path()) {
            Some(text) if text.is_empty() && !path().exists() => None,
            text => Some(Self::parse(&text.unwrap_or_default())),
        }
    }

    pub fn save(&mut self) {
        if let Some(text) = disk::missed(&path()) {
            self.take_in(Self::parse(&text));
        }
        disk::write(&path(), &self.text());
    }

    /// Adds, behind its own, those it does not have.
    pub fn take_in(&mut self, others: Self) {
        for p in others.0 {
            match p {
                Pin::App(t) => self.add(&t),
                Pin::Folder { name, mut apps } => {
                    apps.retain(|t| !self.has(t));
                    if !apps.is_empty() {
                        self.0.push(Pin::Folder { name, apps });
                    }
                }
            }
        }
    }

    pub fn parse(text: &str) -> Self {
        let pin = |line: &str| {
            let mut parts = line.split('\t').map(String::from);
            match parts.next()?.as_str() {
                "p" => parts.next().map(Pin::App),
                "k" => Some(Pin::Folder { name: parts.next()?, apps: parts.filter(|a| !a.is_empty()).collect() }),
                _ => None,
            }
        };
        Self(text.lines().filter_map(pin).collect())
    }

    fn text(&self) -> String {
        let line = |p: &Pin| match p {
            Pin::App(t) => format!("p\t{t}\n"),
            Pin::Folder { name, apps } => format!("k\t{}\t{}\n", name.replace(['\t', '\n', '\r'], " "), apps.join("\t")),
        };
        self.0.iter().map(line).collect()
    }

    /// Without a file: frequently used, then Windows' well-known programs.
    pub fn seed(apps: &[Hit], used: &[String]) -> Self {
        let mut all: Vec<String> = used.iter().take(SEED).cloned().collect();
        for id in FIRST {
            let found = apps.iter().find(|h| h.target.rsplit('\\').next().is_some_and(|t| t.to_lowercase().starts_with(&id.to_lowercase())));
            if let Some(h) = found.filter(|h| !all.contains(&h.target)) {
                all.push(h.target.clone());
            }
        }
        all.truncate(SEED);
        Self(all.into_iter().map(Pin::App).collect())
    }

    /// All programs, including those in folders.
    pub fn targets(&self) -> Vec<String> {
        self.0.iter().flat_map(|p| match p {
            Pin::App(t) => std::slice::from_ref(t),
            Pin::Folder { apps, .. } => &apps[..],
        }).cloned().collect()
    }

    pub fn has(&self, target: &str) -> bool {
        self.0.iter().any(|p| match p {
            Pin::App(t) => t == target,
            Pin::Folder { apps, .. } => apps.iter().any(|t| t == target),
        })
    }

    pub fn add(&mut self, target: &str) {
        if !self.has(target) {
            self.0.push(Pin::App(target.into()));
        }
    }

    /// Removes it wherever it is; folders stay even if they become empty.
    pub fn remove(&mut self, target: &str) {
        self.0.retain(|p| *p != Pin::App(target.into()));
        for p in &mut self.0 {
            if let Pin::Folder { apps, .. } = p {
                apps.retain(|t| t != target);
            }
        }
    }

    /// Another target takes the place of this one. If it is already here, only the old one goes.
    pub fn replace(&mut self, old: &str, new: &str) {
        if self.has(new) {
            return self.remove(old);
        }
        let all = self.0.iter_mut().flat_map(|p| match p {
            Pin::App(t) => std::slice::from_mut(t),
            Pin::Folder { apps, .. } => &mut apps[..],
        });
        all.filter(|t| *t == old).for_each(|t| *t = new.into());
    }

    pub fn new_folder(&mut self) -> usize {
        self.0.push(Pin::Folder { name: i18n::t("shell.pins.new_folder").into(), apps: Vec::new() });
        self.0.len() - 1
    }

    /// Moves `from` before `before`.
    pub fn shift(&mut self, from: usize, before: usize) {
        if from < self.0.len() {
            let p = self.0.remove(from);
            let to = if before > from { before - 1 } else { before };
            self.0.insert(to.min(self.0.len()), p);
        }
    }

    /// Drops a program on another: if that is not a folder the two become a folder. A folder does not go into
    /// a folder.
    pub fn join(&mut self, from: usize, into: usize) {
        let Some(Pin::App(app)) = self.0.get(from).cloned() else { return };
        if from == into {
            return;
        }
        match self.0.get_mut(into) {
            Some(Pin::Folder { apps, .. }) => apps.push(app),
            Some(other) => {
                let Pin::App(first) = other.clone() else { return };
                *other = Pin::Folder { name: i18n::t("shell.pins.folder").into(), apps: vec![first, app] };
            }
            None => return,
        }
        self.0.remove(from);
    }

    pub fn apps(&self, folder: usize) -> &[String] {
        match self.0.get(folder) {
            Some(Pin::Folder { apps, .. }) => apps,
            _ => &[],
        }
    }

    pub fn name(&self, folder: usize) -> &str {
        match self.0.get(folder) {
            Some(Pin::Folder { name, .. }) => name,
            _ => "",
        }
    }

    pub fn rename(&mut self, folder: usize, to: String) {
        if let Some(Pin::Folder { name, .. }) = self.0.get_mut(folder) {
            *name = to;
        }
    }

    /// Puts into a folder or takes out of one. A program stays in one place.
    pub fn toggle(&mut self, folder: usize, target: &str) {
        let Some(Pin::Folder { name, mut apps }) = self.0.get(folder).cloned() else { return };
        let inside = apps.iter().position(|t| t == target);
        match inside {
            Some(i) => drop(apps.remove(i)),
            None => {
                // The folder's place is written afterwards so it does not shift when a pin before it is
                // deleted.
                apps.push(target.into());
                for (i, p) in self.0.iter_mut().enumerate() {
                    if let Pin::Folder { apps, .. } = p
                        && i != folder
                    {
                        apps.retain(|t| t != target);
                    }
                }
            }
        }
        self.0[folder] = Pin::Folder { name, apps };
    }

    /// Deletes the standalone twins of those in the folder; returns the new index of what was at `at`.
    pub fn tidy(&mut self, folder: usize, at: usize) -> usize {
        let apps = self.apps(folder).to_vec();
        let alone = |p: &Pin| matches!(p, Pin::App(t) if apps.contains(t));
        let before = self.0.iter().take(at).filter(|p| alone(p)).count();
        self.0.retain(|p| !alone(p));
        at - before
    }

    /// Moves out of the folder to the menu.
    pub fn take_out(&mut self, folder: usize, i: usize) {
        if let Some(Pin::Folder { apps, .. }) = self.0.get_mut(folder)
            && i < apps.len()
        {
            let app = apps.remove(i);
            self.0.insert(folder + 1, Pin::App(app));
        }
    }

    /// Removes the folder; its contents are laid out in its place.
    pub fn ungroup(&mut self, folder: usize) {
        if let Some(Pin::Folder { apps, .. }) = self.0.get(folder).cloned() {
            self.0.splice(folder..=folder, apps.into_iter().map(Pin::App));
        }
    }

    /// Reorders inside the folder.
    pub fn shift_inside(&mut self, folder: usize, from: usize, before: usize) {
        if let Some(Pin::Folder { apps, .. }) = self.0.get_mut(folder)
            && from < apps.len()
        {
            let app = apps.remove(from);
            let to = if before > from { before - 1 } else { before };
            apps.insert(to.min(apps.len()), app);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pins(all: &[&str]) -> Pins {
        Pins(all.iter().map(|t| Pin::App(t.to_string())).collect())
    }

    fn folder(name: &str, apps: &[&str]) -> Pin {
        Pin::Folder { name: name.into(), apps: apps.iter().map(|a| a.to_string()).collect() }
    }

    #[test]
    fn survives_saving() {
        let mut p = pins(&["shell:AppsFolder\\a", "b"]);
        p.0.push(folder("Oyun\tlar", &["c", "d"]));
        p.0.push(folder("Boş", &[]));
        let back = Pins::parse(&p.text());
        assert_eq!((back.0.len(), back.name(2), back.apps(2).len(), back.apps(3).len()), (4, "Oyun lar", 2, 0));
        assert_eq!(Pins::parse("bozuk\n\nx\ty"), Pins::default());
    }

    #[test]
    fn those_found_again_go_behind_the_new_ones() {
        let mut p = pins(&["x", "b"]);
        let mut old = pins(&["a", "b"]);
        old.0.extend([folder("k", &["c", "x"]), folder("l", &["b"])]);
        p.take_in(old);
        assert_eq!(p.0, [Pin::App("x".into()), Pin::App("b".into()), Pin::App("a".into()), folder("k", &["c"])]);
    }

    #[test]
    fn dropping_one_on_another_makes_a_folder() {
        let mut p = pins(&["a", "b", "c"]);
        p.join(0, 2);
        assert_eq!((p.0.len(), p.apps(1)), (2, &["c".to_string(), "a".to_string()][..]));
        p.join(0, 1);
        assert_eq!((p.0.len(), p.apps(0).len()), (1, 3));
        p.join(0, 0);
        p.take_out(0, 1);
        assert_eq!(p.0[1], Pin::App("a".into()));
        p.ungroup(0);
        assert_eq!(p, pins(&["c", "b", "a"]));
    }

    #[test]
    fn a_replaced_program_keeps_its_place() {
        let mut p = pins(&["a", "b"]);
        p.0.push(folder("k", &["c", "d"]));
        p.replace("a", "x");
        p.replace("c", "y");
        assert_eq!(p.0, [Pin::App("x".into()), Pin::App("b".into()), folder("k", &["y", "d"])]);
        // Never the same program twice.
        p.replace("y", "b");
        assert_eq!(p.0, [Pin::App("x".into()), Pin::App("b".into()), folder("k", &["d"])]);
    }

    #[test]
    fn order_changes_without_losing_any() {
        let mut p = pins(&["a", "b", "c"]);
        p.shift(0, 3);
        assert_eq!(p, pins(&["b", "c", "a"]));
        p.shift(2, 0);
        assert_eq!(p, pins(&["a", "b", "c"]));
        p.shift(1, 1);
        p.shift(1, 2);
        assert_eq!(p, pins(&["a", "b", "c"]));
    }

    #[test]
    fn a_program_stays_in_one_place() {
        let mut p = pins(&["a", "b"]);
        p.0.push(folder("k", &[]));
        p.toggle(2, "a");
        p.toggle(2, "z");
        let at = p.tidy(2, 2);
        assert_eq!((at, p.0.len(), p.apps(1).len()), (1, 2, 2));
        p.toggle(1, "z");
        assert!(!p.has("z") && p.has("a"));
        p.remove("a");
        assert_eq!(p.0, [Pin::App("b".into()), folder("k", &[])]);
    }
}
