//! What the search knows: programs, Windows settings and the files in the user's own folders.

use super::search::{Kind, fold};
use crate::{actions, aliases, i18n, own};
use std::path::{Path, PathBuf};
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::*;
use windows::core::{GUID, Result, w};

const MAX_FILES: usize = if cfg!(test) { 500 } else { 40_000 };
const MAX_DEPTH: usize = 7;

#[derive(Clone)]
pub struct Entry {
    pub name: String,
    pub key: String,
    /// Folded names it is also typed as: see `aliases`.
    pub also: Vec<String>,
    pub target: String,
    pub kind: Kind,
}

/// Programs and Windows settings, listed in a moment.
pub fn quick() -> Result<Vec<Entry>> {
    let mut all = apps()?;
    for (turkish, english, uri) in SETTINGS {
        // Searched in both languages, shown in the system language.
        let (name, other) = if i18n::turkish() { (turkish, english) } else { (english, turkish) };
        all.push(Entry { key: fold(&format!("{name} {other}")), also: Vec::new(), name: name.to_string(), target: format!("ms-settings:{uri}"), kind: Kind::Setting });
    }
    Ok(all)
}

/// All there is; the files may take seconds.
pub fn whole() -> Result<Vec<Entry>> {
    let mut all = quick()?;
    let mut files = 0;
    for folder in [&FOLDERID_Desktop, &FOLDERID_Documents, &FOLDERID_Downloads, &FOLDERID_Pictures, &FOLDERID_Music, &FOLDERID_Videos] {
        if let Some(p) = known_folder(folder) {
            walk(&p, 0, &mut files, &mut all);
        }
    }
    Ok(all)
}

fn known_folder(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

fn walk(dir: &Path, depth: usize, files: &mut usize, all: &mut Vec<Entry>) {
    let Ok(items) = std::fs::read_dir(dir) else { return };
    for item in items.flatten() {
        if *files >= MAX_FILES {
            return;
        }
        let name = item.file_name().to_string_lossy().into_owned();
        // file_type does not follow links: no loops.
        let Ok(kind) = item.file_type() else { continue };
        if skip(&name) || kind.is_symlink() {
            continue;
        }
        let path = item.path();
        if kind.is_dir() && depth < MAX_DEPTH {
            walk(&path, depth + 1, files, all);
        }
        *files += 1;
        all.push(Entry { key: fold(&name), also: Vec::new(), name, target: path.display().to_string(), kind: Kind::File });
    }
}

fn skip(name: &str) -> bool {
    name.starts_with(['.', '~', '$']) || matches!(name, "node_modules" | "target" | "__pycache__" | "venv" | "desktop.ini" | "Thumbs.db" | "AppData")
}

pub fn apps() -> Result<Vec<Entry>> {
    unsafe {
        let folder: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None)?;
        let list: IEnumShellItems = folder.BindToHandler(None, &BHID_EnumItems)?;
        let mut all = Vec::new();
        loop {
            let mut one = [None];
            let mut got = 0;
            if list.Next(&mut one, Some(&mut got)).is_err() || got == 0 {
                all.extend(own::ALL.map(|o| Entry { key: fold(&o.words()), also: Vec::new(), name: o.name().into(), target: o.target().into(), kind: Kind::App }));
                return Ok(all);
            }
            let Some(item) = one[0].take() else { continue };
            let text = |kind| -> Option<String> {
                let p = item.GetDisplayName(kind).ok()?;
                let s = p.to_string().ok();
                CoTaskMemFree(Some(p.0 as _));
                s
            };
            let (Some(name), Some(id)) = (text(SIGDN_NORMALDISPLAY), text(SIGDN_PARENTRELATIVEPARSING)) else { continue };
            // Web shortcuts in the Start menu are not apps.
            if id.starts_with("http") {
                continue;
            }
            let also = aliases::of(&id, actions::linked(&item).as_deref());
            all.push(Entry { key: fold(&name), also, name, target: format!("shell:AppsFolder\\{id}"), kind: Kind::App });
        }
    }
}

const SETTINGS: &[(&str, &str, &str)] = &[
    ("Ekran", "Display", "display"),
    ("Gece ışığı", "Night light", "nightlight"),
    ("Ses", "Sound", "sound"),
    ("Bildirimler", "Notifications", "notifications"),
    ("Güç ve pil", "Power and battery", "powersleep"),
    ("Depolama", "Storage", "storagesense"),
    ("Bluetooth ve cihazlar", "Bluetooth and devices", "bluetooth"),
    ("Yazıcılar", "Printers", "printers"),
    ("Fare", "Mouse", "mousetouchpad"),
    ("Wi-Fi", "Wi-Fi", "network-wifi"),
    ("VPN", "VPN", "network-vpn"),
    ("Arka plan", "Background", "personalization-background"),
    ("Renkler", "Colors", "colors"),
    ("Görev çubuğu", "Taskbar", "taskbar"),
    ("Yüklü uygulamalar", "Installed apps", "appsfeatures"),
    ("Varsayılan uygulamalar", "Default apps", "defaultapps"),
    ("Başlangıç uygulamaları", "Startup apps", "startupapps"),
    ("Tarih ve saat", "Date and time", "dateandtime"),
    ("Dil ve bölge", "Language and region", "regionlanguage"),
    ("Windows Update", "Windows Update", "windowsupdate"),
    ("Mikrofon izinleri", "Microphone privacy", "privacy-microphone"),
    ("Kamera izinleri", "Camera privacy", "privacy-webcam"),
    ("Sistem hakkında", "About this PC", "about"),
];
