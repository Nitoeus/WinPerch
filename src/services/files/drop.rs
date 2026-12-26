//! Things dragged onto the perch and the dock. The file stays where it is: moving is never accepted.

use crate::convert;
use crate::log;
use crate::search::shell_name;
use crate::service::{News, Outbox};
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use windows::Win32::Foundation::{HWND, POINTL};
use windows::Win32::System::Com::{CoTaskMemFree, DVASPECT_CONTENT, FORMATETC, IDataObject, TYMED_HGLOBAL};
use windows::Win32::System::Ole::*;
use windows::Win32::System::SystemServices::MODIFIERKEYS_FLAGS;
use windows::Win32::UI::Shell::{DragQueryFileW, HDROP, IShellItemArray, SHCreateShellItemArrayFromDataObject, SIGDN_DESKTOPABSOLUTEPARSING};
use windows::core::{Ref, Result, implement};

/// A new conversion is not accepted while one is running.
pub static BUSY: AtomicBool = AtomicBool::new(false);

#[implement(IDropTarget)]
struct Target {
    out: Outbox,
    good: AtomicBool,
}

fn files(data: &IDataObject) -> Vec<PathBuf> {
    let want = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
    unsafe {
        let Ok(mut medium) = data.GetData(&want) else { return Vec::new() };
        let drop = HDROP(medium.u.hGlobal.0);
        let all = (0..DragQueryFileW(drop, u32::MAX, None))
            .map(|i| {
                let mut name = vec![0u16; DragQueryFileW(drop, i, None) as usize + 1];
                let n = DragQueryFileW(drop, i, Some(&mut name)) as usize;
                PathBuf::from(OsString::from_wide(&name[..n]))
            })
            .collect();
        ReleaseStgMedium(&mut medium);
        all
    }
}

/// Of what the source allows: copy first, else link.
fn taken(allowed: DROPEFFECT) -> DROPEFFECT {
    if allowed.0 & DROPEFFECT_COPY.0 != 0 { DROPEFFECT_COPY } else { DROPEFFECT(allowed.0 & DROPEFFECT_LINK.0) }
}

impl Target {
    fn takes(&self) -> bool {
        self.good.load(Ordering::Relaxed) && !BUSY.load(Ordering::Relaxed)
    }

    fn answer(&self, effect: *mut DROPEFFECT) {
        if let Some(e) = unsafe { effect.as_mut() } {
            *e = if self.takes() { taken(*e) } else { DROPEFFECT_NONE };
        }
    }
}

impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        let all = data.as_ref().map(files).unwrap_or_default();
        let good = all.iter().any(|p| convert::kind_of(p).is_some());
        self.good.store(good, Ordering::Relaxed);
        // If text or a link is dragged the perch does not move.
        if !all.is_empty() {
            self.out.send(News::Dragged(Some(good)));
        }
        self.answer(effect);
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.answer(effect);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.out.send(News::Dragged(None));
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, _: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.answer(effect);
        self.out.send(News::Dragged(None));
        if self.takes() {
            self.out.send(News::Dropped(data.as_ref().map(files).unwrap_or_default()));
        }
        Ok(())
    }
}

fn target(out: Outbox) -> IDropTarget {
    Target { out, good: AtomicBool::new(false) }.into()
}

/// Drop target of the dock: takes shortcuts, programs, folders, files and shell items.
#[implement(IDropTarget)]
struct Pinner {
    out: Outbox,
    good: AtomicBool,
    at: Mutex<(i32, i32)>,
}

/// A large selection dragged by mistake must not fill the dock.
const PIN_MOST: usize = 20;

/// Shell paths of the dragged items. Non-files (Recycle Bin, store apps) are found too.
fn items(data: &IDataObject) -> Vec<String> {
    let read = || -> Result<Vec<String>> {
        unsafe {
            let all: IShellItemArray = SHCreateShellItemArrayFromDataObject(data)?;
            let n = all.GetCount()?;
            if n as usize > PIN_MOST {
                return Ok(Vec::new());
            }
            (0..n)
                .map(|i| {
                    let p = all.GetItemAt(i)?.GetDisplayName(SIGDN_DESKTOPABSOLUTEPARSING)?;
                    let s = p.to_string();
                    CoTaskMemFree(Some(p.0 as _));
                    Ok(openable(&s.unwrap_or_default()))
                })
                .collect()
        }
    };
    read().unwrap_or_default()
}

/// Spelling of the shell path that ShellExecute can open.
fn openable(path: &str) -> String {
    if path.starts_with("::") {
        return format!("shell:{path}");
    }
    // Those in the app list come only with their ids.
    let app = format!("shell:AppsFolder\\{path}");
    if !Path::new(path).is_absolute() && shell_name(&app).is_some() { app } else { path.to_string() }
}

/// Of what the source allows: link first, else copy.
fn linked(allowed: DROPEFFECT) -> DROPEFFECT {
    if allowed.0 & DROPEFFECT_LINK.0 != 0 { DROPEFFECT_LINK } else { DROPEFFECT(allowed.0 & DROPEFFECT_COPY.0) }
}

impl Pinner {
    fn answer(&self, effect: *mut DROPEFFECT) {
        if let Some(e) = unsafe { effect.as_mut() } {
            *e = if self.good.load(Ordering::Relaxed) { linked(*e) } else { DROPEFFECT_NONE };
        }
    }

    /// Windows asks even while the cursor is still; only a new position is reported. What cannot be pinned is reported
    /// too: it may be on its way to the desktop.
    fn moved(&self, pt: &POINTL, first: bool) {
        let at = (pt.x, pt.y);
        if std::mem::replace(&mut *self.at.lock().unwrap_or_else(|e| e.into_inner()), at) != at || first {
            self.out.send(News::Pinning(Some((at, self.good.load(Ordering::Relaxed)))));
        }
    }
}

impl IDropTarget_Impl for Pinner_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.good.store(data.as_ref().is_some_and(|d| !items(d).is_empty()), Ordering::Relaxed);
        self.moved(pt, true);
        self.answer(effect);
        Ok(())
    }

    fn DragOver(&self, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.moved(pt, false);
        self.answer(effect);
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.out.send(News::Pinning(None));
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, _: MODIFIERKEYS_FLAGS, pt: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        self.moved(pt, false);
        self.answer(effect);
        if self.good.load(Ordering::Relaxed) {
            self.out.send(News::Pinned(data.as_ref().map(items).unwrap_or_default()));
        }
        self.out.send(News::Pinning(None));
        Ok(())
    }
}

fn pinner(out: Outbox) -> IDropTarget {
    Pinner { out, good: AtomicBool::new(false), at: Mutex::new((0, 0)) }.into()
}

fn register(hwnd: HWND, target: IDropTarget) {
    unsafe {
        if let Err(e) = OleInitialize(None).and_then(|_| RegisterDragDrop(hwnd, &target)) {
            log::line(&format!("window cannot accept drops: {e}"));
        }
    }
}

/// The perch window starts accepting files.
pub fn accept(hwnd: HWND, out: Outbox) {
    register(hwnd, target(out));
}

/// The dock window starts accepting things to pin.
pub fn accept_pins(hwnd: HWND, out: Outbox) {
    register(hwnd, pinner(out));
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Shell::{BHID_DataObject, IShellItem, SHCreateItemFromParsingName};
    use windows::core::HSTRING;

    /// A whole drag with a package like the one Explorer gives.
    fn drag(path: &str, make: fn(Outbox) -> IDropTarget) -> (DROPEFFECT, Vec<News>) {
        unsafe {
            let _ = OleInitialize(None);
            let (tx, rx) = std::sync::mpsc::channel();
            let t = make(Outbox { tx, hwnd: 0 });
            let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(path), None).unwrap();
            let data: IDataObject = item.BindToHandler(None, &BHID_DataObject).unwrap();
            let all = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
            let (keys, pt) = (MODIFIERKEYS_FLAGS(1), POINTL::default());
            let mut e = all;
            t.DragEnter(&data, keys, pt, &mut e).unwrap();
            e = all;
            t.DragOver(keys, pt, &mut e).unwrap();
            let shown = e;
            e = all;
            t.Drop(&data, keys, pt, &mut e).unwrap();
            (shown, rx.try_iter().collect())
        }
    }

    #[test]
    fn explorer_files_are_taken_as_a_copy_and_others_refused() {
        let windows = std::env::var("SystemRoot").unwrap();
        let picture = format!("{windows}\\Web\\Wallpaper\\Windows\\img0.jpg");
        let (effect, news) = drag(&picture, target);
        assert_eq!(effect, DROPEFFECT_COPY);
        let [News::Dragged(Some(true)), News::Dragged(None), News::Dropped(f)] = &news[..] else { panic!("{} haber", news.len()) };
        // The shell gives the folder name in its own spelling: C:\WINDOWS, C:\Windows.
        assert_eq!(f.iter().map(|p| p.to_string_lossy().to_lowercase()).collect::<Vec<_>>(), [picture.to_lowercase()]);
        let (effect, news) = drag(&format!("{windows}\\notepad.exe"), target);
        assert_eq!(effect, DROPEFFECT_NONE);
        assert!(matches!(&news[..], [News::Dragged(Some(false)), News::Dragged(None)]));
        assert_eq!(taken(DROPEFFECT_MOVE), DROPEFFECT_NONE);
    }

    #[test]
    fn the_dock_takes_programs_folders_and_shell_items_as_links() {
        let windows = std::env::var("SystemRoot").unwrap();
        let bin = "shell:::{645FF040-5081-101B-9F08-00AA002F954E}";
        let app = "shell:AppsFolder\\Microsoft.Windows.Explorer";
        for path in [format!("{windows}\\notepad.exe"), windows, bin.into(), app.into()] {
            let (effect, news) = drag(&path, pinner);
            assert_eq!(effect, DROPEFFECT_LINK);
            // The cursor did not move: its position is reported once.
            let [News::Pinning(Some(((0, 0), true))),News::Pinned(got), News::Pinning(None)] = &news[..] else { panic!("{path}: {} haber", news.len()) };
            assert_eq!(got.iter().map(|p| p.to_lowercase()).collect::<Vec<_>>(), [path.to_lowercase()]);
            assert!(shell_name(&got[0]).is_some());
        }
        assert_eq!(linked(DROPEFFECT_MOVE), DROPEFFECT_NONE);
    }
}
