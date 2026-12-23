//! Opening and saving pictures: Windows' own dialogs and the files themselves.

use crate::{i18n, image};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{E_FAIL, HWND};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::core::{Error, HSTRING, Interface, PCWSTR, Result, w};

/// Longest side the graphics card can show.
const LONGEST: u32 = 16_384;

/// Endings of the pictures that can be opened.
const ENDINGS: [&str; 9] = ["png", "jpg", "jpeg", "bmp", "gif", "tif", "tiff", "webp", "heic"];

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

/// Same, starting from an existing file: its folder, its name and, for a photo, its kind.
pub fn ask_save_beside(owner: HWND, file: &Path) -> Option<PathBuf> {
    ask_where(owner, &file.file_stem().unwrap_or_default().to_string_lossy(), Some(file))
}

fn is_jpg(path: &Path) -> bool {
    path.extension().is_some_and(|e| ["jpg", "jpeg"].iter().any(|j| e.eq_ignore_ascii_case(j)))
}

fn ask_where(owner: HWND, name: &str, beside: Option<&Path>) -> Option<PathBuf> {
    unsafe {
        let d: IFileSaveDialog = CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: w!("PNG"), pszSpec: w!("*.png") }, COMDLG_FILTERSPEC { pszName: w!("JPG"), pszSpec: w!("*.jpg;*.jpeg") }]).ok()?;
        let photo = beside.is_some_and(is_jpg);
        d.SetFileTypeIndex(if photo { 2 } else { 1 }).ok()?;
        d.SetDefaultExtension(if photo { w!("jpg") } else { w!("png") }).ok()?;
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

pub fn read(path: &Path) -> Result<(u32, u32, Vec<u8>)> {
    let (w, h, px) = image::decode(&std::fs::read(path).map_err(failed)?)?;
    if w.max(h) > LONGEST {
        return Err(Error::new(E_FAIL, "picture too large"));
    }
    Ok((w, h, px))
}

/// JPG if the name says so, otherwise PNG. If it cannot be written the old file stays as it was.
pub fn write(path: &Path, w: u32, h: u32, px: &[u8]) -> Result<()> {
    let bytes = if is_jpg(path) { image::encode_jpg(w, h, px)? } else { image::encode_png(w, h, px)? };
    let mut half = path.as_os_str().to_owned();
    half.push(".part");
    let done = std::fs::write(&half, bytes).and_then(|_| std::fs::rename(&half, path));
    done.map_err(|e| {
        let _ = std::fs::remove_file(&half);
        failed(e)
    })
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
        // A failed save leaves nothing behind.
        assert!(write(&dir.join("yok").join("a.png"), 40, 30, &px).is_err());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
        std::fs::write(&png, b"not a picture").unwrap();
        assert!(read(&png).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
