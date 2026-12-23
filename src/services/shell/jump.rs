//! Context list of a dock icon: the app's own shortcuts and recent files. Read from the Windows taskbar jump
//! lists; nothing is saved, the Windows privacy setting applies.

use crate::apps::{APP_ID, app_id};
use crate::{i18n, log};
use std::path::{Path, PathBuf};
use std::sync::mpsc::channel;
use std::time::Duration;
use windows::Win32::Foundation::{E_FAIL, PROPERTYKEY};
use windows::Win32::System::Com::StructuredStorage::{PropVariantToBoolean, PropVariantToStringAlloc};
use windows::Win32::System::Com::*;
use windows::Win32::UI::Shell::Common::IObjectArray;
use windows::Win32::UI::Shell::PropertiesSystem::IPropertyStore;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{Error, GUID, HSTRING, Interface, PCWSTR, Result};

/// If the list does not come within this time the menu opens without it.
const PATIENCE: Duration = Duration::from_millis(400);
const RECENTS: u32 = 8;
const TASKS: usize = 10;
const BIGGEST: u64 = 2 << 20;
const EXPLORER: &str = "Microsoft.Windows.Explorer";

const TITLE: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xF29F85E0_4FF9_1068_AB91_08002B27B3D9), pid: 2 };
const SEPARATOR: PROPERTYKEY = PROPERTYKEY { fmtid: APP_ID.fmtid, pid: 6 };
const CONTEXT: PROPERTYKEY = PROPERTYKEY { fmtid: APP_ID.fmtid, pid: 20 };

#[derive(Debug)]
pub struct Group {
    pub title: String,
    pub entries: Vec<Entry>,
}

#[derive(Debug)]
pub struct Entry {
    pub name: String,
    run: Run,
}

impl Entry {
    pub fn icon(&self) -> char {
        match &self.run {
            Run::File(p) if Path::new(p).extension().is_none() => '\u{E8B7}',
            Run::File(_) => '\u{E8A5}',
            _ => '\u{E8A7}',
        }
    }
}

#[derive(Debug)]
enum Run {
    File(String),
    /// Shortcut the app put in the list.
    Link(Vec<u8>),
    /// Store app and the arguments to give it.
    Store(String, String),
}

/// `ids`: the app's ids, `exe`: its program. Read on a separate thread so a slow network path does not stall
/// the dock.
pub fn load(mut ids: Vec<String>, exe: Option<String>) -> Vec<Group> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        }
        for id in exe.iter().flat_map(|e| [in_known_folder(e), Some(e.clone())]).flatten() {
            if !ids.iter().any(|i| i.eq_ignore_ascii_case(&id)) {
                ids.push(id);
            }
        }
        let _ = tx.send(gather(&ids));
    });
    rx.recv_timeout(PATIENCE).unwrap_or_default()
}

fn gather(ids: &[String]) -> Vec<Group> {
    let parts = ids.iter().find_map(|id| custom(&std::fs::read(custom_file(id)?).ok()?)).unwrap_or_default();
    // If an app with its own list did not want recent files, Windows does not show them either.
    let wanted = parts.is_empty() || parts.iter().any(|p| matches!(p, Part::Recent));
    let recent = ids.iter().filter(|_| wanted).map(|id| recent(id)).find(|r| !r.is_empty());
    let recent = recent.map(|entries| Group { title: i18n::t("shell.jump.recent").into(), entries });
    let own = parts.into_iter().filter_map(|p| if let Part::Own(g) = p { Some(g) } else { None });
    recent.into_iter().chain(own.filter(|g| !g.entries.is_empty())).collect()
}

/// Windows' recent (frequent for Explorer) list.
fn recent(id: &str) -> Vec<Entry> {
    let read = || -> Result<Vec<Entry>> {
        unsafe {
            let lists: IApplicationDocumentLists = CoCreateInstance(&ApplicationDocumentLists, None, CLSCTX_INPROC_SERVER)?;
            lists.SetAppID(&HSTRING::from(id))?;
            let kind = if id.eq_ignore_ascii_case(EXPLORER) { ADLT_FREQUENT } else { ADLT_RECENT };
            let all: IObjectArray = lists.GetList(kind, RECENTS)?;
            let mut out = Vec::new();
            for i in 0..all.GetCount()? {
                if let Ok(item) = all.GetAt::<IShellItem>(i) {
                    if let (Some(name), Some(path)) = (name_of(&item, SIGDN_NORMALDISPLAY), name_of(&item, SIGDN_DESKTOPABSOLUTEPARSING)) {
                        out.push(Entry { name, run: Run::File(path) });
                    }
                } else if let Some(e) = all.GetAt::<IShellLinkW>(i).ok().and_then(|l| entry(&l)) {
                    out.push(e);
                }
            }
            Ok(out)
        }
    };
    read().unwrap_or_default()
}

fn name_of(item: &IShellItem, how: SIGDN) -> Option<String> {
    unsafe {
        let p = item.GetDisplayName(how).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.filter(|s| !s.is_empty())
    }
}

/// File of the taskbar jump list; its name is a hash of the id.
fn custom_file(id: &str) -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var_os("APPDATA")?).join(format!("Microsoft\\Windows\\Recent\\CustomDestinations\\{:x}.customDestinations-ms", hash(id)));
    (std::fs::metadata(&p).ok()?.len() <= BIGGEST).then_some(p)
}

/// CRC-64 of the upper-case id.
fn hash(id: &str) -> u64 {
    let step = |crc: u64, b: u8| (0..8).fold(crc ^ b as u64, |c, _| if c & 1 != 0 { (c >> 1) ^ 0x92C6_4265_D321_39A4 } else { c >> 1 });
    id.to_uppercase().encode_utf16().flat_map(u16::to_le_bytes).fold(u64::MAX, step)
}

const KNOWN: [(GUID, &str); 8] = [
    (FOLDERID_System, "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}"),
    (FOLDERID_SystemX86, "{D65231B0-B2F1-4857-A4CE-A8E7C6EA7D27}"),
    (FOLDERID_Windows, "{F38BF404-1D43-42F2-9305-67DE0B28FC23}"),
    (FOLDERID_ProgramFilesX64, "{6D809377-6AF0-444B-8957-A3773F02200E}"),
    (FOLDERID_ProgramFilesX86, "{7C5A40EF-A0FB-4BFC-874A-C0F2E0B9FA8E}"),
    (FOLDERID_UserProgramFiles, "{5CD7AEE2-2219-4A67-B85D-6C9CE15660CB}"),
    (FOLDERID_LocalAppData, "{F1B32785-6FBA-4FCF-9D55-7B8E7F157091}"),
    (FOLDERID_RoamingAppData, "{3EB685DB-65F9-4CF6-A03A-E3EF65729F3D}"),
];

/// Windows identifies a program without its own id like this: `{folder id}\…\name.exe`.
fn in_known_folder(exe: &str) -> Option<String> {
    let folder = |id: &GUID| unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s
    };
    let lower = exe.to_lowercase();
    let holds = |f: &str| lower.starts_with(&format!("{}\\", f.to_lowercase()));
    // The longest of nested folders.
    let (f, name) = KNOWN.iter().filter_map(|(id, name)| Some((folder(id)?, name))).filter(|(f, _)| holds(f)).max_by_key(|(f, _)| f.len())?;
    Some(format!("{name}{}", exe.get(f.len()..)?))
}

enum Part {
    Own(Group),
    /// Windows' recent or frequent items come here.
    Recent,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let (a, b) = self.0.split_at_checked(n)?;
        self.0 = b;
        Some(a)
    }

    fn short(&mut self) -> Option<usize> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?) as usize)
    }

    fn long(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    fn text(&mut self) -> Option<String> {
        let n = self.short()? * 2;
        let units: Vec<u16> = self.take(n)?.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        Some(String::from_utf16_lossy(&units))
    }

    /// Consecutive shortcuts and the end of the section; None at a corrupt spot, what was read until then
    /// stays in `into`.
    fn links(&mut self, into: &mut Vec<Entry>) -> Option<()> {
        const SHELL_LINK: [u8; 16] = [1, 0x14, 2, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
        for _ in 0..self.long()?.min(64) {
            if self.take(16)? != SHELL_LINK {
                return None;
            }
            let (link, size) = open_link(self.0)?;
            self.take(size)?;
            into.extend(entry(&link).filter(|_| into.len() < TASKS));
        }
        self.long().map(drop)
    }
}

/// A `.customDestinations-ms` file. It has no documentation; stops at anything unrecognised.
fn custom(bytes: &[u8]) -> Option<Vec<Part>> {
    let mut r = Reader(bytes);
    if r.long()? != 2 {
        return None;
    }
    let n = r.long()?;
    r.long()?;
    let mut out = Vec::new();
    for _ in 0..n.min(16) {
        let title = match r.long() {
            Some(0) => r.text().map(|t| plain(&t)),
            Some(1) => {
                // Known section: 1 frequent, 2 recent.
                if matches!(r.long(), Some(1 | 2)) {
                    out.push(Part::Recent);
                }
                r.long();
                continue;
            }
            Some(2) => Some(i18n::t("shell.jump.tasks").to_string()),
            _ => None,
        };
        let Some(title) = title else { break };
        let mut entries = Vec::new();
        let whole = r.links(&mut entries);
        out.push(Part::Own(Group { title, entries }));
        if whole.is_none() {
            break;
        }
    }
    Some(out)
}

/// Shortcut and the room it takes in the file.
fn open_link(bytes: &[u8]) -> Option<(IShellLinkW, usize)> {
    unsafe {
        let stream = SHCreateMemStream(Some(bytes))?;
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistStream>().ok()?.Load(&stream).ok()?;
        let mut at = 0;
        stream.Seek(0, STREAM_SEEK_CUR, Some(&mut at)).ok()?;
        (at > 0 && at as usize <= bytes.len()).then_some((link, at as usize))
    }
}

fn link_bytes(link: &IShellLinkW) -> Option<Vec<u8>> {
    unsafe {
        let stream = SHCreateMemStream(None)?;
        link.cast::<IPersistStream>().ok()?.Save(&stream, false).ok()?;
        let mut size = 0;
        stream.Seek(0, STREAM_SEEK_CUR, Some(&mut size)).ok()?;
        stream.Seek(0, STREAM_SEEK_SET, None).ok()?;
        let mut bytes = vec![0u8; size as usize];
        stream.Read(bytes.as_mut_ptr() as _, size as u32, None).ok().ok()?;
        Some(bytes)
    }
}

/// Text Windows filled into a text box; empty if unreadable.
fn wide(read: impl FnOnce(&mut [u16]) -> Result<()>) -> String {
    let mut buf = [0u16; 1024];
    if read(&mut buf).is_err() {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(buf.len())])
}

fn filled(s: String) -> Option<String> {
    Some(s).filter(|s| !s.trim().is_empty())
}

fn entry(link: &IShellLinkW) -> Option<Entry> {
    unsafe {
        let store = link.cast::<IPropertyStore>().ok()?;
        let property = |key: &PROPERTYKEY| {
            let p = PropVariantToStringAlloc(&store.GetValue(key).ok()?).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as _));
            s.and_then(filled)
        };
        if store.GetValue(&SEPARATOR).and_then(|v| PropVariantToBoolean(&v)).is_ok_and(|b| b.as_bool()) {
            return None;
        }
        let about = || filled(wide(|b| link.GetDescription(b)));
        let file = || Some(Path::new(&wide(|b| link.GetPath(b, std::ptr::null_mut(), 0))).file_stem()?.to_string_lossy().into_owned());
        let name = property(&TITLE).or_else(about).and_then(|n| filled(plain(&n))).or_else(file)?;
        // A store app's shortcut has an id and arguments, not a program.
        let run = match app_id(&store).filter(|id| id.contains('!')) {
            Some(id) => Run::Store(id, filled(wide(|b| link.GetArguments(b))).or_else(|| property(&CONTEXT)).unwrap_or_default()),
            None => Run::Link(link_bytes(link)?),
        };
        Some(Entry { name, run })
    }
}

/// Names like "@C:\…\x.dll,-123" point to where the text is.
fn plain(text: &str) -> String {
    let found = if text.starts_with('@') { wide(|b| unsafe { SHLoadIndirectString(&HSTRING::from(text), b, None) }) } else { text.to_string() };
    found.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Entry {
    /// `exe`: a recent file should be opened by the app whose list is open, not the default program.
    pub fn run(self, exe: Option<String>) {
        std::thread::spawn(move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let done = match &self.run {
                // Store programs cannot be run directly.
                Run::File(path) => match exe.filter(|e| Path::new(path).is_file() && !e.contains("\\WindowsApps\\")) {
                    Some(exe) => execute(&exe, &format!("\"{path}\"")),
                    None => execute(path, ""),
                },
                Run::Link(bytes) => launch(bytes),
                Run::Store(id, words) => CoCreateInstance::<_, IApplicationActivationManager>(&ApplicationActivationManager, None, CLSCTX_LOCAL_SERVER)
                    .and_then(|m| m.ActivateApplication(&HSTRING::from(id), &HSTRING::from(words), AO_NONE))
                    .map(drop),
            };
            if let Err(e) = done {
                log::line(&format!("could not open the jump list shortcut: {e}"));
            }
        });
    }
}

fn execute(target: &str, words: &str) -> Result<()> {
    let (target, words) = (HSTRING::from(target), HSTRING::from(words));
    let mut info = SHELLEXECUTEINFOW { cbSize: size_of::<SHELLEXECUTEINFOW>() as u32, fMask: SEE_MASK_NOASYNC, lpFile: PCWSTR(target.as_ptr()), lpParameters: PCWSTR(words.as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default() };
    unsafe { ShellExecuteExW(&mut info) }
}

fn launch(bytes: &[u8]) -> Result<()> {
    let (link, _) = open_link(bytes).ok_or_else(|| Error::from_hresult(E_FAIL))?;
    unsafe {
        let words = HSTRING::from(wide(|b| link.GetArguments(b)));
        let folder = HSTRING::from(wide(|b| link.GetWorkingDirectory(b)));
        let list = link.GetIDList()?;
        let mut info = SHELLEXECUTEINFOW {
            cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOASYNC | SEE_MASK_IDLIST,
            lpIDList: list as _,
            lpParameters: PCWSTR(words.as_ptr()),
            lpDirectory: PCWSTR(folder.as_ptr()),
            nShow: SW_SHOWNORMAL.0,
            ..Default::default()
        };
        let done = ShellExecuteExW(&mut info);
        CoTaskMemFree(Some(list as _));
        done
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::core::w;

    fn link(name: &str) -> Vec<u8> {
        unsafe {
            let l: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            l.SetPath(w!("C:\\Windows\\notepad.exe")).unwrap();
            l.SetArguments(w!("/yeni")).unwrap();
            l.SetDescription(&HSTRING::from(name)).unwrap();
            link_bytes(&l).unwrap()
        }
    }

    #[test]
    fn ids_become_the_file_names_windows_uses() {
        assert_eq!(format!("{:x}", hash(EXPLORER)), "f01b4d95cf55d32a");
        let windows = std::env::var("SystemRoot").unwrap();
        assert_eq!(in_known_folder(&format!("{windows}\\System32\\mspaint.exe")).unwrap(), "{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\mspaint.exe");
        assert_eq!(in_known_folder("Z:\\oyun.exe"), None);
    }

    #[test]
    fn lists_are_read_and_broken_ones_do_no_harm() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        }
        let long = |all: &[u32]| all.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<u8>>();
        let guid = [1u8, 0x14, 2, 0, 0, 0, 0, 0, 0xC0, 0, 0, 0, 0, 0, 0, 0x46];
        let end = long(&[0xBABF_FBAB]);
        let name: Vec<u8> = "Sık".encode_utf16().flat_map(u16::to_le_bytes).collect();
        let known = [long(&[2, 3, 0, 1, 2]), end.clone()].concat();
        let own = [long(&[0]), vec![3, 0], name, long(&[1]), guid.to_vec(), link("Bir"), end.clone()].concat();
        let tasks = [long(&[2, 2]), guid.to_vec(), link("Yeni  pencere"), guid.to_vec(), link("Gizli"), end].concat();
        let file = [known, own, tasks].concat();
        let names = |b: &[u8]| -> Vec<String> {
            let show = |p: Part| match p {
                Part::Recent => "son".to_string(),
                Part::Own(g) => format!("{}:{}", g.title, g.entries.iter().map(|e| e.name.clone()).collect::<Vec<_>>().join(",")),
            };
            custom(b).unwrap_or_default().into_iter().map(show).collect()
        };
        assert_eq!(names(&file), ["son".to_string(), "Sık:Bir".into(), format!("{}:Yeni pencere,Gizli", i18n::t("shell.jump.tasks"))]);
        for n in (0..file.len()).step_by(7) {
            names(&file[..n]);
        }
        assert!(names(&[9; 200]).is_empty());
    }

    /// Writes only counts, not names: `cargo test jump_list -- --ignored --nocapture`
    #[test]
    #[ignore = "reads this computer's jump lists"]
    fn jump_list() {
        for id in [EXPLORER, "Brave", "Microsoft.VisualStudioCode", "com.squirrel.Discord.Discord", "Chrome", "MSEdge", "Valve.Steam.Client"] {
            let t = std::time::Instant::now();
            let all = load(vec![id.into()], None);
            println!("{id}: {:?} {:?}", all.iter().map(|g| (g.title.len(), g.entries.len())).collect::<Vec<_>>(), t.elapsed());
        }
    }
}
