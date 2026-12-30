//! Apps on the dock: pins and open windows. Shell calls can be slow, so everything is gathered on a separate
//! thread and the dock only draws the result.

use crate::image::Pixels;
use crate::search::{shell_icon, shell_name};
use crate::i18n;
use crate::own::Own;
use crate::pins::{Pin, Pins};
use crate::service::{News, Outbox, spawn};
use crate::{actions, disk, versions};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, PROPERTYKEY};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoTaskMemFree, IPersistFile, STGM_READ};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, GUID, HSTRING, Interface, PWSTR};

const EXPLORER: &str = "shell:AppsFolder\\Microsoft.Windows.Explorer";
/// Targets taken from the app list start with this.
const LISTED: &str = "shell:AppsFolder\\";
pub const APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid: 5 };

#[derive(Clone, Default)]
pub struct App {
    /// Both id and target to open: an AppsFolder path or an exe path.
    pub target: String,
    pub name: String,
    pub icon: Option<Arc<Pixels>>,
    pub pinned: bool,
    /// Most recently used first.
    pub windows: Vec<isize>,
    /// Ids Windows knows the app by: its notifications and jump list are found with these.
    pub ids: Vec<String>,
    pub exe: Option<String>,
    /// If a folder, its contents; their windows are gathered in `windows`.
    pub inside: Vec<App>,
}

/// Targets of folders on the dock start with this and end with the name. So names are unique.
const FOLDER: &str = "klasor:";
/// A folder takes at most this many apps.
pub const FOLDER_MOST: usize = 30;

impl App {
    pub fn is_folder(&self) -> bool {
        self.target.starts_with(FOLDER)
    }

    pub fn full(&self) -> bool {
        self.inside.len() >= FOLDER_MOST
    }

    /// Its contents if a folder, otherwise itself.
    pub fn each(&self) -> &[App] {
        if self.is_folder() { &self.inside } else { std::slice::from_ref(self) }
    }

    /// Looks the same on the dock.
    pub fn same(&self, b: &App) -> bool {
        self.target == b.target && self.windows == b.windows && self.pinned == b.pinned && self.name == b.name && self.icon.is_some() == b.icon.is_some() && self.inside.len() == b.inside.len() && self.inside.iter().zip(&b.inside).all(|(a, b)| a.same(b))
    }
}

pub fn folder_key(name: &str) -> String {
    format!("{FOLDER}{name}")
}

/// A folder is known by its name: one that is taken already gets a number.
pub fn free_name(name: &str, taken: impl Fn(&str) -> bool) -> String {
    std::iter::once(name.to_string()).chain((2..).map(|n| format!("{name} {n}"))).find(|n| !taken(n)).unwrap_or_default()
}

pub enum Cmd {
    Refresh,
    Pin(String),
    /// Items dropped from outside go before this pin; at the end if None.
    Drop(Vec<String>, Option<String>),
    Unpin(String),
    /// New order given by dragging.
    Order(Vec<String>),
    /// The first was dropped on the second: they become a folder or go into the folder.
    Join(String, String),
    /// Puts the app into this folder, or a new folder if None.
    Put(String, Option<String>),
    TakeOut(String),
    Rename(String, String),
    Ungroup(String),
}

/// The dock's line to its apps, and what is pinned there: targets and the programs they stand for. For the search and the
/// start menu, which can pin too.
type Line = (Weak<Sender<Cmd>>, Vec<(String, Option<String>)>);
static DOCK: Mutex<Line> = Mutex::new((Weak::new(), Vec::new()));

fn dock() -> MutexGuard<'static, Line> {
    DOCK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Lets others pin for as long as the returned line is kept.
pub fn share(tx: Sender<Cmd>) -> Arc<Sender<Cmd>> {
    let line = Arc::new(tx);
    dock().0 = Arc::downgrade(&line);
    line
}

/// Is it on the dock? None if there is no dock.
pub fn pinned(target: &str) -> Option<bool> {
    let all = {
        let dock = dock();
        dock.0.upgrade()?;
        dock.1.clone()
    };
    let same = |file: String| all.iter().any(|(_, f)| f.as_ref().is_some_and(|f| f.eq_ignore_ascii_case(&file)));
    Some(all.iter().any(|(t, _)| t == target) || program(target, link_of(target).as_ref()).is_some_and(same))
}

/// Asks the dock's apps for something; nothing happens without a dock.
pub fn ask(cmd: Cmd) {
    if let Some(tx) = dock().0.upgrade() {
        let _ = tx.send(cmd);
    }
}

static KNOWN_WINDOWS: Mutex<Vec<(Vec<String>, Vec<isize>)>> = Mutex::new(Vec::new());

pub fn focus_or_open(id: &str) {
    if id.is_empty() {
        return;
    }
    let known = KNOWN_WINDOWS.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|(ids, ws)| !ws.is_empty() && ids.iter().any(|x| x.eq_ignore_ascii_case(id))).and_then(|(_, ws)| ws.first().copied()).filter(|h| unsafe { IsWindow(Some(HWND(*h as _))).as_bool() });
    let hwnd = known.or_else(|| {
        let mut temp = HashMap::new();
        running(&mut temp).into_iter().find(|(o, _)| o.id.as_deref().is_some_and(|x| x.eq_ignore_ascii_case(id))).map(|(_, h)| h)
    });
    unsafe {
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        if let Some(h) = hwnd {
            crate::focus::bring(HWND(h as _));
        } else {
            crate::sys::open(format!("shell:AppsFolder\\{id}"), false);
        }
    }
}

pub fn start(out: Outbox, rx: Receiver<Cmd>) {
    spawn("dock apps", move || {
        let mut pins = load_pins();
        let mut order = Vec::new();
        // Contents of stored shortcuts: the windows they open are recognised by this.
        let mut links: Vec<(String, Link)> = Vec::new();
        let mut asked: HashSet<String> = HashSet::new();
        let mut owners: HashMap<isize, (u32, Owner)> = HashMap::new();
        let mut looks: HashMap<String, Look> = HashMap::new();
        // Stays even when the app closes: the pin's count and list stay visible.
        let mut known: HashMap<String, (Vec<String>, Option<String>)> = HashMap::new();
        loop {
            join_missed(&mut pins);
            let old = pins.clone();
            follow_updates(&mut pins, versions::moved_to);
            if pins != old {
                save_pins(&mut pins);
            }
            let flat = pins.targets();
            links.retain(|(t, _)| flat.contains(t));
            asked.retain(|t| flat.contains(t));
            for t in &flat {
                if !links.iter().any(|(l, _)| l == t) && asked.insert(t.clone()) {
                    links.extend(link_of(t).map(|l| (t.clone(), l)));
                }
            }
            let stands_for = |t: &String| program(t, links.iter().find(|(l, _)| l == t).map(|(_, l)| l));
            dock().1 = flat.iter().map(|t| (t.clone(), stands_for(t))).collect();
            let place = |(o, h): (Owner, isize)| {
                let target = o.under(&flat, &links);
                let (ids, exe) = known.entry(target.clone()).or_insert_with(|| identity(&target));
                if let Some(id) = o.id.filter(|i| !ids.contains(i)) {
                    ids.push(id);
                }
                *exe = Some(o.exe);
                (target, h)
            };
            let running: Vec<_> = running(&mut owners).into_iter().map(place).collect();
            let apps = arrange(&flat, &running, &mut order);
            let apps: Vec<App> = apps
                .into_iter()
                .map(|(target, pinned, windows)| {
                    let look = looks.entry(target.clone()).or_default();
                    if look.renew(&target) {
                        asked.remove(&target);
                    }
                    let (name, icon) = (look.name.clone(), look.icon.clone());
                    let (ids, exe) = known.entry(target.clone()).or_insert_with(|| identity(&target)).clone();
                    App { target, name, icon, pinned, windows, ids, exe, inside: Vec::new() }
                })
                .collect();
            *KNOWN_WINDOWS.lock().unwrap_or_else(|e| e.into_inner()) = apps.iter().map(|a| (a.ids.clone(), a.windows.clone())).collect();
            let again = disk::stuck(&pins_path()) || apps.iter().any(|a| looks.get(&a.target).is_some_and(Look::unsure));
            out.send(News::Apps(nest(&pins, apps)));
            let first = match rx.recv_timeout(if again { AGAIN } else { Duration::MAX }) {
                Ok(cmd) => cmd,
                Err(RecvTimeoutError::Timeout) => Cmd::Refresh,
                Err(RecvTimeoutError::Disconnected) => return Ok(()),
            };
            // Windows open and close in batches; look once things settle.
            std::thread::sleep(Duration::from_millis(90));
            for cmd in std::iter::once(first).chain(rx.try_iter()) {
                let old = pins.clone();
                change(&mut pins, cmd);
                if pins != old {
                    save_pins(&mut pins);
                    drop_links(&old, &pins);
                }
            }
        }
    });
}

/// Pins of programs that an update moved to another folder go on under the new path.
fn follow_updates(pins: &mut Pins, moved_to: impl Fn(&str) -> Option<String>) {
    for old in pins.targets() {
        if let Some(new) = moved_to(&old) {
            // The same path may be pinned in other letter case.
            let new = pins.targets().into_iter().find(|p| p.eq_ignore_ascii_case(&new)).unwrap_or(new);
            pins.replace(&old, &new);
        }
    }
    pins.0.retain(|p| !matches!(p, Pin::Folder { apps, .. } if apps.is_empty()));
}

/// The pin of this program, if it has one: the same target, or another one that opens the same file.
fn pin_of(pins: &Pins, target: &str) -> Option<String> {
    let all = pins.targets();
    if let Some(p) = all.iter().find(|p| p.eq_ignore_ascii_case(target)) {
        return Some(p.clone());
    }
    let file = program(target, link_of(target).as_ref())?;
    all.into_iter().find(|p| program(p, link_of(p).as_ref()).is_some_and(|f| f.eq_ignore_ascii_case(&file)))
}

fn key(p: &Pin) -> String {
    match p {
        Pin::App(t) => t.clone(),
        Pin::Folder { name, .. } => folder_key(name),
    }
}

fn change(pins: &mut Pins, cmd: Cmd) {
    let at = |pins: &Pins, k: &str| pins.0.iter().position(|p| key(p) == k);
    match cmd {
        Cmd::Refresh => return,
        Cmd::Pin(t) if pin_of(pins, &t).is_some() => {}
        Cmd::Pin(t) => pins.add(&t),
        Cmd::Drop(all, before) => {
            let mut to = before.and_then(|b| at(pins, &b)).unwrap_or(pins.0.len());
            for t in all.iter().filter_map(|p| pinnable(p)) {
                // If already pinned only its place changes; inside a folder it stays where it is.
                let t = pin_of(pins, &t).unwrap_or(t);
                pins.add(&t);
                if let Some(from) = at(pins, &t) {
                    pins.shift(from, to);
                    to = at(pins, &t).map_or(to, |i| i + 1);
                }
            }
        }
        Cmd::Unpin(t) => pins.remove(&pin_of(pins, &t).unwrap_or(t)),
        // Those not in the list stay at the end in order.
        Cmd::Order(all) => pins.0.sort_by_key(|p| all.iter().position(|t| *t == key(p)).unwrap_or(usize::MAX)),
        Cmd::Join(from, into) => {
            if let (Some(from), Some(into)) = (at(pins, &from), at(pins, &into))
                && pins.apps(into).len() < FOLDER_MOST
            {
                pins.join(from, into);
            }
        }
        Cmd::Put(t, Some(folder)) => {
            if let Some(f) = at(pins, &folder)
                && !pins.apps(f).contains(&t)
                && pins.apps(f).len() < FOLDER_MOST
            {
                pins.toggle(f, &t);
                pins.tidy(f, f);
            }
        }
        Cmd::Put(t, None) => match at(pins, &t) {
            Some(i) => pins.0[i] = Pin::Folder { name: String::new(), apps: vec![t] },
            None => {
                let f = pins.new_folder();
                pins.toggle(f, &t);
            }
        },
        Cmd::TakeOut(t) => {
            let found = (0..pins.0.len()).find_map(|f| Some((f, pins.apps(f).iter().position(|a| *a == t)?)));
            if let Some((f, i)) = found {
                pins.take_out(f, i);
            }
        }
        Cmd::Rename(folder, name) => {
            if let Some(f) = at(pins, &folder) {
                // The other one keeps its name.
                let taken = |n: &str| at(pins, &folder_key(n)).is_some_and(|i| i != f);
                let name = Some(name.trim()).filter(|n| !n.is_empty()).map(|n| free_name(n, taken));
                pins.rename(f, name.unwrap_or_default());
            }
        }
        Cmd::Ungroup(folder) => {
            if let Some(f) = at(pins, &folder) {
                pins.ungroup(f);
            }
        }
    }
    pins.0.retain(|p| !matches!(p, Pin::Folder { apps, .. } if apps.is_empty()));
    // A folder is identified by its name: no empty names or two identical names.
    let mut taken: Vec<String> = Vec::new();
    for p in &mut pins.0 {
        if let Pin::Folder { name, .. } = p {
            *name = free_name(if name.is_empty() { i18n::t("shell.apps.folder") } else { name }, |n| taken.iter().any(|t| t == n));
            taken.push(name.clone());
        }
    }
}

/// Puts apps that are in folders inside their folders.
fn nest(pins: &Pins, flat: Vec<App>) -> Vec<App> {
    let (pinned, rest): (Vec<App>, Vec<App>) = flat.into_iter().partition(|a| a.pinned);
    let find = |t: &String| pinned.iter().find(|a| a.target == *t).cloned();
    let top = pins.0.iter().filter_map(|p| match p {
        Pin::App(t) => find(t),
        Pin::Folder { name, apps } => {
            let inside: Vec<App> = apps.iter().filter_map(find).collect();
            let windows = inside.iter().flat_map(|a| a.windows.iter().copied()).collect();
            Some(App { target: key(p), name: name.clone(), pinned: true, windows, inside, ..App::default() })
        }
    });
    top.chain(rest).collect()
}

/// Pins first, then the others in launch order. Open apps do not change places.
fn arrange(pins: &[String], running: &[(String, isize)], order: &mut Vec<String>) -> Vec<(String, bool, Vec<isize>)> {
    order.retain(|t| running.iter().any(|(r, _)| r == t));
    for (t, _) in running {
        if !order.contains(t) {
            order.push(t.clone());
        }
    }
    let windows = |t: &String| running.iter().filter(|(r, _)| r == t).map(|(_, h)| *h).collect();
    let pinned = pins.iter().map(|t| (t.clone(), true, windows(t)));
    pinned.chain(order.iter().filter(|t| !pins.contains(t)).map(|t| (t.clone(), false, windows(t)))).collect()
}

/// Id and program derived from the target.
fn identity(target: &str) -> (Vec<String>, Option<String>) {
    match target.strip_prefix("shell:AppsFolder\\") {
        None if Own::of_target(target).is_some() => (Vec::new(), None),
        Some(id) => (vec![id.to_string()], None),
        None => (Vec::new(), Some(target.to_string())),
    }
}

/// Name and icon. What Windows could not give, as in the rush after signing in, is asked for again.
#[derive(Default)]
struct Look {
    name: String,
    icon: Option<Arc<Pixels>>,
    tries: u32,
    at: Option<Instant>,
}

/// Every pause is twice as long as the one before; after the last try, some four minutes later, it has none.
const TRIES: u32 = 8;
const AGAIN: Duration = Duration::from_secs(2);

impl Look {
    fn unsure(&self) -> bool {
        self.icon.is_none() && self.tries < TRIES
    }

    /// True if it was asked for.
    fn renew(&mut self, target: &str) -> bool {
        if !self.unsure() || self.at.is_some_and(|t| t.elapsed() < Duration::from_secs(1 << self.tries)) {
            return false;
        }
        let stem = || Path::new(target).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        let name = shell_name(target).map(|n| n.trim_end_matches(".exe").to_string());
        *self = Self { name: name.unwrap_or_else(stem), icon: shell_icon(target), tries: self.tries + 1, at: Some(Instant::now()) };
        true
    }
}

#[derive(Clone)]
struct Owner {
    target: String,
    exe: String,
    /// The window's or package's own id.
    id: Option<String>,
}

impl Owner {
    /// The window's place on the dock: the pin of the same program if any, otherwise its own target.
    fn under(&self, pins: &[String], links: &[(String, Link)]) -> String {
        if !pins.contains(&self.target)
            && let Some((pin, _)) = links.iter().find(|(_, l)| l.opened(self))
        {
            return pin.clone();
        }
        // Web apps installed with a browser are not the browser itself; nor are our programs the dock.
        let apart = self.target.contains("_crx_") || Own::of_target(&self.target).is_some();
        let same = |p: &&String| **p == self.target || (!apart && same_program(p, &self.exe));
        // One pinned from the app list says only there which file it opens.
        let listed = |p: &&String| !apart && links.iter().any(|(t, l)| t == *p && l.stands_for(self));
        pins.iter().find(same).or_else(|| pins.iter().find(listed)).unwrap_or(&self.target).clone()
    }
}

/// Same-named exes, one under the other's folder: "Discord\\Discord.exe" and "Discord\\app-1.0\\Discord.exe".
fn same_program(a: &str, b: &str) -> bool {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let split = |p: &str| p.rsplit_once('\\').map(|(d, f)| (format!("{d}\\"), f.to_string()));
    match (split(&a), split(&b)) {
        (Some((da, fa)), Some((db, fb))) => fa == fb && fa.ends_with(".exe") && (da.starts_with(&db) || db.starts_with(&da)),
        _ => false,
    }
}

fn running(owners: &mut HashMap<isize, (u32, Owner)>) -> Vec<(Owner, isize)> {
    extern "system" fn add(h: HWND, all: LPARAM) -> BOOL {
        unsafe { (*(all.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
    }
    all.retain(|h| on_taskbar(*h));
    owners.retain(|h, _| all.iter().any(|w| w.0 as isize == *h));
    all.into_iter()
        .filter_map(|h| {
            let key = h.0 as isize;
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
            // Windows reuses window handles; the process must match too.
            if let Some((_, t)) = owners.get(&key).filter(|(p, _)| *p == pid) {
                return Some((t.clone(), key));
            }
            let target = owner(h, pid)?;
            owners.insert(key, (pid, target.clone()));
            Some((target, key))
        })
        .collect()
}

/// Is it one of the windows the Windows taskbar would show?
fn on_taskbar(h: HWND) -> bool {
    unsafe {
        let style = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        let forced = style.contains(WS_EX_APPWINDOW);
        let owned = GetWindow(h, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        if !IsWindowVisible(h).as_bool() || GetWindowTextLengthW(h) == 0 || (!forced && (owned || style.contains(WS_EX_TOOLWINDOW) || style.contains(WS_EX_NOACTIVATE))) {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        cloaked == 0 && class_of(h) != "Progman"
    }
}

pub fn class_of(h: HWND) -> String {
    let mut class = [0u16; 32];
    let n = unsafe { GetClassNameW(h, &mut class) } as usize;
    String::from_utf16_lossy(&class[..n])
}

fn owner(h: HWND, pid: u32) -> Option<Owner> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut buf, mut len) = ([0u16; 1024], 1024);
        let got = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let mut exe = String::from_utf16_lossy(&buf[..len as usize]);
        // A store app's versioned path changes on update; its id does not.
        let (mut id, mut n) = ([0u16; 256], 256);
        let packaged = GetApplicationUserModelId(p, &mut n, Some(PWSTR(id.as_mut_ptr()))).is_ok().then(|| String::from_utf16_lossy(&id[..(n as usize).saturating_sub(1)]));
        let _ = CloseHandle(p);
        got.ok()?;
        // They run from the same exe as the dock.
        if let Some(o) = Own::of_class(&class_of(h)) {
            return Some(Owner { target: o.target().into(), exe, id: None });
        }
        // Steam's windows belong to its helper process: ...\\Steam\\bin\\cef\\...\\steamwebhelper.exe
        if let Some(at) = exe.find("\\bin\\cef\\").filter(|_| exe.ends_with("\\steamwebhelper.exe")) {
            exe = format!("{}\\steam.exe", &exe[..at]);
        }
        let own = SHGetPropertyStoreForWindow::<IPropertyStore>(h).ok().and_then(|s| app_id(&s));
        let id = own.clone().or(packaged.clone());
        let target = own.into_iter().chain(packaged).find_map(|id| in_apps_folder(&id));
        // The store app's frame has not got its id yet: checked again on the next event.
        if target.is_none() && exe.ends_with("ApplicationFrameHost.exe") {
            return None;
        }
        Some(Owner { target: target.unwrap_or_else(|| exe.clone()), exe, id })
    }
}

pub unsafe fn app_id(store: &IPropertyStore) -> Option<String> {
    unsafe {
        let p = PropVariantToStringAlloc(&store.GetValue(&APP_ID).ok()?).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.filter(|s| !s.is_empty())
    }
}

fn in_apps_folder(id: &str) -> Option<String> {
    let target = format!("shell:AppsFolder\\{id}");
    shell_name(&target).map(|_| target)
}

fn pins_path() -> PathBuf {
    crate::log::dir().join("dock-pins.txt")
}

/// Each line is an app's target; a folder line is the same as in the start menu's file.
fn pins_from(text: &str) -> Pins {
    Pins(text.lines().filter(|l| !l.is_empty()).flat_map(|l| if l.contains('\t') { Pins::parse(l).0 } else { vec![Pin::App(l.into())] }).collect())
}

fn pins_text(pins: &Pins) -> String {
    let line = |p: &Pin| match p {
        Pin::App(t) => t.clone(),
        Pin::Folder { name, apps } => format!("k\t{name}\t{}", apps.join("\t")),
    };
    pins.0.iter().map(line).collect::<Vec<_>>().join("\n")
}

/// Pins that could not be read before take their place again, before those added meanwhile.
fn join_missed(pins: &mut Pins) {
    if let Some(text) = disk::missed(&pins_path()) {
        let new = std::mem::replace(pins, pins_from(&text));
        if new != Pins::default() {
            pins.take_in(new);
            disk::write(&pins_path(), &pins_text(pins));
        }
    }
}

fn save_pins(pins: &mut Pins) {
    join_missed(pins);
    disk::write(&pins_path(), &pins_text(pins));
}

/// On first launch the pins on the Windows taskbar are taken.
fn load_pins() -> Pins {
    match disk::read(&pins_path()) {
        // They come as soon as the file can be read.
        None => return Pins::default(),
        Some(text) if pins_path().exists() => return pins_from(&text),
        Some(_) => {}
    }
    let mut pins = vec![EXPLORER.to_string()];
    let folder = std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join("Microsoft\\Internet Explorer\\Quick Launch\\User Pinned\\TaskBar"));
    let mut links: Vec<_> = folder.and_then(|f| std::fs::read_dir(f).ok()).into_iter().flatten().flatten().collect();
    links.sort_by_key(|l| l.metadata().and_then(|m| m.created()).ok());
    for l in links {
        let target = link_target(&l.path()).and_then(|(t, plain)| if plain { Some(t) } else { keep_link(&l.path()) });
        if let Some(t) = target.filter(|t| !pins.contains(t)) {
            pins.push(t);
        }
    }
    let mut pins = Pins(pins.into_iter().map(Pin::App).collect());
    save_pins(&mut pins);
    pins
}

/// Target to pin for a dropped path. A shortcut is resolved to its program so its open windows show under it.
fn pinnable(path: &str) -> Option<String> {
    let file = Path::new(path);
    match file.extension().map(|e| e.to_string_lossy().to_lowercase()).as_deref() {
        Some("lnk") => link_target(file).filter(|(_, plain)| *plain).map(|t| t.0).or_else(|| keep_link(file)),
        Some("url") => keep_link(file),
        _ => (!path.is_empty()).then(|| path.to_string()),
    }
}

fn links_dir() -> PathBuf {
    crate::log::dir().join("kisayollar")
}

/// Stores a copy of a shortcut that cannot be resolved to its program: the pin works even if the one on the
/// desktop is deleted.
fn keep_link(path: &Path) -> Option<String> {
    let body = std::fs::read(path).ok()?;
    let (stem, ext) = (path.file_stem()?.to_string_lossy(), path.extension()?.to_string_lossy());
    let dir = links_dir();
    std::fs::create_dir_all(&dir).ok()?;
    let mut names = std::iter::once(format!("{stem}.{ext}")).chain((2..).map(|n| format!("{stem} {n}.{ext}"))).map(|n| dir.join(n));
    let to = names.find(|p| std::fs::read(p).map_or(!p.exists(), |old| old == body))?;
    if let Err(e) = std::fs::write(&to, body) {
        crate::log::line(&format!("could not store shortcut: {}: {e}", to.display()));
        return None;
    }
    Some(to.to_string_lossy().into_owned())
}

/// Deletes the stored copy of an unpinned shortcut.
fn drop_links(old: &Pins, new: &Pins) {
    for t in old.targets().iter().filter(|t| !new.has(t) && Path::new(t).parent() == Some(&links_dir())) {
        let _ = std::fs::remove_file(t);
    }
}

/// Contents of a .lnk file.
struct Link {
    exe: String,
    options: String,
    id: Option<String>,
}

impl Link {
    /// Did this shortcut open the window?
    fn opened(&self, o: &Owner) -> bool {
        let Some(id) = &o.id else { return false };
        match self.profile() {
            Some(profile) => {
                let end = id.split_once('.').map_or("", |(_, end)| end);
                let same = match profile.as_str() {
                    // A window of the default profile carries the browser's own id: "Chrome" or "Chrome.K7".
                    "UserData.Default" => !id.contains("._crx_") && !end.contains('.'),
                    p => end == p || end.ends_with(&format!(".{p}")),
                };
                same && same_program(&self.exe, &o.exe)
            }
            None => self.id.as_ref().is_some_and(|i| i.eq_ignore_ascii_case(id)),
        }
    }

    /// Without options of its own it stands for its program, whose windows go under it; not if both have an id of their
    /// own, which differ then.
    fn stands_for(&self, o: &Owner) -> bool {
        let named = self.id.as_ref().is_some_and(|i| !i.contains('\\')) && o.id.is_some();
        !named && telling(&self.options).is_empty() && same_program(&self.exe, &o.exe)
    }

    /// Browser profile, as Chromium appends it to the window id: "UserData.Profile1".
    fn profile(&self) -> Option<String> {
        let (folder, profile) = (option(&self.options, "--user-data-dir="), option(&self.options, "--profile-directory="));
        if (folder.is_none() && profile.is_none()) || self.options.contains("--app") {
            return None;
        }
        let folder = folder.unwrap_or("User Data").trim_end_matches('\\');
        let text = format!("{}.{}", folder.rsplit('\\').next()?, profile.unwrap_or("Default"));
        Some(text.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '.').collect())
    }
}

/// The value in `--name=value`, `--name="value"` or `"--name=value"`.
fn option<'a>(options: &'a str, name: &str) -> Option<&'a str> {
    let at = options.find(name)?;
    let value = &options[at + name.len()..];
    match value.strip_prefix('"') {
        Some(v) => v.split('"').next(),
        None if options[..at].ends_with('"') => value.split('"').next(),
        None => value.split_whitespace().next(),
    }
}

/// What a pin opens: a shortcut kept by us or an entry of the app list; None for those that say it themselves.
fn link_of(target: &str) -> Option<Link> {
    if Path::new(target).parent() == Some(&links_dir()) {
        return read_link(Path::new(target));
    }
    let id = target.strip_prefix(LISTED)?;
    Some(Link { exe: actions::file_of(target)?, options: listed_options(target), id: Some(id.into()) })
}

/// The file a target opens without options, to tell whether two are the same program: one pinned from its window goes by
/// its file, one from the app list by its name there.
fn program(target: &str, link: Option<&Link>) -> Option<String> {
    match link.filter(|_| target.starts_with(LISTED)) {
        Some(l) => telling(&l.options).is_empty().then(|| l.exe.clone()),
        None => Path::new(target).is_absolute().then(|| target.into()),
    }
}

fn read_link(path: &Path) -> Option<Link> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(path.as_os_str()), STGM_READ).ok()?;
        let text = |buf: &[u16]| String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0).unwrap_or(buf.len())]);
        let (mut exe, mut options) = ([0u16; 1024], [0u16; 2048]);
        let _ = link.GetPath(&mut exe, std::ptr::null_mut(), 0);
        let _ = link.GetArguments(&mut options);
        let id = link.cast::<IPropertyStore>().ok().and_then(|s| app_id(&s));
        Some(Link { exe: text(&exe), options: text(&options), id })
    }
}

/// Options that change what is opened; the browser's "where was it clicked from" mark does not count.
fn telling(options: &str) -> String {
    options.split_whitespace().filter(|o| !o.starts_with("--source-shortcut-location=")).collect::<Vec<_>>().join(" ")
}

/// Options of the entry in the app list.
fn listed_options(target: &str) -> String {
    const OPTIONS: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x436F2667_14E2_4FEB_B30A_146C53B5B674), pid: 100 };
    unsafe {
        let read = || SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(target), None)?.GetString(&OPTIONS);
        let Ok(p) = read() else { return String::new() };
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// The shortcut's program; second: the program alone stands for the shortcut. A browser shortcut with a
/// profile may carry the same id as the browser but does not stand for it.
fn link_target(path: &Path) -> Option<(String, bool)> {
    let link = read_link(path)?;
    let options = telling(&link.options);
    if let Some(t) = link.id.as_deref().and_then(in_apps_folder) {
        let plain = options.is_empty() || options == telling(&listed_options(&t));
        return Some((t, plain));
    }
    // Explorer is already listed; its shortcut sometimes shows only explorer.exe.
    (Path::new(&link.exe).is_file() && !link.exe.to_lowercase().ends_with("\\explorer.exe")).then(|| (link.exe, options.is_empty()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_find_their_pin() {
        let pins = ["C:\\Discord\\Discord.exe".to_string(), "C:\\Brave\\brave.exe".to_string()];
        let o = |target: &str, exe: &str| Owner { target: target.into(), exe: exe.into(), id: None }.under(&pins, &[]);
        assert_eq!(o("shell:AppsFolder\\Discord", "C:\\Discord\\app-1.0\\Discord.exe"), pins[0]);
        assert_eq!(o("shell:AppsFolder\\Brave", "c:\\brave\\Brave.exe"), pins[1]);
        assert_eq!(o("shell:AppsFolder\\Brave._crx_x", "C:\\Brave\\brave.exe"), "shell:AppsFolder\\Brave._crx_x");
        assert_eq!(o("D:\\Oyun\\brave.exe", "D:\\Oyun\\brave.exe"), "D:\\Oyun\\brave.exe");
    }

    /// Pinned from the start menu a program goes by its entry in the app list; its windows know only their file.
    #[test]
    fn windows_find_a_pin_from_the_app_list() {
        let pins = ["shell:AppsFolder\\{6D80}\\Notepad++\\notepad++.exe".to_string(), "shell:AppsFolder\\Some.Id".to_string(), "shell:AppsFolder\\{6D80}\\java.exe".to_string()];
        let link = |exe: &str, options: &str, pin: &String| (pin.clone(), Link { exe: exe.into(), options: options.into(), id: pin.strip_prefix(LISTED).map(String::from) });
        let links = [link("C:\\Npp\\notepad++.exe", "", &pins[0]), link("C:\\Some\\some.exe", "", &pins[1]), link("C:\\Java\\java.exe", "-jar a.jar", &pins[2])];
        let place = |exe: &str, id: Option<&str>| Owner { target: exe.into(), exe: exe.into(), id: id.map(String::from) }.under(&pins, &links);
        assert_eq!(place("c:\\npp\\Notepad++.exe", None), pins[0]);
        assert_eq!(place("C:\\Npp\\notepad++.exe", Some("Own")), pins[0]);
        assert_eq!(place("C:\\Some\\some.exe", None), pins[1]);
        // Both say who they are, and they are not the same.
        assert_eq!(place("C:\\Some\\some.exe", Some("Other")), "C:\\Some\\some.exe");
        // Another program that Java runs.
        assert_eq!(place("C:\\Java\\java.exe", None), "C:\\Java\\java.exe");
    }

    #[test]
    fn one_program_is_pinned_once() {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
        let listed = "shell:AppsFolder\\{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\cmd.exe";
        // A server may not list it.
        let Some(file) = actions::file_of(listed) else { return };
        for (one, other) in [(listed, file.as_str()), (&file, listed)] {
            let mut p = pins_from(&format!("a\n{one}"));
            change(&mut p, Cmd::Pin(other.into()));
            assert_eq!(p.0.len(), 2);
            change(&mut p, Cmd::Drop(vec![other.into()], Some("a".into())));
            assert_eq!(pins_text(&p), format!("{one}\na"));
            change(&mut p, Cmd::Unpin(other.into()));
            assert_eq!(pins_text(&p), "a");
        }
    }

    /// Discord as it is after an update: the pin kept the folder of a version that is gone.
    #[test]
    fn an_updated_program_stays_one_icon() {
        let (old, starter) = ("C:\\Discord\\phoenix-2.0.101989\\Discord.exe", "C:\\Discord\\Discord.exe");
        let now = Owner { target: "shell:AppsFolder\\com.squirrel.Discord.Discord".into(), exe: "C:\\Discord\\phoenix-2.0.102170\\Discord.exe".into(), id: None };
        let mut pins = pins_from(&format!("a\n{old}\nb"));
        assert_ne!(now.under(&pins.targets(), &[]), old);
        follow_updates(&mut pins, |t| (t == old).then(|| starter.into()));
        assert_eq!(pins_text(&pins), format!("a\n{starter}\nb"));
        let running = [(now.under(&pins.targets(), &[]), 7)];
        let all = arrange(&pins.targets(), &running, &mut Vec::new());
        assert_eq!((all.len(), &all[1]), (3, &(starter.to_string(), true, vec![7])));
        // The old one and the new one were both pinned: one stays, and an emptied folder goes.
        let mut twice = pins_from(&format!("{starter}\nk\tK\t{old}"));
        follow_updates(&mut twice, |t| (t == old).then(|| starter.to_lowercase()));
        assert_eq!(pins_text(&twice), starter);
    }

    #[test]
    fn browser_profiles_gather_their_own_windows() {
        let exe = "C:\\Chrome\\chrome.exe";
        let link = |options: &str| Link { exe: exe.into(), options: options.into(), id: Some("Chrome".into()) };
        let links = [("bir".to_string(), link("--profile-directory=\"Profile 1\"")), ("ilk".to_string(), link("--profile-directory=Default")), ("is".to_string(), link("\"--user-data-dir=D:\\Is Yeri\" \"--profile-directory=Profile 1\""))];
        let own = |id: &str, target: &str, pins: &[&str]| Owner { target: target.into(), exe: exe.into(), id: Some(id.into()) }.under(&pins.iter().map(|p| p.to_string()).collect::<Vec<_>>(), &links);
        let app = "shell:AppsFolder\\Chrome";
        assert_eq!(own("Chrome.UserData.Profile1", exe, &[app]), "bir");
        assert_eq!(own("Chrome.K7.UserData.Profile1", exe, &[]), "bir");
        assert_eq!(own("Chrome.IsYeri.Profile1", exe, &[]), "is");
        assert_eq!(own("Chrome.UserData.Profile11", exe, &[]), exe);
        assert_eq!(own("Chrome", app, &[]), "ilk");
        // If the browser itself is pinned too, the default profile stays with it.
        assert_eq!(own("Chrome", app, &[app]), app);
        assert_eq!(own("Chrome._crx_x", "shell:AppsFolder\\Chrome._crx_x", &[]), "shell:AppsFolder\\Chrome._crx_x");
    }

    #[test]
    fn folders_are_made_named_and_emptied() {
        let s = |t: &str| t.to_string();
        let mut p = pins_from("a\nb\nc\nd");
        change(&mut p, Cmd::Join(s("a"), s("c")));
        assert_eq!(pins_text(&p), format!("b\nk\t{}\tc\ta\nd", i18n::t("shell.apps.folder")));
        let first = key(&p.0[1]);
        // A second folder does not get the same name.
        change(&mut p, Cmd::Put(s("d"), None));
        let second = key(&p.0[2]);
        assert_ne!(first, second);
        change(&mut p, Cmd::Rename(second, s(" Oyun ")));
        change(&mut p, Cmd::Put(s("b"), Some(folder_key("Oyun"))));
        assert_eq!((p.0.len(), p.apps(1)), (2, &[s("d"), s("b")][..]));
        assert_eq!(pins_from(&pins_text(&p)), p);
        change(&mut p, Cmd::Order(vec![folder_key("Oyun")]));
        assert_eq!(key(&p.0[0]), folder_key("Oyun"));
        // A folder whose last app leaves goes away; its app stays on the dock.
        change(&mut p, Cmd::TakeOut(s("d")));
        change(&mut p, Cmd::TakeOut(s("b")));
        assert!(p.0[..2].iter().all(|p| matches!(p, Pin::App(_))) && p.has("d") && p.has("b"));
        change(&mut p, Cmd::Ungroup(first));
        assert_eq!(p.targets().len(), 4);
        assert!(p.0.iter().all(|p| matches!(p, Pin::App(_))));
    }

    #[test]
    fn a_folder_renamed_like_another_gets_a_number() {
        let mut p = pins_from("k\tOyun\ta\nk\tWork\tb");
        change(&mut p, Cmd::Rename(folder_key("Oyun"), "Work".into()));
        assert_eq!(pins_text(&p), "k\tWork 2\ta\nk\tWork\tb");
        // Its own name again.
        change(&mut p, Cmd::Rename(folder_key("Work 2"), " Work 2 ".into()));
        assert_eq!(pins_text(&p), "k\tWork 2\ta\nk\tWork\tb");
    }

    #[test]
    fn dropped_items_land_where_they_were_dropped() {
        let s = |t: &str| t.to_string();
        let mut p = pins_from("a\nb\nk\tK\tx");
        change(&mut p, Cmd::Drop(vec![s("c"), s("d")], Some(s("b"))));
        assert_eq!(pins_text(&p), "a\nc\nd\nb\nk\tK\tx");
        // The pinned one moves, the one in a folder stays, one with an unknown place goes to the end.
        change(&mut p, Cmd::Drop(vec![s("B"), s("x"), s("e")], Some(s("a"))));
        assert_eq!(pins_text(&p), "b\ne\na\nc\nd\nk\tK\tx");
        change(&mut p, Cmd::Drop(vec![s("b")], None));
        assert_eq!(pins_text(&p), "e\na\nc\nd\nk\tK\tx\nb");
        change(&mut p, Cmd::Drop(vec![s("a")], Some(s("a"))));
        assert_eq!(pins_text(&p), "e\na\nc\nd\nk\tK\tx\nb");
    }

    #[test]
    fn shortcuts_become_their_program_or_are_kept() {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
        let dir = std::env::temp_dir().join("winperch-test-shortcut");
        std::fs::create_dir_all(&dir).unwrap();
        // A program with no place in the app list: the test itself.
        let exe = std::env::current_exe().unwrap().to_string_lossy().into_owned();
        let make_as = |name: &str, options: &str, id: &str| unsafe {
            let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&HSTRING::from(&exe)).unwrap();
            link.SetArguments(&HSTRING::from(options)).unwrap();
            if !id.is_empty() {
                let store = link.cast::<IPropertyStore>().unwrap();
                store.SetValue(&APP_ID, &windows::Win32::System::Com::StructuredStorage::PROPVARIANT::from(id)).unwrap();
                store.Commit().unwrap();
            }
            let path = dir.join(name);
            link.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(path.as_os_str()), true).unwrap();
            path.to_string_lossy().into_owned()
        };
        let make = |name: &str, options: &str| make_as(name, options, "");
        // A profile shortcut carrying the id of an app in the list does not count as that app.
        let id = EXPLORER.rsplit('\\').next().unwrap();
        assert_eq!(pinnable(&make_as("Ayni.lnk", "--source-shortcut-location=desktop", id)).unwrap(), EXPLORER);
        let person = pinnable(&make_as("Kisi.lnk", "--profile-directory=Default", id)).unwrap();
        assert_eq!(Path::new(&person).parent(), Some(links_dir().as_path()));
        std::fs::remove_file(person).unwrap();
        assert_eq!(pinnable(&make("Sade.lnk", "")).unwrap().to_lowercase(), exe.to_lowercase());
        let with = make("Profil.lnk", "--profil 2");
        let kept = pinnable(&with).unwrap();
        assert_eq!(Path::new(&kept).parent(), Some(links_dir().as_path()));
        // The same one is not stored twice; another shortcut with the same name does not overwrite it.
        assert_eq!(pinnable(&with).unwrap(), kept);
        let other = pinnable(&make("Profil.lnk", "--profil 3")).unwrap();
        assert_ne!(other, kept);
        let url = dir.join("Oyun.url");
        std::fs::write(&url, "[InternetShortcut]\r\nURL=steam://rungameid/1\r\n").unwrap();
        let game = pinnable(&url.to_string_lossy()).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(shell_name(&game).unwrap().trim_end_matches(".url"), "Oyun");
        let all = Pins([&kept, &other, &game].map(|t| Pin::App(t.clone())).to_vec());
        drop_links(&all, &Pins(vec![Pin::App(kept.clone())]));
        assert!(Path::new(&kept).exists() && !Path::new(&other).exists() && !Path::new(&game).exists());
        drop_links(&all, &Pins::default());
        assert!(!Path::new(&kept).exists());
    }

    #[test]
    fn a_folder_gathers_the_windows_of_its_apps() {
        let app = |t: &str, w: &[isize], pinned| App { target: t.into(), windows: w.to_vec(), pinned, ..App::default() };
        let pins = pins_from("a\nk\tK\tb\tc");
        let all = nest(&pins, vec![app("a", &[1], true), app("b", &[2], true), app("c", &[3, 4], true), app("x", &[5], false)]);
        assert_eq!(all.iter().map(|a| a.target.as_str()).collect::<Vec<_>>(), ["a", "klasor:K", "x"]);
        assert_eq!((all[1].windows.clone(), all[1].each().len(), all[0].each().len()), (vec![2, 3, 4], 2, 1));
        assert!(all[1].same(&all[1].clone()) && !all[1].same(&all[0]));
    }

    #[test]
    fn pins_first_and_running_apps_keep_their_place() {
        let s = |t: &str| t.to_string();
        let pins = [s("gezgin"), s("brave")];
        let mut order = Vec::new();
        let short = |v: Vec<(String, bool, Vec<isize>)>| v.into_iter().map(|(t, p, w)| format!("{t}{}{w:?}", if p { "*" } else { "" })).collect::<Vec<_>>();
        let a = arrange(&pins, &[(s("not"), 1), (s("brave"), 2), (s("oyun"), 3)], &mut order);
        assert_eq!(short(a), ["gezgin*[]", "brave*[2]", "not[1]", "oyun[3]"]);
        // A window coming forward does not change the order, a closed one drops out, a second window joins
        // the group.
        let a = arrange(&pins, &[(s("oyun"), 3), (s("brave"), 5), (s("brave"), 2), (s("not"), 1)], &mut order);
        assert_eq!(short(a), ["gezgin*[]", "brave*[5, 2]", "not[1]", "oyun[3]"]);
        assert_eq!(short(arrange(&[], &[(s("oyun"), 3)], &mut order)), ["oyun[3]"]);
    }
}

#[cfg(test)]
mod look_around {
    use super::*;
    use windows::Win32::Foundation::RECT;

    /// Writes what is seen on this computer: `cargo test look_around -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the real desktop"]
    fn print() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) }.unwrap();
        let mut pins = load_pins();
        follow_updates(&mut pins, versions::moved_to);
        println!("sabitler {pins:?}");
        let probe = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, windows::core::w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None) }.unwrap();
        for (o, h) in running(&mut HashMap::new()) {
            let size = unsafe { windows::Win32::Graphics::Dwm::DwmRegisterThumbnail(probe, HWND(h as _)).and_then(|t| windows::Win32::Graphics::Dwm::DwmQueryThumbnailSourceSize(t)) };
            println!("onizleme {h:x} {:?}", size.map(|s| (s.cx, s.cy)));
            println!("pencere {h:x} {} <- {} simge={}", o.under(&pins.targets(), &[]), o.exe, shell_icon(&o.target).is_some());
        }
        unsafe {
            for h in crate::window::stack() {
                let mut r = RECT::default();
                let _ = GetWindowRect(h, &mut r);
                if IsWindowVisible(h).as_bool() && r.right - r.left >= 2500 && r.bottom - r.top >= 1390 {
                    let mut class = [0u16; 64];
                    let n = GetClassNameW(h, &mut class) as usize;
                    let mut cloaked = 0u32;
                    let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
                    println!("buyuk {} {:?} ex={:x} gizli={cloaked} {:?}", String::from_utf16_lossy(&class[..n]), (r.left, r.top, r.right, r.bottom), GetWindowLongW(h, GWL_EXSTYLE), owner(h, { let mut p = 0; GetWindowThreadProcessId(h, Some(&mut p)); p }).map(|o| o.exe));
                }
            }
        }
    }
}
