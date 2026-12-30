//! Notification counts: which app has how many unseen notifications? The Windows notification centre's store
//! is only read; the notification text is not looked at, only its app and time are taken.

use crate::service::{News, Outbox, spawn};
use crate::{disk, log};
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime};
use windows::Win32::System::SystemInformation::GetSystemTimeAsFileTime;

const LOOK: Duration = Duration::from_secs(3);

pub enum Cmd {
    /// The app with this id came forward or left the front: its notifications were seen.
    Seen(Vec<String>),
    /// The notification panel opened.
    Bell,
    /// Do not wait for the next look.
    Look,
}

/// Counter of the dock's bell: those arrived since the panel was last opened. A real id cannot be empty.
pub const BELL: &str = "";

/// Lower-case app id and unseen notification count.
pub type Counts = HashMap<String, u32>;

struct Row {
    app: String,
    /// When it arrived, in Windows time.
    at: i64,
    /// Count given by the app itself; None for a toast notification.
    own: Option<u32>,
}

/// When apps' notifications were last looked at.
struct Seen {
    /// Older ones are never counted: notifications piled up at first launch must not count as new.
    since: i64,
    apps: HashMap<String, i64>,
}

impl Seen {
    fn read(text: &str, now: i64) -> Self {
        let mut lines = text.lines();
        let since = lines.next().and_then(|l| l.parse().ok()).unwrap_or(now);
        let apps = lines.filter_map(|l| l.split_once('\t')).filter_map(|(t, app)| Some((app.to_string(), t.parse().ok()?))).collect();
        Self { since, apps }
    }

    fn write(&self) -> String {
        let mut apps: Vec<_> = self.apps.iter().collect();
        apps.sort();
        apps.into_iter().fold(format!("{}\n", self.since), |all, (app, t)| format!("{all}{t}\t{app}\n"))
    }

    /// True if something new was seen.
    fn saw(&mut self, ids: &[String], rows: &[Row]) -> bool {
        let mut new = false;
        for r in rows.iter().filter(|r| r.own.is_none() && ids.iter().any(|i| i.to_lowercase() == r.app)) {
            let last = self.apps.entry(r.app.clone()).or_insert(self.since);
            new |= r.at > *last;
            *last = r.at.max(*last);
        }
        new
    }

    fn counts(&self, rows: &[Row]) -> Counts {
        let mut all = Counts::new();
        for r in rows.iter().filter(|r| r.own.is_none() && r.at > *self.apps.get(&r.app).unwrap_or(&self.since)) {
            *all.entry(r.app.clone()).or_default() += 1;
            if r.at > *self.apps.get(BELL).unwrap_or(&self.since) {
                *all.entry(BELL.into()).or_default() += 1;
            }
        }
        for (app, n) in rows.iter().filter_map(|r| Some((&r.app, r.own.filter(|n| *n > 0)?))) {
            let shown = all.entry(app.clone()).or_default();
            *shown = n.max(*shown);
        }
        all
    }
}

struct Hub {
    tx: Option<Sender<Cmd>>,
    subs: Vec<Outbox>,
    last: Counts,
}

static HUB: OnceLock<Mutex<Hub>> = OnceLock::new();

pub fn connect(out: Outbox) -> Sender<Cmd> {
    let hub = HUB.get_or_init(|| Mutex::new(Hub { tx: None, subs: Vec::new(), last: Counts::new() }));
    let mut g = hub.lock().unwrap_or_else(|e| e.into_inner());
    if !g.last.is_empty() {
        out.send(News::Counts(g.last.clone()));
    }
    g.subs.push(out);
    if let Some(tx) = &g.tx {
        return tx.clone();
    }
    let (tx, rx) = std::sync::mpsc::channel();
    g.tx = Some(tx.clone());
    drop(g);
    start(rx);
    tx
}

fn start(rx: Receiver<Cmd>) {
    spawn("notification counts", move || {
        let Some(file) = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("Microsoft\\Windows\\Notifications\\wpndatabase.db")) else { return Ok(()) };
        let kept = log::dir().join("seen.txt");
        let old = disk::read(&kept);
        let mut seen = Seen::read(old.as_deref().unwrap_or_default(), now());
        if old.is_some() {
            disk::write(&kept, &seen.write());
        }
        let (mut rows, mut stamp, mut told) = (Vec::new(), None, Counts::new());
        let mut silent = false;
        loop {
            let new = stamp_of(&file);
            if Some(new) != stamp {
                match read(&file) {
                    Ok(all) => (rows, stamp, silent) = (all, Some(new), false),
                    // Windows may briefly be unreadable while writing; retried next round.
                    Err(e) => {
                        if !std::mem::replace(&mut silent, true) {
                            log::line(&format!("could not read notification counts: {e}"));
                        }
                    }
                }
            }
            let counts = seen.counts(&rows);
            if counts != told {
                told = counts.clone();
                let hub = HUB.get_or_init(|| Mutex::new(Hub { tx: None, subs: Vec::new(), last: Counts::new() }));
                let mut g = hub.lock().unwrap_or_else(|e| e.into_inner());
                g.last = counts.clone();
                g.subs.retain(|o| o.send(News::Counts(counts.clone())));
            }
            match rx.recv_timeout(crate::quiet::pace(LOOK)) {
                Ok(Cmd::Seen(ids)) => {
                    if seen.saw(&ids, &rows) {
                        disk::write(&kept, &seen.write());
                    }
                }
                Ok(Cmd::Bell) => {
                    seen.apps.insert(BELL.into(), now());
                    disk::write(&kept, &seen.write());
                }
                Ok(Cmd::Look) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            }
        }
    });
}

fn now() -> i64 {
    let t = unsafe { GetSystemTimeAsFileTime() };
    (t.dwHighDateTime as i64) << 32 | t.dwLowDateTime as i64
}

/// When the file and its log were last written; checking this is much cheaper than reading.
fn stamp_of(file: &Path) -> [Option<SystemTime>; 2] {
    let log = PathBuf::from(format!("{}-wal", file.display()));
    [file, &log].map(|p| std::fs::metadata(p).and_then(|m| m.modified()).ok())
}

// Windows' own SQLite.
#[link(name = "winsqlite3", kind = "raw-dylib")]
unsafe extern "system" {
    fn sqlite3_open_v2(file: *const c_char, db: *mut *mut c_void, flags: c_int, vfs: *const c_char) -> c_int;
    fn sqlite3_close_v2(db: *mut c_void) -> c_int;
    fn sqlite3_busy_timeout(db: *mut c_void, ms: c_int) -> c_int;
    fn sqlite3_prepare_v2(db: *mut c_void, sql: *const c_char, len: c_int, row: *mut *mut c_void, tail: *mut *const c_char) -> c_int;
    fn sqlite3_step(row: *mut c_void) -> c_int;
    fn sqlite3_finalize(row: *mut c_void) -> c_int;
    fn sqlite3_column_text(row: *mut c_void, i: c_int) -> *const c_char;
    fn sqlite3_column_int64(row: *mut c_void, i: c_int) -> i64;
}

struct Base(*mut c_void);

impl Drop for Base {
    fn drop(&mut self) {
        unsafe { sqlite3_close_v2(self.0) };
    }
}

/// Content is requested only of the "badge" kind: it holds nothing but the count.
const QUESTION: &CStr = c"select h.PrimaryId, n.ArrivalTime, n.ExpiryTime, case n.Type when 'badge' then cast(n.Payload as text) end from Notification n join NotificationHandler h on h.RecordId = n.HandlerId where n.Type in ('toast', 'badge')";

fn read(file: &Path) -> Result<Vec<Row>, String> {
    const READ_ONLY: c_int = 1;
    const ROW: c_int = 100;
    const DONE: c_int = 101;
    let name = CString::new(file.to_string_lossy().as_bytes()).map_err(|e| e.to_string())?;
    let now = now();
    unsafe {
        let mut db = Base(null_mut());
        let code = sqlite3_open_v2(name.as_ptr(), &mut db.0, READ_ONLY, std::ptr::null());
        if code != 0 {
            return Err(format!("could not open, code {code}"));
        }
        sqlite3_busy_timeout(db.0, 300);
        let mut row = null_mut();
        let code = sqlite3_prepare_v2(db.0, QUESTION.as_ptr(), -1, &mut row, null_mut());
        if code != 0 {
            return Err(format!("format not recognised, code {code}"));
        }
        let text = |i: c_int| {
            let p = sqlite3_column_text(row, i);
            (!p.is_null()).then(|| CStr::from_ptr(p).to_string_lossy().into_owned())
        };
        let mut all = Vec::new();
        let code = loop {
            match sqlite3_step(row) {
                ROW => {
                    let app = text(0).unwrap_or_default().to_lowercase();
                    let over = (1..now).contains(&sqlite3_column_int64(row, 2));
                    if !app.is_empty() && !over {
                        all.push(Row { app, at: sqlite3_column_int64(row, 1), own: text(3).map(|b| badge_number(&b)) });
                    }
                }
                code => break code,
            }
        };
        sqlite3_finalize(row);
        if code == DONE { Ok(all) } else { Err(format!("kod {code}")) }
    }
}

/// `<badge value="5"/>`; 0 if there is a glyph instead of a number.
fn badge_number(xml: &str) -> u32 {
    let value = xml.split("value=").nth(1).and_then(|v| v.trim_start_matches(['"', '\'']).split(['"', '\'']).next());
    value.and_then(|v| v.parse().ok()).unwrap_or(0)
}

/// Number in the window title: "(3) Discord", "Telegram (12)". The text beside it must start with the app's
/// name: "(2) notes.txt - Notepad" is not a notification count.
pub fn in_title(title: &str, app: &str) -> u32 {
    let (title, app) = (title.trim().to_lowercase(), app.trim().to_lowercase());
    if app.is_empty() {
        return 0;
    }
    let number = match title.strip_prefix('(').and_then(|t| t.split_once(')')) {
        Some((n, rest)) if rest.trim_start().starts_with(&app) => Some(n),
        _ => title.strip_prefix(&app).and_then(|t| t.trim().strip_prefix('(')?.strip_suffix(')')),
    };
    number.and_then(|n| n.trim_end_matches('+').parse().ok()).unwrap_or(0)
}

/// Text at the corner of the icon; None without notifications.
pub fn label(n: u32) -> Option<String> {
    match n {
        0 => None,
        1..=99 => Some(n.to_string()),
        _ => Some("99+".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(app: &str, at: i64, own: Option<u32>) -> Row {
        Row { app: app.into(), at, own }
    }

    #[test]
    fn only_new_and_unseen_ones_count() {
        let mut s = Seen::read("", 100);
        let mut rows = vec![row("sohbet", 90, None), row("sohbet", 110, None), row("sohbet", 120, None), row("posta", 130, None), row("posta", 1, Some(7)), row("hava", 1, Some(0))];
        let n = |s: &Seen, rows: &[Row], app: &str| s.counts(rows).get(app).copied().unwrap_or(0);
        assert_eq!((n(&s, &rows, "sohbet"), n(&s, &rows, "posta"), n(&s, &rows, "hava")), (2, 7, 0));
        assert!(s.saw(&["Sohbet".into()], &rows) && !s.saw(&["sohbet".into()], &rows));
        assert_eq!(n(&s, &rows, "sohbet"), 0);
        rows.push(row("sohbet", 140, None));
        // Seen ones do not come back after reopening.
        assert_eq!(n(&Seen::read(&s.write(), 999), &rows, "sohbet"), 1);
    }

    #[test]
    fn the_bell_counts_what_came_after_it_was_opened() {
        let mut s = Seen::read("", 100);
        let rows = [row("sohbet", 110, None), row("posta", 120, None), row("posta", 130, None), row("posta", 1, Some(7))];
        assert_eq!(s.counts(&rows)[BELL], 3);
        s.apps.insert(BELL.into(), 120);
        let mut s = Seen::read(&s.write(), 999);
        assert_eq!((s.counts(&rows)[BELL], s.counts(&rows)["sohbet"]), (1, 1));
        s.saw(&["posta".into()], &rows);
        assert!(!s.counts(&rows).contains_key(BELL));
    }

    #[test]
    fn numbers_are_read_from_titles_and_badges() {
        assert_eq!((in_title("(3) Discord | #genel", "Discord"), in_title("Telegram (12)", "Telegram"), in_title("(99+) WhatsApp", "WhatsApp")), (3, 12, 99));
        assert_eq!((in_title("(2) notlar.txt - Not Defteri", "Not Defteri"), in_title("(5) Film - YouTube - Brave", "Brave"), in_title("Discord", "Discord")), (0, 0, 0));
        assert_eq!((badge_number("<badge value=\"5\"/>"), badge_number("<badge value='alert'/>"), badge_number("")), (5, 0, 0));
        assert_eq!((label(0), label(7), label(250)), (None, Some("7".into()), Some("99+".into())));
    }

    /// Writes only counts: `cargo test notification_store -- --ignored --nocapture`
    #[test]
    #[ignore = "reads this computer's notification store"]
    fn notification_store() {
        let file = PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap()).join("Microsoft\\Windows\\Notifications\\wpndatabase.db");
        let t = std::time::Instant::now();
        let rows = read(&file).unwrap();
        println!("{} bildirim, {} uygulama, {:?}", rows.len(), Seen::read("0", 0).counts(&rows).len(), t.elapsed());
        assert!(rows.iter().all(|r| r.at > 0 && r.at <= now()));
    }
}
