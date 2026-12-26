//! What can be done with something found or pinned besides opening it: run as administrator, show its file.

use crate::own::Own;
use crate::{commands, sys};
use std::path::Path;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_SHIFT};
use windows::Win32::UI::Shell::{IShellItem, IShellItem2, SHCreateItemFromParsingName};
use windows::core::{GUID, HSTRING, Interface};

/// System.Link.TargetParsingPath: the program an entry of the app list opens.
const LINKED: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xB9B4B3FC_2B51_4A42_B5D8_324146AFCF25), pid: 2 };

/// File an entry of the app list opens; None for Store apps.
pub fn linked(item: &IShellItem) -> Option<String> {
    unsafe {
        let p = item.cast::<IShellItem2>().ok()?.GetString(&LINKED).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.filter(|s| !s.is_empty())
    }
}

/// The file behind a target; None if it has none that can be shown.
pub fn file_of(target: &str) -> Option<String> {
    if Own::of_target(target).is_some() {
        return None;
    }
    let file = if target.starts_with("shell:AppsFolder\\") {
        let item: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(target), None) }.ok()?;
        linked(&item)?
    } else {
        commands::parts(target).0.to_string()
    };
    Path::new(&file).is_absolute().then_some(file)
}

/// Can it be run as administrator? Store apps, folders and documents cannot.
pub fn elevates(target: &str) -> bool {
    let end = file_of(target).and_then(|f| Some(Path::new(&f).extension()?.to_string_lossy().to_lowercase()));
    end.is_some_and(|e| matches!(e.as_str(), "exe" | "msc" | "bat" | "cmd" | "lnk"))
}

pub fn open_as_admin(target: String) {
    if let (file, Some(options)) = commands::parts(&target) {
        return sys::run(file.into(), options.into(), true);
    }
    sys::open_as_admin(target);
}

/// Ctrl+Shift with Enter or a click runs as administrator, as in Windows.
pub fn admin_held() -> bool {
    [VK_CONTROL, VK_SHIFT].into_iter().all(|k| unsafe { GetKeyState(k.0 as i32) } < 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_programs_run_as_administrator() {
        let windows = sys::windows_dir();
        assert!(elevates(&format!("{windows}\\System32\\cmd.exe")));
        assert!(elevates(&format!("{windows}\\System32\\ping.exe\t1.1.1.1")));
        for target in ["ms-settings:display", "winperch:notes", "C:\\a.txt", "C:\\Users", "shell:startup\t", ""] {
            assert!(!elevates(target), "{target}");
        }
        assert_eq!(file_of("C:\\a.txt").as_deref(), Some("C:\\a.txt"));
    }

    #[test]
    fn the_app_list_tells_the_file() {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
        // A server may not list it.
        if let Some(file) = file_of("shell:AppsFolder\\{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\cmd.exe") {
            assert!(file.to_lowercase().ends_with("\\cmd.exe"), "{file}");
        }
    }
}
