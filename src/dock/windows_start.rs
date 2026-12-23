//! Recognises Windows' own Start menu. Newer Windows gives the focus to the search window inside the menu, and
//! that window also belongs to the plain search (Win+S), which is left alone.

use crate::held::path_of;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::UI::Shell::{AppVisibility, IAppVisibility};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Host {
    Start,
    Search,
}

fn host(path: &str) -> Option<Host> {
    match path.rsplit('\\').next()?.to_ascii_lowercase().as_str() {
        "startmenuexperiencehost.exe" => Some(Host::Start),
        "searchhost.exe" => Some(Host::Search),
        _ => None,
    }
}

fn host_of(h: HWND) -> Option<Host> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    host(&path_of(pid)?)
}

fn menu_visible() -> bool {
    unsafe { CoCreateInstance::<_, IAppVisibility>(&AppVisibility, None, CLSCTX_ALL).and_then(|v| v.IsLauncherVisible()) }.is_ok_and(|v| v.as_bool())
}

/// Is Windows' Start menu open, with this window of it in front?
pub fn is_open(h: HWND) -> bool {
    match host_of(h) {
        Some(Host::Start) => true,
        Some(Host::Search) => menu_visible(),
        None => false,
    }
}

/// Does this window belong to Windows' Start or search? Focus is not given back to it.
pub fn owns(h: HWND) -> bool {
    host_of(h).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_and_search_are_told_apart() {
        let apps = "C:\\Windows\\SystemApps\\";
        assert_eq!(host(&format!("{apps}Start\\StartMenuExperienceHost.exe")), Some(Host::Start));
        assert_eq!(host(&format!("{apps}Client\\SearchHost.exe")), Some(Host::Search));
        assert_eq!((host("C:\\Windows\\explorer.exe"), host("")), (None, None));
    }
}
