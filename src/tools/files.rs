//! Opening and saving pictures: Windows' own dialogs and the files themselves.

use crate::image::MOST_PIXELS;
use crate::packed::{self, Kind};
use crate::{disk, i18n};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{E_FAIL, HWND};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::core::{Error, HSTRING, Interface, PCWSTR, Result};

/// Longest side the graphics card can show.
const LONGEST: u32 = 16_384;

/// Endings of the pictures that can be opened.
const ENDINGS: [&str; 9] = ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp", "heic"];

/// What pictures are saved as: its name in the dialog and its endings, the usual one first.
const SAVED: [(Kind, &str, &[&str]); 4] = [(Kind::Png, "PNG", &["png"]), (Kind::Jpg, "JPG", &["jpg", "jpeg"]), (Kind::Bmp, "BMP", &["bmp"]), (Kind::Tiff, "TIFF", &["tif", "tiff"])];

/// Can one of this size be opened and shown?
pub fn can_show(w: u32, h: u32) -> bool {
    w.max(h) <= LONGEST && w as u64 * h as u64 <= MOST_PIXELS
}

pub fn is_picture(path: &Path) -> bool {
    path.extension().is_some_and(|e| ENDINGS.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// None if the user gave up.
pub fn ask_open(owner: HWND) -> Option<PathBuf> {
    unsafe {
        let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let name = HSTRING::from(i18n::t("tools.paint.pictures"));
        let kinds = HSTRING::from(ENDINGS.map(|e| format!("*.{e}")).join(";"));
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(kinds.as_ptr()) }]).ok()?;
        chosen(&d.cast().ok()?, owner)
    }
}

/// `name`: suggested, without an ending. Windows asks before an existing file is replaced.
pub fn ask_save(owner: HWND, name: &str) -> Option<PathBuf> {
    ask_where(owner, name, None)
}

/// Same, starting from an existing file: its folder, its name and, if it can be saved as that, its kind.
pub fn ask_save_beside(owner: HWND, file: &Path) -> Option<PathBuf> {
    ask_where(owner, &file.file_stem().unwrap_or_default().to_string_lossy(), Some(file))
}

/// The place in `SAVED` of what a file of this name has to hold.
fn kind_of(path: &Path) -> Option<usize> {
    let e = path.extension()?;
    SAVED.iter().position(|k| k.2.iter().any(|x| e.eq_ignore_ascii_case(x)))
}

fn ask_where(owner: HWND, name: &str, beside: Option<&Path>) -> Option<PathBuf> {
    unsafe {
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let texts = SAVED.map(|(_, name, ends)| [HSTRING::from(name), HSTRING::from(ends.iter().map(|e| format!("*.{e}")).collect::<Vec<_>>().join(";"))]);
        let kinds: Vec<_> = texts.iter().map(|[name, ends]| COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: PCWSTR(ends.as_ptr()) }).collect();
        d.SetFileTypes(&kinds).ok()?;
        let kind = beside.and_then(kind_of).unwrap_or(0);
        d.SetFileTypeIndex(kind as u32 + 1).ok()?;
        d.SetDefaultExtension(&HSTRING::from(SAVED[kind].2[0])).ok()?;
        // Under another ending the file would hold something else than it says.
        d.SetOptions(d.GetOptions().ok()? | FOS_STRICTFILETYPES).ok()?;
        d.SetFileName(&HSTRING::from(name)).ok()?;
        let folder: Result<IShellItem> = SHGetKnownFolderItem(&FOLDERID_Pictures, KF_FLAG_DEFAULT, None);
        if let Ok(f) = folder {
            // Only until the user saves somewhere else: Windows remembers that.
            let _ = d.SetDefaultFolder(&f);
        }
        if let Some(dir) = beside.and_then(Path::parent)
            && let Ok(f) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir), None)
        {
            let _ = d.SetFolder(&f);
        }
        chosen(&d.cast().ok()?, owner)
    }
}

/// Shows the dialog.
pub unsafe fn chosen(d: &IFileDialog, owner: HWND) -> Option<PathBuf> {
    unsafe {
        d.SetOptions(d.GetOptions().ok()? | FOS_FORCEFILESYSTEM).ok()?;
        d.Show(Some(owner)).ok()?;
        let p = d.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    }
}

fn failed(e: std::io::Error) -> Error {
    Error::new(E_FAIL, e.to_string())
}

/// Its size and pixels; the fourth byte says how opaque each is.
pub fn read(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h, px) = packed::open(&std::fs::read(path).map_err(failed)?)?;
    if !can_show(w, h) {
        return Err(Error::new(E_FAIL, "picture too large"));
    }
    Ok((w, h, px))
}

/// Same, on white: nothing of it is see-through.
pub fn read_opaque(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h, mut px) = read(path)?;
    packed::on_white(&mut px);
    Ok((w, h, px))
}

/// The ending of the name says what the file holds. If it cannot be written the old one stays as it was.
pub fn write(path: &Path, w: u32, h: u32, px: &[u8]) -> Result<()> {
    let kind = kind_of(path).ok_or_else(|| Error::new(E_FAIL, "pictures are not saved with this ending"))?;
    disk::put(path, &packed::encode(w, h, px, SAVED[kind].0)?).map_err(failed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_saved_opens_again() {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
        let dir = std::env::temp_dir().join(format!("winperch-paint-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let px: Vec<u8> = (0..40 * 30).flat_map(|i| [(i % 40 * 6) as u8, 90, 200, 255]).collect();
        let (png, jpg) = (dir.join("çizim.png"), dir.join("çizim.JPG"));
        write(&png, 40, 30, &px).unwrap();
        write(&png, 40, 30, &px).unwrap();
        write(&jpg, 40, 30, &px).unwrap();
        assert_eq!(read(&png).unwrap(), (40, 30, px.clone()));
        let (w, h, near) = read(&jpg).unwrap();
        assert!((w, h) == (40, 30) && std::fs::read(&jpg).unwrap().starts_with(&[0xFF, 0xD8]));
        assert!(near.iter().zip(&px).all(|(a, b)| a.abs_diff(*b) < 40));
        // What the name says is what is inside.
        for (name, start) in [("a.bmp", &b"BM"[..]), ("a.tif", b"II*\0"), ("b.TIFF", b"II*\0")] {
            write(&dir.join(name), 40, 30, &px).unwrap();
            assert!(std::fs::read(dir.join(name)).unwrap().starts_with(start) && read(&dir.join(name)).unwrap() == (40, 30, px.clone()), "{name}");
        }
        assert!(["a.webp", "a.gif", "a"].iter().all(|n| write(&dir.join(n), 40, 30, &px).is_err()));
        // What is see-through stays so, and is white where that is asked for.
        let clear = dir.join("clear.png");
        write(&clear, 2, 1, &[9, 9, 9, 0, 1, 2, 3, 255]).unwrap();
        assert_eq!((read(&clear).unwrap().2[3], read_opaque(&clear).unwrap().2), (0, vec![255, 255, 255, 255, 1, 2, 3, 255]));
        // A failed save leaves nothing behind.
        assert!(write(&dir.join("yok").join("a.png"), 40, 30, &px).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 6);
        assert!(can_show(16_384, 3000) && !can_show(16_385, 1) && !can_show(9000, 9000));
        std::fs::write(&png, b"not a picture").unwrap();
        assert!(read(&png).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
