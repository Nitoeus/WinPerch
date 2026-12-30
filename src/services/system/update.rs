//! Newer versions of WinPerch: looks for one on GitHub at start and once a day; downloads it only when the user says so.
//!
//! The redirect of `releases/latest` is read instead of the GitHub API, whose limit is shared per IP address.

use crate::service::{self, News, Outbox};
use crate::{i18n, log, sys, web};
use std::fmt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;
use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};
use windows::core::{HSTRING, PCWSTR, w};

pub const CURRENT: &str = env!("CARGO_PKG_VERSION");
const HOST: PCWSTR = w!("github.com");
const REPO: &str = "Nitoeus/WinPerch";
const MOST: usize = 100 * 1024 * 1024;
/// Starting Windows is busy enough.
const FIRST: Duration = Duration::from_secs(20);
const DAY: Duration = Duration::from_secs(24 * 3600);
/// After a failure.
const AGAIN: Duration = Duration::from_secs(600);

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Version(u32, u32, u32);

impl Version {
    /// Only `1.2.3`; tags of test releases are not updates.
    pub fn parse(text: &str) -> Option<Self> {
        let mut parts = text.split('.').map(|p| p.parse::<u32>().ok());
        let v = Self(parts.next()??, parts.next()??, parts.next()??);
        parts.next().is_none().then_some(v)
    }
}

impl fmt::Display for Version {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.0, self.1, self.2)
    }
}

#[derive(Clone, PartialEq, Debug, Default)]
pub enum State {
    #[default]
    Unknown,
    Checking,
    CheckFailed,
    Latest,
    Available(Version),
    Downloading { version: Version, done: u64, whole: u64 },
    Failed(Version, String),
}

struct Now {
    /// The main perch and the docks.
    subs: Vec<Outbox>,
    state: State,
    /// Already announced.
    told: Option<Version>,
}

static NOW: Mutex<Now> = Mutex::new(Now { subs: Vec::new(), state: State::Unknown, told: None });

fn now() -> MutexGuard<'static, Now> {
    NOW.lock().unwrap_or_else(PoisonError::into_inner)
}

fn set(state: State) {
    let mut n = now();
    n.state = state.clone();
    n.subs.retain(|o| o.send(News::Update(state.clone())));
}

/// Is this version to be announced? Once for each.
pub fn tell(v: Version) -> bool {
    now().told.replace(v) != Some(v)
}

/// Tells `out` what is known now and every change after it.
pub fn follow(out: Outbox) {
    let mut n = now();
    out.send(News::Update(n.state.clone()));
    n.subs.push(out);
}

pub fn start(out: Outbox) {
    follow(out);
    service::spawn("update", || {
        let _ = std::fs::remove_dir_all(folder());
        std::thread::sleep(FIRST);
        loop {
            std::thread::sleep(if check() { DAY } else { AGAIN });
        }
    });
}

/// Asks GitHub. False if there was no answer.
fn check() -> bool {
    let was = now().state.clone();
    if matches!(was, State::Checking | State::Downloading { .. }) {
        return true;
    }
    set(State::Checking);
    let page = HSTRING::from(format!("/{REPO}/releases/latest"));
    match web::redirect(HOST, PCWSTR(page.as_ptr())) {
        Ok(to) => {
            let newer = to.as_deref().and_then(of_tag).filter(|v| Some(*v) > Version::parse(CURRENT));
            set(newer.map_or(State::Latest, State::Available));
            true
        }
        Err(e) => {
            log::line(&format!("could not look for updates: {e}"));
            set(unanswered(was));
            false
        }
    }
}

/// A version found before is still there when GitHub does not answer this time.
fn unanswered(was: State) -> State {
    if matches!(was, State::Available(_) | State::Failed(..)) { was } else { State::CheckFailed }
}

fn of_tag(page: &str) -> Option<Version> {
    let (_, tag) = page.split_once("/releases/tag/")?;
    Version::parse(tag.strip_prefix('v').unwrap_or(tag))
}

/// The user asked to look now.
pub fn check_now() {
    std::thread::spawn(check);
}

/// Only an installed copy can update itself; for a portable one the download page opens.
pub fn installed() -> bool {
    std::env::current_exe().is_ok_and(|exe| exe.with_file_name("unins000.exe").exists())
}

pub fn open_page(v: Version) {
    sys::open(format!("https://github.com/{REPO}/releases/tag/v{v}"), false);
}

/// Downloads and checks the installer, then starts it. The installer closes WinPerch cleanly and opens it again; if it
/// ends while we are still here, nothing was installed.
pub fn install(v: Version) {
    if !installed() {
        return open_page(v);
    }
    set(State::Downloading { version: v, done: 0, whole: 0 });
    std::thread::spawn(move || {
        let args = ["/SILENT", "/SUPPRESSMSGBOXES", "/NORESTART"];
        let ended = download(v).and_then(|setup| Command::new(setup).args(args).status().map_err(|e| e.to_string()));
        let why = ended.map_or_else(|e| e, |s| refused(s.code()));
        log::line(&format!("could not update to {v}: {why}"));
        set(State::Failed(v, why));
    });
}

/// What to tell when the installer has ended without closing WinPerch.
fn refused(code: Option<i32>) -> String {
    /// It could not begin: something of ours stayed open. See `PrepareToInstall` in installer.iss.
    const NOT_READY: [i32; 2] = [7, 8];
    match code {
        Some(c) if NOT_READY.contains(&c) => i18n::t("update.still_open").into(),
        c => i18n::tf("update.setup_ended", &[("code", &c.unwrap_or(-1))]),
    }
}

fn folder() -> PathBuf {
    std::env::temp_dir().join("WinPerch-Update")
}

fn download(v: Version) -> Result<PathBuf, String> {
    let name = format!("WinPerch-{v}-Setup.exe");
    let get = |file: &str, most, so_far: &mut dyn FnMut(u64, u64)| {
        let path = HSTRING::from(format!("/{REPO}/releases/download/v{v}/{file}"));
        web::fetch(HOST, PCWSTR(path.as_ptr()), most, so_far).map_err(|e| e.message())
    };
    let sums = get("SHA256SUMS.txt", 64 * 1024, &mut |_, _| {})?;
    let setup = get(&name, MOST, &mut |done, whole| set(State::Downloading { version: v, done, whole }))?;
    verify(&String::from_utf8_lossy(&sums), &name, &setup)?;
    let path = folder().join(name);
    std::fs::create_dir_all(folder()).and_then(|_| std::fs::write(&path, setup)).map_err(|e| e.to_string())?;
    Ok(path)
}

/// Does the line of `name` in `SHA256SUMS.txt` fit `data`?
fn verify(sums: &str, name: &str, data: &[u8]) -> Result<(), String> {
    let wanted = sums.lines().filter_map(|l| l.trim().split_once("  ")).find(|(_, file)| *file == name).map(|(sum, _)| sum);
    let wanted = wanted.ok_or(i18n::t("update.no_checksum"))?;
    if sha256(data)?.eq_ignore_ascii_case(wanted) { Ok(()) } else { Err(i18n::t("update.bad_checksum").into()) }
}

fn sha256(data: &[u8]) -> Result<String, String> {
    let mut sum = [0u8; 32];
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut sum) }.ok().map_err(|e| e.message())?;
    Ok(sum.iter().map(|b| format!("{b:02x}")).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn versions_compare_as_numbers() {
        let v = |t| Version::parse(t).unwrap();
        assert!(v("1.10.0") > v("1.9.9"));
        assert_eq!(v("1.2.0").to_string(), "1.2.0");
        assert!(["", "1.2", "1.2.3.4", "1.2.3-beta", "../1.2.3"].iter().all(|t| Version::parse(t).is_none()));
        assert!(Version::parse(CURRENT).is_some());
    }

    #[test]
    fn a_version_found_before_is_not_forgotten() {
        let v = Version::parse("9.0.0").unwrap();
        for was in [State::Available(v), State::Failed(v, "404".into())] {
            assert_eq!(unanswered(was.clone()), was);
        }
        for was in [State::Unknown, State::Latest, State::CheckFailed] {
            assert_eq!(unanswered(was), State::CheckFailed);
        }
    }

    #[test]
    fn an_installer_that_gave_up_says_why() {
        assert_eq!((refused(Some(7)), refused(Some(8))), (i18n::t("update.still_open").into(), i18n::t("update.still_open").into()));
        assert!(refused(Some(4)).contains('4') && refused(None) != refused(Some(7)));
    }

    #[test]
    fn reads_the_tag_from_the_redirect() {
        assert_eq!(of_tag("https://github.com/a/b/releases/tag/v1.3.0"), Version::parse("1.3.0"));
        // Without a release GitHub sends to the list.
        assert_eq!(of_tag("https://github.com/a/b/releases"), None);
    }

    #[test]
    fn only_the_right_file_passes() {
        let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        let sums = format!("{sum}  a.exe\r\n{sum}  b.zip\r\n");
        assert!(verify(&sums, "a.exe", b"abc").is_ok());
        assert!(verify(&sums, "a.exe", b"abd").is_err());
        assert!(verify(&sums, "c.exe", b"abc").is_err());
    }

    #[test]
    #[ignore = "connects to GitHub"]
    fn github_answers() {
        let v = of_tag(&web::redirect(HOST, w!("/sharkdp/bat/releases/latest")).unwrap().unwrap()).unwrap();
        let file = HSTRING::from(format!("/sharkdp/bat/releases/download/v{v}/bat-v{v}-x86_64-pc-windows-msvc.zip"));
        let mut last = (0, 0);
        let data = web::fetch(HOST, PCWSTR(file.as_ptr()), MOST, |done, whole| last = (done, whole)).unwrap();
        assert!(data.starts_with(b"PK") && last == (data.len() as u64, data.len() as u64));
        assert!(web::get(HOST, PCWSTR(file.as_ptr()), 1000).is_err());
        assert_eq!(web::redirect(HOST, w!("/sharkdp/no-such-repository/releases/latest")).unwrap(), None);
    }
}
