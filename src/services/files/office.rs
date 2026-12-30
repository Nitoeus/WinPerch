//! Turns Word, Excel and PowerPoint documents into PDF. Windows cannot do this itself; the installed
//! Microsoft Office or LibreOffice is used. The document opens read-only, its macros do not run.

use crate::convert::{Done, Fail, Kind};
use crate::log;
use crate::i18n;
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, DISP_E_PARAMNOTFOUND, HANDLE, RPC_E_CALL_REJECTED, RPC_E_SERVERCALL_RETRYLATER};
use windows::Win32::System::Com::StructuredStorage::StgOpenStorage;
use windows::Win32::System::Com::*;
use windows::Win32::System::JobObjects::*;
use windows::Win32::System::Ole::DISPID_PROPERTYPUT;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::System::Variant::{VARIANT, VARIANT_0, VARIANT_0_0, VARIANT_0_0_0, VT_ERROR};
use windows::core::{GUID, HRESULT, HSTRING, PCWSTR, Result, w};

/// A busy Office is asked again for this long.
const PATIENCE: Duration = Duration::from_secs(60);
const LIBRE_LIMIT: Duration = Duration::from_secs(300);
/// Excel's "I am busy" reply.
const EXCEL_BUSY: HRESULT = HRESULT(0x800A_C472_u32 as i32);
const MACROS_OFF: i32 = 3;
/// A password no document has, given so a protected document fails instead of asking for a password.
const NO_PASSWORD: &str = "\u{1}yok";
/// Stands in an older presentation that has a password, in place of the usual number.
const LOCKED_SLIDES: u32 = 0xF3D1_C4DF;

#[derive(Clone, Copy, PartialEq, Debug)]
enum App {
    Word,
    Excel,
    PowerPoint,
}

impl App {
    fn of(kind: Kind) -> Option<Self> {
        match kind {
            Kind::Document => Some(App::Word),
            Kind::Sheet => Some(App::Excel),
            Kind::Slides => Some(App::PowerPoint),
            _ => None,
        }
    }

    /// List of its open documents.
    fn files(self) -> &'static str {
        match self {
            App::Word => "Documents",
            App::Excel => "Workbooks",
            App::PowerPoint => "Presentations",
        }
    }

    fn class(self) -> Option<GUID> {
        let name = match self {
            App::Word => w!("Word.Application"),
            App::Excel => w!("Excel.Application"),
            App::PowerPoint => w!("PowerPoint.Application"),
        };
        unsafe { CLSIDFromProgID(name).ok() }
    }
}

/// Can this kind of document be converted on this computer?
pub fn can(kind: Kind) -> bool {
    App::of(kind).is_some_and(|a| a.class().is_some() || libre().is_some())
}

/// Writes the PDF of the `from` document into the empty folder `dir`.
pub fn make(from: &Path, kind: Kind, dir: &Path, stop: &AtomicBool) -> Done<PathBuf> {
    let none = || Fail::Why(i18n::t("files.office.this_needs_microsoft_office"));
    let app = App::of(kind).ok_or_else(none)?;
    let made = dir.join("belge.pdf");
    let locked = locked(from);
    let failed = |why: &'static str| Fail::Why(i18n::t(if locked { "files.office.it_has_a_password" } else { why }));
    // The others are given a wrong password; PowerPoint would ask for the right one, in a window nobody sees.
    if locked && app == App::PowerPoint {
        return Err(failed(""));
    }
    if let Some(class) = app.class() {
        let done = with_office(app, &class, from, &made, stop);
        if stop.load(Ordering::Relaxed) {
            return Err(Fail::Stopped);
        }
        match done {
            Ok(()) if made.is_file() => return Ok(made),
            Ok(()) => log::line("convert: Office wrote no file"),
            // The error description may contain the file name; only the code goes to the log.
            Err(e) => log::line(&format!("convert: Office {:#x}", e.code().0)),
        }
        if libre().is_none() {
            return Err(failed("files.office.office_couldnt_open_this"));
        }
    }
    match with_libre(&libre().ok_or_else(none)?, from, dir, stop) {
        Err(Fail::Why(_)) if locked => Err(failed("")),
        done => done,
    }
}

/// Is the document closed with a password? Such ones are files of the older kind: newer documents are packed whole into
/// one part of it, older presentations say so with a number.
fn locked(p: &Path) -> bool {
    let read = STGM_READ | STGM_SHARE_EXCLUSIVE;
    unsafe {
        // It may be open in Office at the moment.
        let Ok(file) = StgOpenStorage(&HSTRING::from(p), None, STGM_READ | STGM_TRANSACTED | STGM_SHARE_DENY_NONE, None, 0) else { return false };
        if file.OpenStream(w!("EncryptedPackage"), None, read, 0).is_ok() {
            return true;
        }
        let mut head = [0u8; 16];
        let mut got = 0;
        let told = file.OpenStream(w!("Current User"), None, read, 0).is_ok_and(|s| s.Read(head.as_mut_ptr() as _, 16, Some(&mut got)).is_ok());
        told && got == 16 && head[12..] == LOCKED_SLIDES.to_le_bytes()
    }
}

/// An argument not given.
fn missing() -> VARIANT {
    let inner = VARIANT_0_0 { vt: VT_ERROR, wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: VARIANT_0_0_0 { scode: DISP_E_PARAMNOTFOUND.0 } };
    VARIANT { Anonymous: VARIANT_0 { Anonymous: std::mem::ManuallyDrop::new(inner) } }
}

fn text(p: &Path) -> VARIANT {
    VARIANT::from(p.to_string_lossy().as_ref())
}

/// Office object whose members are called by name.
struct Thing<'a>(IDispatch, &'a AtomicBool);

impl<'a> Thing<'a> {
    fn ask(&self, name: &str, how: DISPATCH_FLAGS, words: &[VARIANT]) -> Result<VARIANT> {
        // Arguments are given last to first.
        let mut words: Vec<VARIANT> = words.iter().rev().cloned().collect();
        let mut put = DISPID_PROPERTYPUT;
        let mut params = DISPPARAMS { rgvarg: words.as_mut_ptr(), cArgs: words.len() as u32, ..Default::default() };
        if how == DISPATCH_PROPERTYPUT {
            (params.rgdispidNamedArgs, params.cNamedArgs) = (&mut put, 1);
        }
        let name = HSTRING::from(name);
        let since = Instant::now();
        loop {
            let (mut id, mut out, mut what) = (0, VARIANT::default(), EXCEPINFO::default());
            // SAFETY: everything pointed to lives until the end of this round.
            let done = unsafe {
                let found = self.0.GetIDsOfNames(&GUID::zeroed(), &PCWSTR(name.as_ptr()), 1, 0, &mut id);
                found.and_then(|_| self.0.Invoke(id, &GUID::zeroed(), 0, how, &params, Some(&mut out), Some(&mut what), None))
            };
            let code = if what.scode != 0 { HRESULT(what.scode) } else { done.as_ref().err().map_or(HRESULT(0), |e| e.code()) };
            // SAFETY: this call filled it, not used afterwards.
            unsafe {
                std::mem::ManuallyDrop::drop(&mut what.bstrSource);
                std::mem::ManuallyDrop::drop(&mut what.bstrDescription);
                std::mem::ManuallyDrop::drop(&mut what.bstrHelpFile);
            }
            let busy = [RPC_E_CALL_REJECTED, RPC_E_SERVERCALL_RETRYLATER, EXCEL_BUSY].contains(&code);
            match done {
                Ok(()) => return Ok(out),
                Err(_) if busy && since.elapsed() < PATIENCE && !self.1.load(Ordering::Relaxed) => std::thread::sleep(Duration::from_millis(100)),
                Err(_) => return Err(code.into()),
            }
        }
    }

    fn call(&self, name: &str, words: &[VARIANT]) -> Result<VARIANT> {
        self.ask(name, DISPATCH_METHOD | DISPATCH_PROPERTYGET, words)
    }

    fn set(&self, name: &str, v: VARIANT) -> Result<()> {
        self.ask(name, DISPATCH_PROPERTYPUT, &[v]).map(drop)
    }

    fn thing(&self, name: &str, words: &[VARIANT]) -> Result<Thing<'a>> {
        IDispatch::try_from(&self.call(name, words)?).map(|d| Thing(d, self.1))
    }

    fn number(&self, name: &str) -> Result<i32> {
        i32::try_from(&self.call(name, &[])?)
    }
}

fn with_office(app: App, class: &GUID, from: &Path, made: &Path, stop: &AtomicBool) -> Result<()> {
    let office = Thing(unsafe { CoCreateInstance(class, None, CLSCTX_LOCAL_SERVER)? }, stop);
    // PowerPoint is single-instance: the user's open one may come, it is not closed.
    let theirs = office.number("Visible").is_ok_and(|v| v != 0);
    let old = Kept::of(&office);
    let files = office.thing(app.files(), &[]);
    let done = files.as_ref().map_err(Clone::clone).and_then(|files| {
        office.set("AutomationSecurity", MACROS_OFF.into())?;
        print(app, &office, files, from, made)
    });
    // Even if the document could not be opened the hidden Office does not stay behind; it stays if the user's
    // document came in between.
    if theirs || files.and_then(|f| f.number("Count")).unwrap_or(0) != 0 {
        old.give_back(&office);
    } else {
        let _ = office.call("Quit", &[]);
    }
    done
}

/// What is changed for our document and has to be as before for those of the user: macros, and the questions about work
/// that is not saved.
struct Kept([(&'static str, Result<VARIANT>); 2]);

impl Kept {
    fn of(office: &Thing) -> Self {
        Self(["AutomationSecurity", "DisplayAlerts"].map(|name| (name, office.call(name, &[]))))
    }

    fn give_back(self, office: &Thing) {
        for (name, was) in self.0 {
            if let Err(e) = was.and_then(|v| office.set(name, v)) {
                log::line(&format!("convert: Office {name} not given back {:#x}", e.code().0));
            }
        }
    }
}

fn print(app: App, office: &Thing, files: &Thing, from: &Path, made: &Path) -> Result<()> {
    let (from, made, none) = (text(from), text(made), missing);
    match app {
        App::Word => {
            office.set("DisplayAlerts", 0.into())?;
            // Name, format prompt, read-only, add to recent files, password.
            let d = files.thing("Open", &[from, false.into(), true.into(), false.into(), NO_PASSWORD.into()])?;
            let done = d.call("ExportAsFixedFormat", &[made, 17.into()]);
            let _ = d.call("Close", &[0.into()]);
            done.map(drop)
        }
        App::Excel => {
            office.set("DisplayAlerts", false.into())?;
            // Name, update links, read-only, delimiter, password.
            let d = files.thing("Open", &[from, 0.into(), true.into(), none(), NO_PASSWORD.into()])?;
            let done = d.call("ExportAsFixedFormat", &[0.into(), made]);
            let _ = d.call("Close", &[false.into()]);
            done.map(drop)
        }
        App::PowerPoint => {
            let _ = office.set("DisplayAlerts", 1.into());
            // Name, read-only, untitled, windowless.
            let d = files.thing("Open", &[from, (-1).into(), 0.into(), 0.into()])?;
            let done = d.call("SaveAs", &[made, 32.into()]);
            let _ = d.call("Close", &[]);
            done.map(drop)
        }
    }
}

/// LibreOffice's program.
fn libre() -> Option<PathBuf> {
    let mut buf = [0u16; 520];
    let mut size = size_of_val(&buf) as u32;
    let told = unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, w!("SOFTWARE\\LibreOffice\\UNO\\InstallPath"), None, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size)) };
    let told = told.is_ok().then(|| PathBuf::from(String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(0)])));
    let usual = std::env::var_os("ProgramFiles").map(|d| PathBuf::from(d).join("LibreOffice\\program"));
    told.into_iter().chain(usual).map(|d| d.join("soffice.exe")).find(|p| p.is_file())
}

/// The folder written as an address: `file:///C:/a%20b`.
fn address(dir: &Path) -> String {
    let byte = |b: u8| match b {
        b'\\' => "/".to_string(),
        b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' => (b as char).to_string(),
        _ => format!("%{b:02X}"),
    };
    format!("file:///{}", dir.to_string_lossy().bytes().map(byte).collect::<String>())
}

/// Ends all processes inside it on close: soffice.exe hands the real work to a child process.
struct Pen(HANDLE);

impl Pen {
    fn new() -> Result<Self> {
        unsafe {
            let pen = Self(CreateJobObjectW(None, None)?);
            let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            SetInformationJobObject(pen.0, JobObjectExtendedLimitInformation, &limits as *const _ as _, size_of_val(&limits) as u32)?;
            Ok(pen)
        }
    }
}

impl Drop for Pen {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.0);
        }
    }
}

fn with_libre(program: &Path, from: &Path, dir: &Path, stop: &AtomicBool) -> Done<PathBuf> {
    // Opens with its own profile folder: does not interfere with the user's open LibreOffice.
    let own = log::dir().join("libreoffice");
    let pen = Pen::new()?;
    let mut child = Command::new(program)
        .arg(format!("-env:UserInstallation={}", address(&own)))
        .args(["--headless", "--norestore", "--nolockcheck", "--convert-to", "pdf", "--outdir"])
        .arg(dir)
        .arg(from)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW.0)
        .spawn()?;
    unsafe { AssignProcessToJobObject(pen.0, HANDLE(child.as_raw_handle())) }?;
    let since = Instant::now();
    while child.try_wait()?.is_none() {
        if stop.load(Ordering::Relaxed) {
            return Err(Fail::Stopped);
        }
        if since.elapsed() > LIBRE_LIMIT {
            return Err(Fail::Why(i18n::t("files.office.libreoffice_didnt_answer")));
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    let made = std::fs::read_dir(dir)?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("pdf")));
    made.ok_or(Fail::Why(i18n::t("files.office.libreoffice_couldnt_open_this")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::Com::StructuredStorage::StgCreateDocfile;

    #[test]
    fn objects_are_used_by_the_names_of_their_members() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let (class, stop) = (CLSIDFromProgID(w!("Scripting.Dictionary")).unwrap(), AtomicBool::new(false));
            let d = Thing(CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER).unwrap(), &stop);
            d.set("CompareMode", 1.into()).unwrap();
            d.call("Add", &["ad".into(), 7.into()]).unwrap();
            assert_eq!((d.number("Count").unwrap(), d.number("CompareMode").unwrap()), (1, 1));
            // Argument order: name first, then value.
            assert_eq!(i32::try_from(&d.call("Item", &["AD".into()]).unwrap()).unwrap(), 7);
            assert!(d.call("Add", &["ad".into(), 8.into()]).is_err() && d.call("Yok", &[]).is_err());
        }
    }

    /// Files as Office writes them, with only the parts that are looked at.
    #[test]
    fn a_document_with_a_password_is_told_apart() {
        let home = std::env::temp_dir().join(format!("winperch-locked {}", std::process::id()));
        std::fs::create_dir_all(&home).unwrap();
        let put = |name: &str, part: PCWSTR, bytes: &[u8]| unsafe {
            let (p, new) = (home.join(name), STGM_CREATE | STGM_WRITE | STGM_SHARE_EXCLUSIVE);
            let file = StgCreateDocfile(&HSTRING::from(p.as_path()), new, None).unwrap();
            let s = file.CreateStream(part, new, 0, 0).unwrap();
            s.Write(bytes.as_ptr() as _, bytes.len() as u32, None).unwrap();
            p
        };
        let slides = |number: u32| [&[0, 0, 0xF6, 0x0F, 0x20, 0, 0, 0, 0x14, 0, 0, 0][..], &number.to_le_bytes(), &[0; 12]].concat();
        assert!(locked(&put("new.pptx", w!("EncryptedPackage"), b"...")));
        assert!(locked(&put("old.ppt", w!("Current User"), &slides(LOCKED_SLIDES))));
        assert!(!locked(&put("open.ppt", w!("Current User"), &slides(0xE391_C05F))));
        assert!(!locked(&put("open.doc", w!("WordDocument"), b"...")));
        std::fs::write(home.join("open.pptx"), b"PK\x03\x04").unwrap();
        assert!(!locked(&home.join("open.pptx")) && !locked(&home.join("gone.pptx")));
        // Known at once, whether or not there is a PowerPoint here.
        let why = make(&home.join("old.ppt"), Kind::Slides, &home, &AtomicBool::new(false));
        assert_eq!(why, Err(Fail::Why(i18n::t("files.office.it_has_a_password"))));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn what_was_changed_in_office_is_given_back() {
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            let (class, stop) = (CLSIDFromProgID(w!("Scripting.Dictionary")).unwrap(), AtomicBool::new(false));
            let d = Thing(CoCreateInstance(&class, None, CLSCTX_INPROC_SERVER).unwrap(), &stop);
            // Stands in for Office; it knows only one of the two.
            d.set("CompareMode", 1.into()).unwrap();
            let kept = Kept(["CompareMode", "DisplayAlerts"].map(|name| (name, d.call(name, &[]))));
            d.set("CompareMode", 0.into()).unwrap();
            kept.give_back(&d);
            assert_eq!(d.number("CompareMode").unwrap(), 1);
        }
    }

    #[test]
    fn another_program_makes_the_pdf_and_can_be_stopped() {
        assert_eq!(address(Path::new("C:\\a b\\ş")), "file:///C:/a%20b/%C5%9F");
        let home = std::env::temp_dir().join(format!("winperch-libre {}", std::process::id()));
        let out = home.join("çıktı");
        std::fs::create_dir_all(&out).unwrap();
        // A small program standing in for LibreOffice that understands the same arguments.
        let fake = |name: &str, body: &str| {
            let p = home.join(name);
            std::fs::write(&p, format!("@echo off\r\n:a\r\nif \"%~1\"==\"\" exit /b 1\r\nif \"%~1\"==\"--outdir\" goto b\r\nshift\r\ngoto a\r\n:b\r\n{body}\r\n")).unwrap();
            p
        };
        let from = home.join("rapor.docx");
        std::fs::write(&from, b"belge").unwrap();
        let (go, halt) = (AtomicBool::new(false), AtomicBool::new(true));
        let good = with_libre(&fake("iyi.cmd", "copy \"%~3\" \"%~2\\%~n3.pdf\" >nul"), &from, &out, &go).unwrap();
        assert_eq!(good, out.join("rapor.pdf"));
        std::fs::remove_file(&good).unwrap();
        assert!(matches!(with_libre(&fake("bos.cmd", "exit /b 0"), &from, &out, &go), Err(Fail::Why(_))));
        let t = Instant::now();
        assert_eq!(with_libre(&fake("uzun.cmd", "ping -n 20 127.0.0.1 >nul"), &from, &out, &halt), Err(Fail::Stopped));
        assert!(t.elapsed() < Duration::from_secs(5));
        std::thread::sleep(Duration::from_millis(200));
        std::fs::remove_dir_all(&home).unwrap();
    }
}
