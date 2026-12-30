//! Notes on disk: one plain text file each in `notes`, so they can be read without WinPerch, and one list with
//! everything else about them (colour, place on the desktop, when changed or deleted).

use crate::{checks, disk, log, reminders, sys};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

const LIST: &str = "notes.list";
/// Deleted notes can be brought back this long, in seconds.
const KEPT: i64 = 30 * 86_400;
/// Letters of the first lines shown in the list.
const SHOWN: usize = 90;

/// A note standing on the desktop: left, top, width and height in screen pixels.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Desk {
    pub place: [i32; 4],
    /// Above other windows.
    pub top: bool,
}

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Note {
    pub id: u64,
    pub text: String,
    /// Local time in seconds, as everywhere below.
    pub changed: i64,
    pub color: usize,
    pub deleted: Option<i64>,
    pub desk: Option<Desk>,
    /// When the perch reminds of it; kept in a list of its own, see `reminders`.
    pub due: Option<i64>,
    unsaved: bool,
}

/// What a note loses when it is deleted; given back if that is undone.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Lost {
    pub due: Option<i64>,
    pub desk: Option<Desk>,
}

impl Note {
    /// First line that has something on it.
    pub fn title(&self) -> &str {
        self.lines().next().map_or("", checks::bare)
    }

    /// The beginning of the rest, on one line.
    pub fn more(&self) -> String {
        self.lines().skip(1).map(checks::bare).flat_map(|l| l.chars().chain([' '])).take(SHOWN).collect::<String>().trim_end().into()
    }

    fn lines(&self) -> impl Iterator<Item = &str> {
        self.text.lines().map(str::trim).filter(|l| !l.is_empty())
    }

    pub fn is_empty(&self) -> bool {
        self.text.trim().is_empty()
    }

    fn listed(&self) -> String {
        let desk = self.desk.map_or("-".into(), |d| format!("{},{},{},{},{}", d.place[0], d.place[1], d.place[2], d.place[3], d.top as u8));
        format!("{} {} {} {} {desk}\n", self.id, self.changed, self.color, self.deleted.unwrap_or(0))
    }

    /// Everything but the text, from a line of the list.
    fn from_list(line: &str) -> Option<Self> {
        let mut parts = line.split(' ');
        let mut number = || parts.next()?.parse::<i64>().ok();
        let (id, changed, color, deleted) = (number()? as u64, number()?, number()? as usize, number()?);
        let desk = parts.next()?;
        let desk: Vec<i32> = desk.split(',').filter_map(|v| v.parse().ok()).collect();
        let desk = match desk[..] {
            [x, y, w, h, top] => Some(Desk { place: [x, y, w, h], top: top == 1 }),
            _ => None,
        };
        Some(Self { id, changed, color, deleted: (deleted > 0).then_some(deleted), desk, ..Self::default() })
    }
}

pub fn dir() -> PathBuf {
    log::dir().join("notes")
}

/// Does any note stand on the desktop? Reads only the list.
pub fn any_on_desk(dir: &Path) -> bool {
    listed(dir).values().any(|n| n.desk.is_some() && n.deleted.is_none())
}

/// Empty as long as the list cannot be read.
fn listed(dir: &Path) -> HashMap<u64, Note> {
    from_text(&disk::read(&dir.join(LIST)).unwrap_or_default())
}

fn from_text(list: &str) -> HashMap<u64, Note> {
    list.lines().filter_map(Note::from_list).map(|n| (n.id, n)).collect()
}

/// Notes in the folder: their id and file.
fn files(dir: &Path) -> impl Iterator<Item = (u64, PathBuf)> {
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|f| f.path());
    all.filter(|p| p.extension().is_some_and(|e| e == "txt")).filter_map(|p| Some((p.file_stem()?.to_str()?.parse().ok()?, p)))
}

/// The text of a note, only if every letter of it can be read.
fn read(path: &Path) -> Option<String> {
    let text = disk::patiently(|| std::fs::read_to_string(path)).inspect_err(|e| log::line(&format!("could not read a note: {e}"))).ok()?;
    Some(text.trim_start_matches('\u{FEFF}').replace("\r\n", "\n"))
}

/// The time of a note the list does not know is in its name.
fn unlisted(id: u64) -> Note {
    Note { id, changed: (id / 1000) as i64, ..Note::default() }
}

/// Adds a note without touching the others: the process showing them may be changing those right now.
pub fn jot(dir: &Path, text: &str, now: i64) -> bool {
    if let Err(e) = std::fs::create_dir_all(dir) {
        log::line(&format!("could not save a note: {e}"));
        return false;
    }
    let taken = |id: &u64| dir.join(format!("{id}.txt")).exists();
    // Away from the ids `Store::add` gives in the same second.
    let id = (now as u64 * 1000 + 500..).find(|id| !taken(id)).unwrap_or(0);
    disk::write(&dir.join(format!("{id}.txt")), text)
}

/// First line of a note that is there and not deleted.
pub fn title(dir: &Path, id: u64) -> Option<String> {
    let about = listed(dir).remove(&id).unwrap_or(unlisted(id));
    let note = Some(Note { text: read(&dir.join(format!("{id}.txt")))?, ..about }).filter(|n| n.deleted.is_none() && !n.is_empty())?;
    Some(note.title().chars().take(80).collect())
}

/// The notes changed last. Reads only as many files as needed and changes nothing.
pub fn last(dir: &Path, most: usize) -> Vec<Note> {
    let mut known = listed(dir);
    let mut all: Vec<(Note, PathBuf)> = files(dir).map(|(id, p)| (known.remove(&id).unwrap_or(unlisted(id)), p)).filter(|(n, _)| n.deleted.is_none()).collect();
    all.sort_by_key(|(n, _)| std::cmp::Reverse((n.changed, n.id)));
    all.into_iter().filter_map(|(n, p)| Some(Note { text: read(&p)?, ..n })).filter(|n| !n.is_empty()).take(most).collect()
}

#[derive(Default)]
pub struct Store {
    dir: PathBuf,
    /// In no particular order; see `shown`.
    pub notes: Vec<Note>,
    /// What the list says of notes whose text could not be read: it stays in the list.
    unread: Vec<Note>,
    list_unsaved: bool,
}

impl Store {
    pub fn load(dir: &Path, now: i64) -> Self {
        let mut known = listed(dir);
        let mut s = Self { dir: dir.into(), ..Self::default() };
        for (id, p) in files(dir) {
            let about = known.remove(&id);
            match read(&p) {
                Some(text) => s.notes.push(Note { text, ..about.unwrap_or(unlisted(id)) }),
                // Left in place.
                None => s.unread.extend(about),
            }
        }
        let old = |n: &Note| n.is_empty() || n.deleted.is_some_and(|d| now - d > KEPT);
        for id in s.notes.iter().filter(|n| old(n)).map(|n| n.id).collect::<Vec<_>>() {
            s.erase(id);
        }
        s.read_reminders();
        s
    }

    /// The perch takes the ones off that it has told.
    pub fn read_reminders(&mut self) {
        let Some(all) = reminders::load(&self.dir) else { return };
        self.notes.iter_mut().for_each(|n| n.due = all.iter().find(|r| r.note == n.id).map(|r| r.due));
    }

    pub fn remind(&mut self, id: u64, due: Option<i64>) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id && n.due != due) {
            n.due = due;
            reminders::put(&self.dir, id, due);
        }
    }

    /// Takes in notes another process has added to the folder.
    pub fn adopt(&mut self) {
        for (id, p) in files(&self.dir).filter(|(id, _)| self.get(*id).is_none()).collect::<Vec<_>>() {
            if let Some(text) = read(&p) {
                let known = self.unread.iter().position(|n| n.id == id).map(|i| self.unread.swap_remove(i));
                self.notes.push(Note { text, ..known.unwrap_or(unlisted(id)) });
            }
        }
    }

    /// The list could not be read before: what was not changed since comes from there.
    fn take_in(&mut self, mut known: HashMap<u64, Note>) {
        for n in &mut self.notes {
            let Some(old) = known.remove(&n.id) else { continue };
            if n.color == 0 {
                n.color = old.color;
            }
            if !n.unsaved {
                n.changed = old.changed;
            }
            (n.deleted, n.desk) = (n.deleted.or(old.deleted), n.desk.or(old.desk));
        }
        self.unread = known.into_values().filter(|n| self.file(n.id).exists()).collect();
    }

    pub fn get(&self, id: u64) -> Option<&Note> {
        self.notes.iter().find(|n| n.id == id)
    }

    /// Changes something other than the text.
    pub fn change(&mut self, id: u64, f: impl FnOnce(&mut Note)) {
        if let Some(n) = self.notes.iter_mut().find(|n| n.id == id) {
            f(n);
            self.list_unsaved = true;
        }
    }

    pub fn write(&mut self, id: u64, text: &str) {
        self.change(id, |n| {
            n.text = text.into();
            n.changed = sys::now();
            n.unsaved = true;
        });
    }

    pub fn add(&mut self) -> u64 {
        let now = sys::now();
        let after = self.notes.iter().map(|n| n.id + 1).max().unwrap_or(0);
        let id = after.max(now as u64 * 1000);
        self.notes.push(Note { id, changed: now, ..Note::default() });
        id
    }

    /// Ids of the notes that have every word of `query`, last changed first.
    pub fn shown(&self, query: &str, deleted: bool) -> Vec<u64> {
        let query = crate::search::fold(query);
        let has = |n: &Note| {
            let text = crate::search::fold(&n.text);
            query.split_whitespace().all(|w| text.contains(w))
        };
        let mut all: Vec<&Note> = self.notes.iter().filter(|n| n.deleted.is_some() == deleted && has(n)).collect();
        all.sort_by_key(|n| std::cmp::Reverse((n.deleted.unwrap_or(n.changed), n.id)));
        all.iter().map(|n| n.id).collect()
    }

    pub fn deleted(&self) -> usize {
        self.notes.iter().filter(|n| n.deleted.is_some()).count()
    }

    pub fn delete(&mut self, id: u64) -> Lost {
        let lost = self.get(id).map_or(Lost::default(), |n| Lost { due: n.due, desk: n.desk });
        self.remind(id, None);
        self.change(id, |n| (n.deleted, n.desk) = (Some(sys::now()), None));
        lost
    }

    pub fn bring_back(&mut self, id: u64, lost: Lost) {
        self.change(id, |n| (n.deleted, n.desk) = (None, lost.desk));
        if lost.due.is_some() {
            self.remind(id, lost.due);
        }
    }

    /// The user moved on from this note: it goes if nothing is written on it.
    pub fn leave(&mut self, id: u64) {
        if self.get(id).is_some_and(|n| n.is_empty() && n.desk.is_none() && n.deleted.is_none()) {
            self.erase(id);
        }
    }

    fn file(&self, id: u64) -> PathBuf {
        self.dir.join(format!("{id}.txt"))
    }

    fn erase(&mut self, id: u64) {
        let file = self.file(id);
        if file.exists()
            && let Err(e) = std::fs::remove_file(file)
        {
            return log::line(&format!("could not delete a note: {e}"));
        }
        self.remind(id, None);
        self.notes.retain(|n| n.id != id);
        self.list_unsaved = true;
    }

    /// Writes what has changed. False if something could not be written; it is tried again next time.
    pub fn save(&mut self) -> bool {
        if !self.list_unsaved {
            return true;
        }
        if let Err(e) = std::fs::create_dir_all(&self.dir) {
            log::line(&format!("could not save the notes: {e}"));
            return false;
        }
        let mut done = true;
        for i in (0..self.notes.len()).filter(|i| self.notes[*i].unsaved).collect::<Vec<_>>() {
            let file = self.file(self.notes[i].id);
            let ok = disk::write(&file, &self.notes[i].text);
            self.notes[i].unsaved = !ok;
            done &= ok;
        }
        if let Some(list) = disk::missed(&self.dir.join(LIST)) {
            self.take_in(from_text(&list));
        }
        let list: String = self.notes.iter().chain(&self.unread).map(Note::listed).collect();
        done &= disk::write(&self.dir.join(LIST), &list);
        self.list_unsaved = !done;
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("winperch-notes-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn notes_survive_a_restart() {
        let dir = folder("restart");
        let mut s = Store::load(&dir, 0);
        let (a, b, c) = (s.add(), s.add(), s.add());
        assert!(a < b && b < c);
        s.write(a, "Alışveriş\n\n  süt\nekmek 🍞");
        s.write(b, "İkinci");
        s.change(b, |n| (n.color, n.desk) = (3, Some(Desk { place: [-1200, 40, 300, 260], top: true })));
        assert!(!any_on_desk(&dir) && s.save() && any_on_desk(&dir));
        let mut back = Store::load(&dir, sys::now());
        // The third had nothing on it.
        assert_eq!(back.notes.len(), 2);
        assert!(back.get(a) == s.get(a) && back.get(b) == s.get(b));
        let n = back.get(a).unwrap();
        assert_eq!((n.title(), n.more().as_str()), ("Alışveriş", "süt ekmek 🍞"));
        back.write(a, "  \n");
        back.leave(a);
        assert!(back.save() && Store::load(&dir, 0).get(a).is_none() && !dir.join(format!("{a}.txt")).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_reminder_stays_with_its_note_until_told_or_deleted() {
        let dir = folder("remind");
        let mut s = Store::load(&dir, 0);
        let (a, b) = (s.add(), s.add());
        s.write(a, "☐ süt al\n☑ ekmek");
        s.write(b, "ikinci");
        s.remind(a, Some(900));
        s.remind(b, Some(950));
        assert!(s.save() && title(&dir, a).as_deref() == Some("süt al") && s.get(a).unwrap().more() == "ekmek");
        let mut back = Store::load(&dir, 0);
        assert_eq!((back.get(a).unwrap().due, back.get(b).unwrap().due), (Some(900), Some(950)));
        reminders::put(&dir, a, None);
        back.read_reminders();
        back.delete(b);
        assert!(back.get(a).unwrap().due.is_none() && back.save() && reminders::load(&dir).unwrap().is_empty());
        assert_eq!((title(&dir, b), title(&dir, 5)), (None, None));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn undoing_a_deletion_gives_everything_back() {
        let dir = folder("undo");
        let mut s = Store::load(&dir, 0);
        let a = s.add();
        s.write(a, "süt al");
        let desk = Desk { place: [1, 2, 300, 200], top: true };
        s.change(a, |n| n.desk = Some(desk));
        s.remind(a, Some(900));
        let lost = s.delete(a);
        assert!(s.save() && reminders::load(&dir).unwrap().is_empty() && s.get(a).unwrap().desk.is_none());
        s.bring_back(a, lost);
        let n = s.get(a).unwrap();
        assert_eq!((n.deleted, n.desk, n.due, reminders::load(&dir).unwrap().len()), (None, Some(desk), Some(900), 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Another program holds the list, or a note, for a while and lets nobody read it.
    #[test]
    fn what_cannot_be_read_for_a_while_is_kept() {
        use std::os::windows::fs::OpenOptionsExt;
        let hold = |p: PathBuf| std::fs::OpenOptions::new().read(true).share_mode(0).open(p).unwrap();
        let dir = folder("held");
        let mut s = Store::load(&dir, 0);
        let (a, b, c) = (s.add(), s.add(), s.add());
        [a, b, c].iter().for_each(|id| s.write(*id, "x"));
        s.change(a, |n| n.color = 3);
        s.change(b, |n| n.color = 2);
        s.delete(c);
        assert!(s.save());
        let now = sys::now();
        let held = hold(dir.join(format!("{a}.txt")));
        let mut back = Store::load(&dir, now);
        back.write(b, "y");
        assert!(back.get(a).is_none() && back.save());
        drop(held);
        back.adopt();
        assert_eq!((back.get(a).unwrap().color, Store::load(&dir, now).get(a).unwrap().color), (3, 3));
        let held = hold(dir.join(LIST));
        let mut back = Store::load(&dir, now);
        back.write(b, "z");
        back.change(a, |n| n.color = 5);
        assert!(!back.save());
        drop(held);
        assert!(back.save());
        let last = Store::load(&dir, now);
        assert_eq!((last.get(a).unwrap().color, last.get(b).unwrap().color, last.get(b).unwrap().text.as_str(), last.deleted()), (5, 2, "z", 1));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A quick note from the perch while the notes are open.
    #[test]
    fn a_note_from_outside_joins_the_others() {
        let dir = folder("jot");
        let mut s = Store::load(&dir, 0);
        let a = s.add();
        s.write(a, "ilk");
        s.change(a, |n| (n.changed, n.color) = (100, 2));
        assert!(s.save() && jot(&dir, "kargo 4821", 5000) && jot(&dir, "ikinci", 5000));
        s.adopt();
        s.adopt();
        assert_eq!((s.notes.len(), s.shown("kargo", false).len()), (3, 1));
        // Seen the same with and without the list knowing them; a deleted one is not.
        let last_two = || last(&dir, 2).into_iter().map(|n| n.text).collect::<Vec<_>>();
        assert_eq!(last_two(), ["ikinci", "kargo 4821"]);
        s.delete(s.shown("ikinci", false)[0]);
        assert!(s.save());
        assert_eq!((last_two(), last(&dir, 9)[1].color), (vec!["kargo 4821".into(), "ilk".into()], 2));
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(last(&dir, 3).is_empty());
    }

    #[test]
    fn deleted_notes_wait_thirty_days() {
        let dir = folder("deleted");
        let mut s = Store::load(&dir, 0);
        let (a, b) = (s.add(), s.add());
        s.write(a, "gidecek");
        s.write(b, "kalacak");
        s.change(a, |n| n.desk = Some(Desk { place: [0; 4], top: false }));
        s.delete(a);
        assert!(s.save() && !any_on_desk(&dir));
        assert_eq!((s.shown("", false), s.shown("", true), s.deleted()), (vec![b], vec![a], 1));
        let now = sys::now();
        let mut near = Store::load(&dir, now + KEPT - 60);
        near.bring_back(a, Lost::default());
        assert_eq!(near.shown("", false).len(), 2);
        assert_eq!(Store::load(&dir, now + KEPT + 60).shown("", true), Vec::<u64>::new());
        assert_eq!(Store::load(&dir, now).shown("", false), vec![b]);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn files_from_elsewhere_and_broken_lists_do_no_harm() {
        let dir = folder("broken");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("1700000000000.txt"), "\u{FEFF}bir\r\niki").unwrap();
        std::fs::write(dir.join("benim.txt"), "başkasının").unwrap();
        std::fs::write(dir.join("5.txt"), [0xFF, 0xFE, 0x00]).unwrap();
        std::fs::write(dir.join(LIST), "çöp\n1700000000000 x\n7 1 1 0 -\n").unwrap();
        let mut s = Store::load(&dir, 0);
        assert_eq!(s.notes.iter().map(|n| (n.id, n.text.as_str(), n.changed)).collect::<Vec<_>>(), [(1_700_000_000_000, "bir\niki", 1_700_000_000)]);
        s.write(1_700_000_000_000, "yeni");
        assert!(s.save() && dir.join("benim.txt").exists() && dir.join("5.txt").exists());
        // A place that cannot be written to is told, and tried again.
        s.dir = dir.join("benim.txt");
        s.write(1_700_000_000_000, "daha yeni");
        assert!(!s.save());
        s.dir = dir.clone();
        assert!(s.save() && std::fs::read_to_string(dir.join("1700000000000.txt")).unwrap() == "daha yeni");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn every_word_searched_must_be_there() {
        let mut s = Store::default();
        let (a, b) = (s.add(), s.add());
        s.write(a, "Işık faturası\n120 lira");
        s.write(b, "Lira kuru");
        assert_eq!((s.shown("LIRA isik", false), s.shown("lira", false).len(), s.shown("yok", false).len()), (vec![a], 2, 0));
    }
}
