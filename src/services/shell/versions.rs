//! Programs that live in a folder named after their version, such as "Discord\\app-1.0.9\\Discord.exe". An update
//! moves them to a new folder: a pin that keeps the old path opens nothing and does not know the new windows.

use std::path::{Path, PathBuf};

/// Where the program at `path` should be opened from now; None if that is still `path`.
pub fn moved_to(path: &str) -> Option<String> {
    let (base, tail) = split(Path::new(path))?;
    // The starter beside the version folders stays in place through every update.
    let starter = base.join(tail.file_name()?);
    if starter.is_file() {
        return Some(starter.to_string_lossy().into_owned());
    }
    // Two versions may be kept side by side on purpose: one that is still there is left alone.
    if Path::new(path).is_file() {
        return None;
    }
    let folders = std::fs::read_dir(base).ok()?.flatten();
    let versions = folders.filter_map(|f| Some((version(&f.file_name().to_string_lossy())?, f.path().join(&tail))));
    versions.filter(|(_, exe)| exe.is_file()).max().map(|(_, exe)| exe.to_string_lossy().into_owned())
}

/// The folder that holds the versions, and the way from a version to the program.
fn split(path: &Path) -> Option<(PathBuf, PathBuf)> {
    if !path.is_absolute() || !path.extension()?.eq_ignore_ascii_case("exe") {
        return None;
    }
    let folder = path.ancestors().skip(1).find(|p| p.file_name().is_some_and(|n| version(&n.to_string_lossy()).is_some()))?;
    Some((folder.parent()?.into(), path.strip_prefix(folder).ok()?.into()))
}

/// "1.0.9275", "app-1.0.9275": at least three numbers, so that a year or "Python 3.12" is not taken for one.
fn version(folder: &str) -> Option<Vec<u64>> {
    let number = match folder.rsplit_once('-') {
        Some((name, number)) if !name.is_empty() && name.chars().all(char::is_alphabetic) => number,
        Some(_) => return None,
        None => folder,
    };
    let parts: Option<Vec<u64>> = number.split('.').map(|n| n.parse().ok()).collect();
    parts.filter(|p| p.len() >= 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("winperch-versions-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&dir);
            Self(dir)
        }

        fn path(&self, file: &str) -> String {
            self.0.join(file).to_string_lossy().into_owned()
        }

        fn with(&self, file: &str) -> String {
            let path = self.0.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "").unwrap();
            path.to_string_lossy().into_owned()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn only_versions_are_versions() {
        assert_eq!(version("phoenix-2.0.102170"), Some(vec![2, 0, 102170]));
        assert_eq!(version("1.2.3.4"), Some(vec![1, 2, 3, 4]));
        assert!(["Python 3.12", "2024.1", "app", "-1.2.3", "my-app-1.2.3", "1.2.x", ""].into_iter().all(|v| version(v).is_none()));
    }

    #[test]
    fn a_pin_follows_the_starter_even_while_the_old_version_is_there() {
        let f = Folder::new("starter");
        let old = f.with("app-1.0.9\\Discord.exe");
        let starter = f.with("Discord.exe");
        assert_eq!(moved_to(&old), Some(starter.clone()));
        assert_eq!(moved_to(&f.path("phoenix-2.0.1\\Discord.exe")), Some(starter.clone()));
        assert_eq!(moved_to(&starter), None);
    }

    #[test]
    fn without_a_starter_the_newest_version_takes_over_only_from_a_lost_one() {
        let f = Folder::new("newest");
        let (nine, _ten) = (f.with("app-1.0.9\\bin\\a.exe"), f.with("app-1.0.10\\bin\\a.exe"));
        f.with("app-1.0.11\\other.exe");
        assert_eq!(moved_to(&nine), None);
        assert_eq!(moved_to(&f.path("app-1.0.8\\bin\\a.exe")), Some(f.path("app-1.0.10\\bin\\a.exe")));
        assert_eq!(moved_to(&f.path("app-1.0.8\\bin\\b.exe")), None);
    }

    #[test]
    fn other_targets_are_left_alone() {
        for t in ["shell:AppsFolder\\Brave", "winperch:notes", "C:\\Yok\\a.exe", "C:\\Yok\\1.2.3\\a.lnk", "klasor:Oyun", ""] {
            assert_eq!(moved_to(t), None, "{t}");
        }
    }
}
