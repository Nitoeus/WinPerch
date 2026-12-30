//! Recently added programs and recently opened files.

use crate::search::{Hit, Kind, fold, shell_name};
use crate::{disk, sys};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};
use windows::Win32::Storage::FileSystem::GetDriveTypeW;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{HSTRING, Interface};

const MONTH: i64 = 30 * crate::theme::DAY;
pub const MOST: usize = 6;

/// Converts a file time to local seconds like `sys::now`.
fn local(t: SystemTime) -> i64 {
    let unix = |t: SystemTime| t.duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
    unix(t) + sys::now() - unix(SystemTime::now())
}

fn folder(root: &str, tail: &str) -> Option<PathBuf> {
    std::env::var_os(root).map(|r| PathBuf::from(r).join(tail))
}

/// Creation times of start menu shortcuts, with their simplified names.
fn links() -> HashMap<String, i64> {
    fn walk(dir: &Path, depth: usize, all: &mut HashMap<String, i64>) {
        for item in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            let path = item.path();
            let Ok(about) = item.metadata() else { continue };
            if about.is_dir() && depth < 4 {
                walk(&path, depth + 1, all);
            } else if path.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk"))
                && let (Some(name), Ok(t)) = (path.file_stem(), about.created())
            {
                all.insert(fold(&name.to_string_lossy()), local(t));
            }
        }
    }
    let mut all = HashMap::new();
    for root in ["ProgramData", "APPDATA"] {
        if let Some(d) = folder(root, "Microsoft\\Windows\\Start Menu\\Programs") {
            walk(&d, 0, &mut all);
        }
    }
    all
}

/// When programs were added. Windows has no date for store apps: the moment they are first seen is written.
pub fn added<'a>(apps: impl Iterator<Item = (&'a str, &'a str)>) -> HashMap<String, i64> {
    let path = crate::log::dir().join("recent-apps.txt");
    let read = disk::read(&path);
    let old = read.as_deref().filter(|t| !t.is_empty());
    let now = merge(old, &links(), apps, sys::now());
    let mut lines: Vec<String> = now.iter().map(|(t, at)| format!("{at}\t{t}\n")).collect();
    lines.sort();
    let text = lines.concat();
    if read.is_some_and(|old| old != text) {
        disk::write(&path, &text);
    }
    now
}

fn merge<'a>(old: Option<&str>, links: &HashMap<String, i64>, apps: impl Iterator<Item = (&'a str, &'a str)>, now: i64) -> HashMap<String, i64> {
    let known: HashMap<&str, i64> = old.unwrap_or_default().lines().filter_map(|l| l.split_once('\t')).filter_map(|(at, t)| Some((t, at.parse().ok()?))).collect();
    // On the first run, those with unknown times do not count as new.
    let unknown = if old.is_some() { now } else { 0 };
    apps.map(|(name, target)| (target.to_string(), known.get(target).or(links.get(&fold(name))).copied().unwrap_or(unknown))).collect()
}

/// Added in the last month, newest first: index in the list and time.
pub fn fresh(apps: &[Hit], added: &HashMap<String, i64>, now: i64) -> Vec<(usize, i64)> {
    // Uninstallers and documents that come with installs are not programs.
    let remover = |h: &Hit| ["uninstall", "kaldir"].iter().any(|w| fold(&h.name).contains(w)) || [".html", ".htm", ".url", ".pdf", ".chm", ".txt"].iter().any(|e| h.target.to_lowercase().ends_with(e));
    let mut all: Vec<(usize, i64)> = apps.iter().enumerate().filter_map(|(i, h)| added.get(&h.target).filter(|t| now - **t < MONTH && !remover(h)).map(|t| (i, *t))).collect();
    all.sort_by_key(|(i, t)| (std::cmp::Reverse(*t), *i));
    all.truncate(MOST);
    all
}

/// An unresponsive network drive must not stall the menu.
fn near(path: &str) -> bool {
    const REMOTE: u32 = 4;
    !path.starts_with("\\\\") && path.get(..3).is_some_and(|root| unsafe { GetDriveTypeW(&HSTRING::from(root)) } != REMOTE)
}

fn link_path(link: &Path) -> Option<String> {
    unsafe {
        let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        l.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(link.as_os_str()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        l.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        Some(String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0)?]))
    }
}

/// Windows' recently opened files list; empty if that setting is off.
pub fn files() -> Vec<Hit> {
    let Some(dir) = folder("APPDATA", "Microsoft\\Windows\\Recent") else { return Vec::new() };
    let mut links: Vec<(SystemTime, PathBuf)> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|i| i.path().extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .filter_map(|i| Some((i.metadata().ok()?.modified().ok()?, i.path())))
        .collect();
    links.sort_by_key(|l| std::cmp::Reverse(l.0));
    let mut all: Vec<Hit> = Vec::new();
    for (t, link) in links.into_iter().take(30) {
        let Some(target) = link_path(&link).filter(|p| near(p) && Path::new(p).is_file()) else { continue };
        if all.iter().any(|h| h.target == target) {
            continue;
        }
        let name = shell_name(&target).or_else(|| Some(Path::new(&target).file_name()?.to_string_lossy().into_owned())).unwrap_or_default();
        all.push(Hit { name, detail: crate::notes::ago(local(t), sys::now()), target, kind: Kind::File, icon: None });
        if all.len() == MOST {
            break;
        }
    }
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_programs_seen_later_are_new() {
        let links = HashMap::from([("eski".to_string(), 50)]);
        let first = merge(None, &links, [("Eski", "a"), ("Mağaza", "b")].into_iter(), 1000);
        assert_eq!((first["a"], first["b"]), (50, 0));
        let text = "50\ta\n0\tb\n9\tsilinen\n";
        let later = merge(Some(text), &links, [("Eski", "a"), ("Mağaza", "b"), ("Yeni", "c")].into_iter(), 2000);
        assert_eq!((later["a"], later["b"], later["c"], later.len()), (50, 0, 2000, 3));
    }

    #[test]
    fn newest_come_first_and_old_ones_drop_out() {
        let app = |n: &str| Hit { name: n.into(), detail: String::new(), target: n.into(), kind: Kind::App, icon: None };
        let apps = ["a", "b", "c", "Uninstall c"].map(app);
        let now = 10 * MONTH;
        let added = HashMap::from([("a".to_string(), now - 500), ("b".to_string(), now - 5), ("c".to_string(), now - 2 * MONTH), ("Uninstall c".to_string(), now)]);
        assert_eq!(fresh(&apps, &added, now).iter().map(|f| f.0).collect::<Vec<_>>(), [1, 0]);
    }

    /// Does not write names, only counts.
    #[test]
    #[ignore = "reads this computer's lists"]
    fn real_lists() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) }.unwrap();
        let t = std::time::Instant::now();
        let (l, f) = (links(), files());
        println!("kısayol {}, son bir ayda {}, dosya {}, süre {:?}", l.len(), l.values().filter(|t| sys::now() - **t < MONTH).count(), f.len(), t.elapsed());
        let mut apps: Vec<Hit> = crate::search::app_names().into_iter().map(|(name, target)| Hit { name, detail: String::new(), target, kind: Kind::App, icon: None }).collect();
        apps.sort_by_key(|h| fold(&h.name));
        let at = merge(None, &l, apps.iter().map(|h| (h.name.as_str(), h.target.as_str())), sys::now());
        println!("program {}, zamanı bilinen {}, yeni {}", apps.len(), at.values().filter(|t| **t > 0).count(), fresh(&apps, &at, sys::now()).len());
        assert!(!l.is_empty());
    }
}
