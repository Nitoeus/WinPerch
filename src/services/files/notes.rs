//! The dock's notification panel: those in the Windows notification centre. Read only while the panel is open
//! and removed from memory when it closes; nothing is written to disk or the log.

use crate::image::Pixels;
use crate::search::{shell_icon, shell_name};
use crate::service::{News, Outbox, spawn};
use std::collections::HashMap;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;
use windows::UI::Notifications::Management::{UserNotificationListener, UserNotificationListenerAccessStatus};
use windows::UI::Notifications::{KnownNotificationBindings, NotificationKinds, UserNotification};
use windows::core::Result;

const LOOK: Duration = Duration::from_secs(2);
const MAX: usize = 60;

pub enum Cmd {
    Show(bool),
    /// Removes the notification from Windows too.
    Drop(u32),
    Clear,
}

#[derive(Clone, Default, PartialEq)]
pub struct State {
    /// Windows does not allow reading notifications.
    pub denied: bool,
    /// First read finished.
    pub ready: bool,
    pub all: Vec<Note>,
}

#[derive(Clone)]
pub struct Note {
    pub id: u32,
    /// The app's id in Windows.
    pub app: String,
    pub name: String,
    pub icon: Option<Arc<Pixels>>,
    pub title: String,
    pub text: String,
    /// Local time, seconds since 1970.
    pub at: i64,
}

impl PartialEq for Note {
    fn eq(&self, o: &Self) -> bool {
        (self.id, self.at, &self.title, &self.text) == (o.id, o.at, &o.title, &o.text)
    }
}

pub fn start(out: Outbox, rx: Receiver<Cmd>) {
    spawn("notification panel", move || {
        loop {
            match rx.recv() {
                Ok(Cmd::Show(true)) => {
                    let done = watch(&out, &rx);
                    if let Err(e) = done {
                        crate::log::line(&format!("could not read notifications: {e}"));
                        out.send(News::Notes(State { denied: true, ready: true, ..Default::default() }));
                    } else {
                        out.send(News::Notes(State::default()));
                    }
                }
                Ok(_) => {}
                Err(_) => return Ok(()),
            }
        }
    });
}

/// Until the panel closes.
fn watch(out: &Outbox, rx: &Receiver<Cmd>) -> Result<()> {
    let listener = UserNotificationListener::Current()?;
    let allowed = listener.GetAccessStatus()? == UserNotificationListenerAccessStatus::Allowed || listener.RequestAccessAsync()?.join()? == UserNotificationListenerAccessStatus::Allowed;
    let mut looks = HashMap::new();
    let mut last = None;
    loop {
        let now = State { denied: !allowed, ready: true, all: if allowed { read(&listener, &mut looks)? } else { Vec::new() } };
        if last.as_ref() != Some(&now) {
            last = Some(now.clone());
            out.send(News::Notes(now));
        }
        // Removing an already removed notification fails; it does not matter.
        match rx.recv_timeout(LOOK) {
            Ok(Cmd::Drop(id)) => drop(listener.RemoveNotification(id)),
            Ok(Cmd::Clear) => {
                let all = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
                clear(&listener, all.into_iter().filter_map(|n| n.Id().ok()));
            }
            Ok(Cmd::Show(false)) | Err(RecvTimeoutError::Disconnected) => return Ok(()),
            Ok(Cmd::Show(true)) => last = None,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

/// Windows' bulk removal call does not work for unpackaged programs; removing one by one does.
fn clear(listener: &UserNotificationListener, ids: impl Iterator<Item = u32>) {
    let failed = ids.filter(|id| listener.RemoveNotification(*id).is_err()).count();
    if failed > 0 {
        crate::log::line(&format!("could not remove {failed} notifications"));
    }
}

type Looks = HashMap<String, (String, Option<Arc<Pixels>>)>;

/// Newest first. A single unreadable notification does not hide the others.
fn read(listener: &UserNotificationListener, looks: &mut Looks) -> Result<Vec<Note>> {
    let found = listener.GetNotificationsAsync(NotificationKinds::Toast)?.join()?;
    let mut all: Vec<Note> = found.into_iter().filter_map(|n| note(&n, looks).ok().flatten()).collect();
    all.sort_by_key(|n| std::cmp::Reverse(n.at));
    all.truncate(MAX);
    Ok(all)
}

fn note(n: &UserNotification, looks: &mut Looks) -> Result<Option<Note>> {
    let binding = n.Notification()?.Visual()?.GetBinding(&KnownNotificationBindings::ToastGeneric()?)?;
    let mut lines = binding.GetTextElements()?.into_iter().filter_map(|t| t.Text().ok()).map(|t| one_line(&t.to_string_lossy())).filter(|t| !t.is_empty());
    let info = n.AppInfo();
    let app = info.as_ref().ok().and_then(|i| i.AppUserModelId().ok()).map(|s| s.to_string_lossy()).unwrap_or_default();
    let (name, icon) = looks
        .entry(app.clone())
        .or_insert_with(|| {
            let target = format!("shell:AppsFolder\\{app}");
            let shown = info.ok().and_then(|i| i.DisplayInfo().ok()?.DisplayName().ok()).map(|s| s.to_string_lossy()).filter(|s| !s.is_empty());
            (shown.or_else(|| shell_name(&target)).unwrap_or_else(|| app.clone()), shell_icon(&target))
        })
        .clone();
    let Some(title) = lines.next() else { return Ok(None) };
    Ok(Some(Note { id: n.Id()?, app, name, icon, title, text: lines.collect::<Vec<_>>().join(" "), at: local(n.CreationTime()?.universal_time) }))
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// From Windows time (100 ns since 1601, UTC) to local time.
fn local(filetime: i64) -> i64 {
    use windows::Win32::Foundation::{FILETIME, SYSTEMTIME};
    use windows::Win32::System::Time::{FileTimeToSystemTime, SystemTimeToFileTime, SystemTimeToTzSpecificLocalTime};
    let split = |v: i64| FILETIME { dwLowDateTime: v as u32, dwHighDateTime: (v >> 32) as u32 };
    let (mut utc, mut here, mut out) = (SYSTEMTIME::default(), SYSTEMTIME::default(), FILETIME::default());
    unsafe {
        let _ = FileTimeToSystemTime(&split(filetime), &mut utc);
        let _ = SystemTimeToTzSpecificLocalTime(None, &utc, &mut here);
        let _ = SystemTimeToFileTime(&here, &mut out);
    }
    ((out.dwHighDateTime as i64) << 32 | out.dwLowDateTime as i64) / 10_000_000 - 11_644_473_600
}

/// "şimdi", "5 dk", "14:30", "dün", "12 Ara"
pub fn ago(at: i64, now: i64) -> String {
    use crate::i18n;
    use crate::sys;
    const DAY: i64 = 86_400;
    let passed = now - at;
    match now.div_euclid(DAY) - at.div_euclid(DAY) {
        _ if passed < 60 => i18n::t("files.notes.now").into(),
        _ if passed < 3600 => i18n::tf("common.n_min", &[("n", &(passed / 60))]),
        0 => format!("{:02}:{:02}", at.rem_euclid(DAY) / 3600, at.rem_euclid(3600) / 60),
        1 => i18n::t("files.notes.yesterday").into(),
        _ => sys::date_of(at),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n;

    #[test]
    fn times_are_short() {
        // 16 December 2026, 14:00
        let now = 20_803 * 86_400 + 14 * 3600;
        let all: Vec<String> = [5, 300, 4 * 3600, 20 * 3600, 5 * 86_400].iter().map(|s| ago(now - s, now)).collect();
        assert_eq!(all, [i18n::t("files.notes.now"), i18n::t("files.notes.5_min"), "10:00", i18n::t("files.notes.yesterday"), i18n::t("files.notes.11_dec")]);
    }

    /// Writes only counts, not content: `cargo test real_notes -- --ignored --nocapture`
    #[test]
    #[ignore = "reads this computer's notifications"]
    fn real_notes() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) }.unwrap();
        let t = std::time::Instant::now();
        let l = UserNotificationListener::Current().unwrap();
        let found = l.GetNotificationsAsync(NotificationKinds::Toast).unwrap().join().unwrap().Size().unwrap();
        let all = read(&l, &mut Looks::new()).unwrap();
        let count = |f: &dyn Fn(&Note) -> bool| all.iter().filter(|n| f(n)).count();
        println!("{found} bildirim, {} okundu, adlı {}, simgeli {}, gövdeli {}, zamanı makul {}, {:?}", all.len(), count(&|n| !n.name.is_empty() && n.name != n.app), count(&|n| n.icon.is_some()), count(&|n| !n.text.is_empty()), count(&|n| (0..40 * 86_400).contains(&(crate::sys::now() - n.at))), t.elapsed());
    }

    /// Only creates and removes its own silent notification: `cargo test own_notes -- --ignored --nocapture`
    #[test]
    #[ignore = "puts three short-lived notifications on this computer"]
    fn own_notes_are_cleared() {
        use windows::Data::Xml::Dom::XmlDocument;
        use windows::UI::Notifications::{ToastNotification, ToastNotificationManager};
        use windows::core::{HSTRING, h};
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) }.unwrap();
        let app: &HSTRING = h!("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe");
        let xml = XmlDocument::new().unwrap();
        xml.LoadXml(h!("<toast><visual><binding template='ToastGeneric'><text>winperch-deneme</text></binding></visual><audio silent='true'/></toast>")).unwrap();
        let from = ToastNotificationManager::CreateToastNotifierWithId(app).unwrap();
        for _ in 0..3 {
            let toast = ToastNotification::CreateToastNotification(&xml).unwrap();
            toast.SetSuppressPopup(true).unwrap();
            from.Show(&toast).unwrap();
        }
        std::thread::sleep(Duration::from_millis(1500));
        let l = UserNotificationListener::Current().unwrap();
        let count = || read(&l, &mut Looks::new()).unwrap().into_iter().partition::<Vec<_>, _>(|n| n.title == "winperch-test");
        let (mine, others) = count();
        assert_eq!(mine.len(), 3);
        clear(&l, mine.iter().map(|n| n.id));
        std::thread::sleep(Duration::from_millis(500));
        let (mine, after) = count();
        assert_eq!((mine.len(), after.len()), (0, others.len()));
    }
}
