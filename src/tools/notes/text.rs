//! Text files of the user: read and written the way they were found, letters and line ends included.

use super::ends::{self, Ends, Mixed};
use crate::page::MOST_PLAIN;
use crate::tools::files::chosen;
use crate::{disk, i18n, log};
use std::io::Write;
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::SystemTime;
use windows::Win32::Foundation::HWND;
use windows::Win32::Globalization::*;
use windows::Win32::Storage::FileSystem::{REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::core::{BOOL, HSTRING, Interface, PCWSTR, w};

/// How the letters are written.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Letters {
    Utf8,
    /// With a mark at the beginning.
    Utf8Marked,
    Utf16,
    Utf16Big,
    /// The old way of Windows, by the number of its table.
    Ansi(u32),
}

impl Letters {
    pub fn name(self) -> &'static str {
        match self {
            Letters::Utf8 | Letters::Utf8Marked => "UTF-8",
            Letters::Utf16 | Letters::Utf16Big => "UTF-16",
            Letters::Ansi(_) => i18n::t("tools.file.ansi"),
        }
    }
}


#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Way {
    pub letters: Letters,
    pub ends: Ends,
}

/// That of a new file.
pub const NEW: Way = Way { letters: Letters::Utf8, ends: Ends::Windows };

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Trouble {
    NotText,
    TooLong,
    Unreadable,
}

impl Trouble {
    pub fn text(self) -> &'static str {
        match self {
            Trouble::NotText => i18n::t("tools.file.not_text"),
            Trouble::TooLong => i18n::t("tools.file.too_long"),
            Trouble::Unreadable => i18n::t("tools.file.couldnt_read"),
        }
    }
}

/// Size and time of a file: whether another program has written to it.
pub type Stamp = (u64, Option<SystemTime>);

pub fn stamp(path: &Path) -> Option<Stamp> {
    let m = std::fs::metadata(path).ok()?;
    Some((m.file_size(), m.modified().ok()))
}

/// The text, how it was written and, if its lines do not all end the same way, the end of each.
pub fn read(path: &Path) -> Result<(String, Way, Option<Mixed>), Trouble> {
    let unreadable = |e: std::io::Error| {
        log::line(&format!("could not read a text file: {e}"));
        Trouble::Unreadable
    };
    // Twice as many bytes: in UTF-16 most letters take two.
    if std::fs::metadata(path).map_err(unreadable)?.len() > 2 * MOST_PLAIN as u64 {
        return Err(Trouble::TooLong);
    }
    decode(&std::fs::read(path).map_err(unreadable)?)
}

fn decode(bytes: &[u8]) -> Result<(String, Way, Option<Mixed>), Trouble> {
    let wide = |b: &[u8], one: fn([u8; 2]) -> u16| {
        let (all, rest) = b.as_chunks::<2>();
        let units: Vec<u16> = all.iter().map(|c| one(*c)).collect();
        // What cannot be read back exactly would be damaged by saving.
        String::from_utf16(&units).ok().filter(|_| rest.is_empty()).ok_or(Trouble::NotText)
    };
    let (text, letters) = match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => (String::from_utf8(rest.into()).map_err(|_| Trouble::NotText)?, Letters::Utf8Marked),
        [0xFF, 0xFE, rest @ ..] => (wide(rest, u16::from_le_bytes)?, Letters::Utf16),
        [0xFE, 0xFF, rest @ ..] => (wide(rest, u16::from_be_bytes)?, Letters::Utf16Big),
        _ => match std::str::from_utf8(bytes) {
            Ok(t) => (t.to_string(), Letters::Utf8),
            Err(_) => from_ansi(bytes).ok_or(Trouble::NotText)?,
        },
    };
    if text.contains('\0') {
        return Err(Trouble::NotText);
    }
    if text.len() > MOST_PLAIN {
        return Err(Trouble::TooLong);
    }
    let (text, ends, mixed) = ends::plain(&text, NEW.ends);
    Ok((text, Way { letters, ends }, mixed))
}

fn from_ansi(bytes: &[u8]) -> Option<(String, Letters)> {
    let table = match unsafe { GetACP() } {
        // Windows itself is set to UTF-8, which this is not.
        CP_UTF8 if i18n::turkish() => 1254,
        CP_UTF8 => 1252,
        n => n,
    };
    unsafe {
        let n = MultiByteToWideChar(table, Default::default(), bytes, None);
        let mut wide = vec![0u16; n as usize];
        MultiByteToWideChar(table, Default::default(), bytes, Some(&mut wide));
        let text = String::from_utf16(&wide).ok()?;
        // Only if it can be written back exactly.
        (to_ansi(&text, table)? == bytes).then_some((text, Letters::Ansi(table)))
    }
}

/// None if the table lacks one of the letters.
fn to_ansi(text: &str, table: u32) -> Option<Vec<u8>> {
    let wide: Vec<u16> = text.encode_utf16().collect();
    if wide.is_empty() {
        return Some(Vec::new());
    }
    let mut lacks = BOOL(0);
    unsafe {
        let n = WideCharToMultiByte(table, WC_NO_BEST_FIT_CHARS, &wide, None, None, Some(&mut lacks));
        let mut bytes = vec![0u8; n as usize];
        WideCharToMultiByte(table, WC_NO_BEST_FIT_CHARS, &wide, Some(&mut bytes), None, Some(&mut lacks));
        (n > 0 && !lacks.as_bool()).then_some(bytes)
    }
}

/// The way it was written comes back too: letters the old table lacks turn the file into UTF-8.
fn encode(text: String, way: Way) -> (Vec<u8>, Way) {
    let wide = |mark: [u8; 2], one: fn(u16) -> [u8; 2]| mark.into_iter().chain(text.encode_utf16().flat_map(one)).collect::<Vec<u8>>();
    let bytes = match way.letters {
        Letters::Utf8 => text.into_bytes(),
        Letters::Utf8Marked => [b"\xEF\xBB\xBF", text.as_bytes()].concat(),
        Letters::Utf16 => wide([0xFF, 0xFE], u16::to_le_bytes),
        Letters::Utf16Big => wide([0xFE, 0xFF], u16::to_be_bytes),
        Letters::Ansi(table) => match to_ansi(&text, table) {
            Some(b) => b,
            None => return (text.into_bytes(), Way { letters: Letters::Utf8, ..way }),
        },
    };
    (bytes, way)
}

/// Written beside it first, so if something goes wrong the old file stays as it was. `mixed`: the ends of its lines.
pub fn write(path: &Path, text: &str, way: Way, mixed: Option<&Mixed>) -> std::io::Result<(Way, Option<Mixed>)> {
    // Behind a link the file itself is meant.
    let path = std::fs::canonicalize(path).unwrap_or(path.into());
    let (text, mixed) = ends::with_ends(text, way.ends, mixed);
    let (bytes, way) = encode(text, way);
    let mut half = path.clone().into_os_string();
    half.push(format!(".{}.part", std::process::id()));
    let half = PathBuf::from(half);
    let there = path.exists();
    let filled = (|| {
        let mut f = std::fs::File::options().write(true).create_new(true).open(&half)?;
        f.write_all(&bytes)?;
        f.sync_all()
    })();
    let done = filled.and_then(|_| {
        if !there {
            return std::fs::rename(&half, &path);
        }
        // Who may read it and its other properties stay.
        let (to, from) = (HSTRING::from(path.as_path()), HSTRING::from(half.as_path()));
        in_place(&half, &path, || unsafe { ReplaceFileW(&to, &from, None, REPLACEFILE_IGNORE_MERGE_ERRORS, None, None) }.map_err(std::io::Error::from))
    });
    // With the old file gone it is the only copy on the disk.
    if done.is_err() && (path.exists() || !there) {
        let _ = std::fs::remove_file(&half);
    }
    done.map(|_| (way, mixed))
}

/// `swap` puts the new file in place of the old one. Windows may take the old one away and then fail to bring the new one.
fn in_place(half: &Path, path: &Path, swap: impl FnOnce() -> std::io::Result<()>) -> std::io::Result<()> {
    match swap() {
        Err(_) if !path.exists() => disk::patiently(|| std::fs::rename(half, path)),
        done => done,
    }
}

fn kinds(d: &IFileDialog) -> windows::core::Result<()> {
    let (texts, all) = (HSTRING::from(i18n::t("tools.file.texts")), HSTRING::from(i18n::t("tools.file.all")));
    unsafe { d.SetFileTypes(&[COMDLG_FILTERSPEC { pszName: PCWSTR(texts.as_ptr()), pszSpec: w!("*.txt;*.md;*.log") }, COMDLG_FILTERSPEC { pszName: PCWSTR(all.as_ptr()), pszSpec: w!("*.*") }]) }
}

/// None if the user gave up.
pub fn ask_open(owner: HWND) -> Option<PathBuf> {
    unsafe {
        let d: IFileDialog = CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?.cast().ok()?;
        kinds(&d).ok()?;
        chosen(&d, owner)
    }
}

/// Starts from the file that is open. Windows asks before an existing file is replaced.
pub fn ask_save(owner: HWND, beside: Option<&Path>) -> Option<PathBuf> {
    unsafe {
        let d: IFileDialog = CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).ok()?.cast().ok()?;
        kinds(&d).ok()?;
        d.SetDefaultExtension(w!("txt")).ok()?;
        let name = beside.and_then(Path::file_name).map_or_else(|| i18n::t("tools.file.name").into(), |n| n.to_string_lossy().into_owned());
        d.SetFileName(&HSTRING::from(name)).ok()?;
        if let Some(dir) = beside.and_then(Path::parent)
            && let Ok(f) = SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(dir), None)
        {
            let _ = d.SetFolder(&f);
        }
        chosen(&d, owner)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_file_is_written_back_byte_for_byte() {
        let utf16: Vec<u8> = [0xFF, 0xFE].into_iter().chain("ığ\r\n🍞".encode_utf16().flat_map(u16::to_le_bytes)).collect();
        let big: Vec<u8> = [0xFE, 0xFF].into_iter().chain("ığ\n".encode_utf16().flat_map(u16::to_be_bytes)).collect();
        // "şişe" the old Turkish way.
        let old = [0xFE, b'i', 0xFE, b'e', b'\r', b'\n'];
        for (bytes, ends) in [("İstanbul\r\nşğü\r\n".as_bytes(), Ends::Windows), ("a\nb".as_bytes(), Ends::Unix), (b"a\rb\r", Ends::OldMac), (b"", Ends::Windows), (b"\xEF\xBB\xBFx\ty\n", Ends::Unix), (&utf16, Ends::Windows), (&big, Ends::Unix), (&old, Ends::Windows)] {
            let (text, way, mixed) = decode(bytes).unwrap();
            assert!(!text.contains('\r') && way.ends == ends && mixed.is_none(), "{text:?} {way:?}");
            assert_eq!(encode(ends::with_ends(&text, way.ends, None).0, way), (bytes.to_vec(), way));
        }
        assert_eq!(to_ansi("şişe", 1254).unwrap(), [0xFE, b'i', 0xFE, b'e']);
        // A letter the old table lacks is not lost.
        let way = Way { letters: Letters::Ansi(1254), ends: Ends::Unix };
        assert_eq!(encode("ş 🍞".into(), way), ("ş 🍞".as_bytes().to_vec(), Way { letters: Letters::Utf8, ..way }));
    }

    #[test]
    fn what_is_not_text_is_refused() {
        assert_eq!(decode(b"PK\x03\x04\0\0"), Err(Trouble::NotText));
        assert_eq!(decode(&[0xFF, 0xFE, 0x41]), Err(Trouble::NotText));
        assert_eq!(decode(&[0xFF, 0xFE, 0x00, 0xD8]), Err(Trouble::NotText));
        assert_eq!(decode(&vec![b'a'; MOST_PLAIN + 1]), Err(Trouble::TooLong));
        assert_eq!(read(Path::new("C:\\yok\\yok.txt")), Err(Trouble::Unreadable));
    }

    #[test]
    fn a_failed_save_leaves_the_old_file() {
        let dir = std::env::temp_dir().join(format!("winperch-text-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("liste ğ.txt");
        write(&path, "bir\niki", NEW, None).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"bir\r\niki");
        let before = stamp(&path);
        write(&path, "bir", NEW, None).unwrap();
        assert!(read(&path) == Ok(("bir".into(), NEW, None)) && stamp(&path) != before);
        // Someone else is holding it.
        let held = { use std::os::windows::fs::OpenOptionsExt; std::fs::File::options().read(true).share_mode(1).open(&path).unwrap() };
        assert!(write(&path, "yeni", NEW, None).is_err());
        drop(held);
        assert_eq!((std::fs::read(&path).unwrap().as_slice(), std::fs::read_dir(&dir).unwrap().count()), (&b"bir"[..], 1));
        assert!(write(&dir.join("yok").join("a.txt"), "x", NEW, None).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Windows took the old file away and did not bring the new one.
    #[test]
    fn a_file_is_never_lost_between_the_old_and_the_new() {
        let dir = std::env::temp_dir().join(format!("winperch-between-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (path, half) = (dir.join("a.txt"), dir.join("a.part"));
        std::fs::write(&path, "old").unwrap();
        std::fs::write(&half, "new").unwrap();
        let failed = || Err(std::io::Error::from_raw_os_error(1176));
        let done = in_place(&half, &path, || std::fs::remove_file(&path).and_then(|_| failed()));
        assert!(done.is_ok() && std::fs::read(&path).unwrap() == b"new" && !half.exists());
        // The old one stayed: it was not replaced.
        std::fs::write(&half, "newer").unwrap();
        assert!(in_place(&half, &path, failed).is_err() && std::fs::read(&path).unwrap() == b"new");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lines_that_end_in_different_ways_stay_so() {
        let dir = std::env::temp_dir().join(format!("winperch-ends-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.log");
        std::fs::write(&path, "bir\r\niki\nüç\r\n").unwrap();
        let (text, way, mixed) = read(&path).unwrap();
        let (way, mixed) = write(&path, &text.replace("iki", "2"), way, mixed.as_ref()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "bir\r\n2\nüç\r\n");
        write(&path, "bir\n2\n", way, mixed.as_ref()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "bir\r\n2\n");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}