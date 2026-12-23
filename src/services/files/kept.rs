//! Pinned clipboard items on disk: one file each in `clipboard`, named by its id. Text as is, pictures as PNG.

use crate::clips::{Clip, Picture, What};
use crate::log;
use std::path::{Path, PathBuf};

pub fn dir() -> PathBuf {
    log::dir().join("clipboard")
}

fn path(dir: &Path, id: u64, kind: &str) -> PathBuf {
    dir.join(format!("{id:020}.{kind}"))
}

pub fn save(dir: &Path, c: &Clip) {
    let (kind, data) = match &c.what {
        What::Text(t) => ("txt", t.as_bytes()),
        What::Picture(p) => ("png", &p.png[..]),
    };
    // Written under another name first: if cut short, no half item is left.
    let temp = path(dir, c.id, "tmp");
    let done = std::fs::create_dir_all(dir).and_then(|_| std::fs::write(&temp, data)).and_then(|_| std::fs::rename(&temp, path(dir, c.id, kind)));
    if let Err(e) = done {
        let _ = std::fs::remove_file(&temp);
        log::line(&format!("could not save the pinned clipboard item: {e}"));
    }
}

pub fn remove(dir: &Path, id: u64) {
    for file in ["txt", "png"].map(|kind| path(dir, id, kind)).iter().filter(|f| f.exists()) {
        if let Err(e) = std::fs::remove_file(file) {
            log::line(&format!("could not delete the pinned clipboard item: {e}"));
        }
    }
}

/// Last pinned first. Unreadable files are skipped and left in place.
pub fn load(dir: &Path) -> Vec<Clip> {
    let Ok(files) = std::fs::read_dir(dir) else { return Vec::new() };
    let mut all: Vec<Clip> = files.flatten().filter_map(|f| read(&f.path())).collect();
    all.sort_by_key(|c| std::cmp::Reverse(c.id));
    all
}

fn read(file: &Path) -> Option<Clip> {
    let id = file.file_stem()?.to_str()?.parse().ok()?;
    let what = match file.extension()?.to_str()? {
        "txt" => std::fs::read_to_string(file).map(What::Text).map_err(|e| e.to_string()),
        "png" => std::fs::read(file).map_err(|e| e.to_string()).and_then(|b| Picture::new(b).map_err(|e| e.to_string())).map(What::Picture),
        _ => return None,
    };
    let what = what.inspect_err(|e| log::line(&format!("could not read the pinned clipboard item: {e}"))).ok()?;
    Some(Clip { id, pinned: true, what })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clips::tests::{drawing, note};

    #[test]
    fn pinned_items_survive_a_restart() {
        let dir = std::env::temp_dir().join(format!("winperch-kept-{}", std::process::id()));
        assert!(load(&dir).is_empty());
        let all = [Clip { id: 7, pinned: true, ..note("bir\r\nşğı 🎂") }, Clip { id: 30, pinned: true, ..drawing(300, 200, [9, 90, 200]) }];
        all.iter().for_each(|c| save(&dir, c));
        std::fs::write(dir.join("5.png"), "broken").unwrap();
        std::fs::write(dir.join("notes.txt"), "someone else's").unwrap();
        let back = load(&dir);
        assert!(back.len() == 2 && back[0] == all[1] && back[1] == all[0]);
        remove(&dir, 30);
        remove(&dir, 99);
        assert!(load(&dir) == [all[0].clone()]);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
