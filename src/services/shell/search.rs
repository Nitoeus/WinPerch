//! Searching apps, files and Windows settings. The index is kept in memory.

use crate::image::{self, Pixels};
use crate::service::{News, Outbox, spawn_single};
use crate::own::{self, Own};
use crate::recent;
use crate::typo;
use crate::units;
use crate::{actions, aliases, calc, commands, rates};
use crate::i18n;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::SIZE;
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, Interface, Result, w};

pub const MAX_HITS: usize = 6;
/// With fewer exact finds than this, names that differ by a typing mistake are looked at too.
const FEW: usize = 3;
const MAX_FILES: usize = 40_000;
const MAX_DEPTH: usize = 7;
const STALE: Duration = Duration::from_secs(300);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    App,
    Setting,
    File,
    /// Result of a sum; its target is the text to copy.
    Answer,
    /// Program run by its file name, with its options; its target is that of `commands::Command`.
    Command,
}

impl Kind {
    pub fn glyph(self) -> char {
        match self {
            Kind::App => '\u{ECAA}',
            Kind::Setting => '\u{E713}',
            Kind::File => '\u{E7C3}',
            Kind::Answer => '\u{E8EF}',
            Kind::Command => '\u{E756}',
        }
    }
}

#[derive(Clone)]
pub struct Hit {
    pub name: String,
    pub detail: String,
    /// Target ShellExecute opens.
    pub target: String,
    pub kind: Kind,
    pub icon: Option<Arc<Pixels>>,
}

impl Hit {
    /// Shown while there is no icon.
    pub fn glyph(&self) -> char {
        if self.kind == Kind::File && is_package(&self.target) { '\u{E7B8}' } else { self.kind.glyph() }
    }
}

/// Contents of the start menu.
#[derive(Clone, Default)]
pub struct Catalog {
    /// All programs, alphabetical.
    pub apps: Vec<Hit>,
    /// Targets of frequently used ones.
    pub used: Vec<String>,
    /// Recently added: index in `apps` and time.
    pub fresh: Vec<(usize, i64)>,
    pub files: Vec<Hit>,
}

struct Entry {
    name: String,
    key: String,
    /// Folded names it is also typed as: see `aliases`.
    also: Vec<String>,
    target: String,
    kind: Kind,
}

pub enum Cmd {
    Query(u64, String, Outbox),
    /// Contents of the start menu. Icons of the named ones come first, at the requested pixel size.
    Browse(u64, Vec<String>, i32, Outbox),
    /// Search opened: refresh the index if stale.
    Warm,
    Used(String),
}

/// The perch and dock share one index. It is built on the first search; until then it holds no memory.
pub fn send(cmd: Cmd) {
    static SERVICE: OnceLock<Sender<Cmd>> = OnceLock::new();
    let tx = SERVICE.get_or_init(|| {
        let (tx, rx) = channel();
        spawn_single("search", move || run(&rx));
        tx
    });
    let _ = tx.send(cmd);
}

fn run(rx: &Receiver<Cmd>) -> Result<()> {
    let mut entries = index()?;
    let mut built = Instant::now();
    let mut used = load_used();
    let mut added = None;
    let mut icons: Icons = HashMap::new();
    let mut pixels = 48;
    while let Ok(first) = rx.recv() {
        let mut query = None;
        let mut warm = false;
        for cmd in std::iter::once(first).chain(rx.try_iter()) {
            match cmd {
                Cmd::Query(id, text, out) => query = Some(Ask::Find(id, text, out)),
                Cmd::Browse(id, wanted, size, out) => {
                    if std::mem::replace(&mut pixels, size) != size {
                        icons.clear();
                    }
                    query = Some(Ask::All(id, wanted, out));
                }
                Cmd::Warm => warm = built.elapsed() > STALE,
                Cmd::Used(target) => {
                    *used.entry(target).or_insert(0) += 1;
                    save_used(&used);
                }
            }
        }
        if icons.len() > 600 {
            icons.clear();
        }
        match &query {
            Some(Ask::Find(id, text, out)) => {
                let marks = crate::sys::number_marks();
                let mut hits = with_answer(text, marks, with_command(text, &entries, find(&entries, &used, text)));
                if units::read(text, marks).is_some_and(|a| a.from.kind == units::Kind::Money) {
                    let (id, text, out) = (*id, text.clone(), out.clone());
                    // Looked for again once they are here.
                    rates::refresh(move || send(Cmd::Query(id, text, out)));
                }
                draw_icons(&mut hits, 0.., &mut icons, pixels, |hits| out.send(News::Hits { query: *id, hits: hits.to_vec() }));
            }
            Some(Ask::All(id, wanted, out)) => {
                browse(&entries, &used, &mut added, *id, wanted, out, &mut icons, pixels);
                // A program just installed or removed must not wait for the index to go stale.
                let now = apps()?;
                let set = |all: &mut dyn Iterator<Item = &Entry>| all.map(|e| e.target.clone()).collect::<HashSet<_>>();
                if set(&mut now.iter()) != set(&mut entries.iter().filter(|e| e.kind == Kind::App)) {
                    entries.retain(|e| e.kind != Kind::App);
                    entries.extend(now);
                    added = None;
                    browse(&entries, &used, &mut added, *id, wanted, out, &mut icons, pixels);
                }
            }
            None => {}
        }
        if warm {
            entries = index()?;
            built = Instant::now();
            added = None;
        }
    }
    Ok(())
}

enum Ask {
    Find(u64, String, Outbox),
    All(u64, Vec<String>, Outbox),
}

type Icons = HashMap<String, Option<Arc<Pixels>>>;

/// Icons may come slowly: the list is shown first as is, then again as icons arrive.
fn draw_icons(hits: &mut [Hit], order: impl IntoIterator<Item = usize>, icons: &mut Icons, pixels: i32, show: impl Fn(&[Hit]) -> bool) {
    for h in hits.iter_mut() {
        h.icon = icons.get(&h.target).cloned().flatten();
    }
    show(hits);
    let (mut late, n) = (0, hits.len());
    for i in order.into_iter().take_while(|i| *i < n) {
        if matches!(hits[i].kind, Kind::Setting | Kind::Answer) || icons.contains_key(&hits[i].target) {
            continue;
        }
        let icon = shell_icon_at(commands::parts(&hits[i].target).0, pixels);
        icons.insert(hits[i].target.clone(), icon.clone());
        hits[i].icon = icon;
        late += 1;
        if late % 24 == 0 {
            show(hits);
        }
    }
    if late % 24 != 0 {
        show(hits);
    }
}

fn browse(entries: &[Entry], used: &HashMap<String, u32>, added: &mut Option<HashMap<String, i64>>, id: u64, wanted: &[String], out: &Outbox, icons: &mut Icons, pixels: i32) {
    let mut all: Vec<&Entry> = entries.iter().filter(|e| e.kind == Kind::App).collect();
    all.sort_by(|a, b| a.key.cmp(&b.key));
    let added = added.get_or_insert_with(|| recent::added(all.iter().map(|e| (e.name.as_str(), e.target.as_str()))));
    let apps: Vec<Hit> = all.iter().map(|e| hit(e)).collect();
    let uses = |t: &String| used.get(t).copied().unwrap_or(0);
    let mut often: Vec<String> = apps.iter().map(|h| h.target.clone()).filter(|t| uses(t) > 0).collect();
    often.sort_by_key(|t| std::cmp::Reverse(uses(t)));
    let fresh = recent::fresh(&apps, added, crate::sys::now());
    let n = apps.len();
    // Visible ones first: pins and recently added, files, then the rest.
    let mut order: Vec<usize> = (0..n).filter(|i| wanted.contains(&apps[*i].target) || often.iter().take(12).any(|t| *t == apps[*i].target)).collect();
    order.extend(fresh.iter().map(|f| f.0));
    let mut hits = apps;
    hits.extend(recent::files());
    order.extend(n..hits.len());
    order.extend(0..n);
    draw_icons(&mut hits, order, icons, pixels, |h| out.send(News::Catalog { query: id, all: Catalog { apps: h[..n].to_vec(), used: often.clone(), fresh: fresh.clone(), files: h[n..].to_vec() } }));
}

/// Also simplifies Turkish letters: typing "muzik" finds "Müzik".
pub fn fold(s: &str) -> String {
    let plain = s.chars().map(|c| match c {
        'İ' | 'I' | 'ı' => 'i',
        'ş' | 'Ş' => 's',
        'ç' | 'Ç' => 'c',
        'ğ' | 'Ğ' => 'g',
        'ö' | 'Ö' => 'o',
        'ü' | 'Ü' => 'u',
        c => c,
    });
    plain.flat_map(char::to_lowercase).collect()
}

/// How well a name matches the query; both must be `fold`ed.
fn score(name: &str, query: &str) -> Option<i32> {
    let base = if name == query {
        120
    } else if name.starts_with(query) {
        100
    } else if words(name).any(|w| w.starts_with(query)) {
        80
    } else if query.len() > 1 && words(name).filter_map(|w| w.chars().next()).collect::<String>().starts_with(query) {
        65
    } else if name.contains(query) {
        45
    } else if query.contains(' ') && query.split_whitespace().all(|q| name.contains(q)) {
        40
    } else {
        return None;
    };
    Some(base - long(name))
}

/// Long names come a little later.
fn long(name: &str) -> i32 {
    (name.chars().count() as i32 / 6).min(10)
}

fn words(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

fn find(entries: &[Entry], used: &HashMap<String, u32>, text: &str) -> Vec<Hit> {
    let query = fold(text.trim());
    let uses = |e: &Entry| used.get(&e.target).copied().unwrap_or(0).min(20) as i32;
    let kind = |e: &Entry| match e.kind {
        Kind::App => 15,
        Kind::Setting => 8,
        Kind::File | Kind::Answer | Kind::Command => 0,
    };
    let matched = |e: &Entry| score(&e.key, &query).max(aliases::score(&e.also, &query));
    let ranked = |rank: &dyn Fn(&Entry) -> Option<i32>| {
        let mut best: Vec<(i32, &Entry)> = entries.iter().filter_map(|e| Some((rank(e)?, e))).collect();
        best.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.name.len().cmp(&b.1.name.len())).then_with(|| a.1.name.cmp(&b.1.name)));
        best.truncate(MAX_HITS);
        best
    };
    if query.is_empty() {
        return ranked(&|e| Some(uses(e)).filter(|n| *n > 0)).into_iter().map(|(_, e)| hit(e)).collect();
    }
    let mut best = ranked(&|e| Some(matched(e)? + kind(e) + uses(e)));
    if best.len() < FEW {
        // Always below the exact ones, however often they are used.
        let near = ranked(&|e| match matched(e) {
            Some(_) => None,
            None => Some(kind(e) + uses(e) - long(&e.key) - 20 * typo::mistakes(&e.key, &query)? as i32),
        });
        best.extend(near);
        best.truncate(MAX_HITS);
    }
    best.into_iter().map(|(_, e)| hit(e)).collect()
}

/// If a command was typed, as in Windows' Run box, it can be run. A program already found is not listed twice.
fn with_command(text: &str, entries: &[Entry], mut hits: Vec<Hit>) -> Vec<Hit> {
    let Some(command) = commands::read(text) else { return hits };
    let stem = Path::new(&command.file).file_stem().map(|s| fold(&s.to_string_lossy())).unwrap_or_default();
    let is_it = |e: &&Entry| e.kind == Kind::App && (e.key == stem || e.also.contains(&stem));
    if command.options.is_empty() && entries.iter().filter(is_it).any(|e| hits.iter().any(|h| h.target == e.target)) {
        return hits;
    }
    let detail = format!("{} · {}", i18n::t("shell.search.command"), command.file);
    let hit = Hit { name: text.trim().into(), detail, target: command.target(), kind: Kind::Command, icon: None };
    // Many everyday words are programs too ("print", "find"): what bears that name comes first then.
    let meant = text.contains(['.', ':', '\\', '%']) || !hits.iter().any(|h| fold(&h.name).contains(&stem));
    if meant {
        hits.insert(0, hit);
        hits.truncate(MAX_HITS);
    } else {
        hits.truncate(MAX_HITS - 1);
        hits.push(hit);
    }
    hits
}

/// If a sum or a conversion was typed, its result comes before what was found.
fn with_answer(text: &str, marks: calc::Marks, mut hits: Vec<Hit>) -> Vec<Hit> {
    let sum = || calc::answer(text, marks).map(|a| (a.shown, a.sum, a.plain));
    if let Some((name, asked, target)) = sum().or_else(|| converted(text, marks)) {
        hits.insert(0, Hit { name, detail: format!("{asked} · {}", i18n::t("shell.search.pick_to_copy")), target, kind: Kind::Answer, icon: None });
        hits.truncate(MAX_HITS);
    }
    hits
}

/// Result, what was asked, and what is copied.
fn converted(text: &str, marks: calc::Marks) -> Option<(String, String, String)> {
    let a = units::read(text, marks)?;
    let rates = rates::now().filter(|_| a.from.kind == units::Kind::Money);
    let (shown, plain) = units::written(units::convert(a.amount, a.from, a.to, rates.as_deref())?, a.to, marks);
    let mut asked = format!("{} {}", units::written(a.amount, a.from, marks).0, a.from.sign);
    if let Some(r) = rates {
        asked = format!("{asked} · {}", i18n::tf("shell.search.rate_of", &[("date", &r.date)]));
    }
    Some((format!("{shown} {}", a.to.sign), asked, plain))
}

fn hit(e: &Entry) -> Hit {
    let detail = match e.kind {
        Kind::App => i18n::t("shell.search.app").into(),
        Kind::Setting => i18n::t("shell.search.windows_setting").into(),
        Kind::File => Path::new(&e.target).parent().map(|p| p.display().to_string()).unwrap_or_default(),
        // Never in the index.
        Kind::Answer | Kind::Command => String::new(),
    };
    Hit { name: e.name.clone(), detail, target: e.target.clone(), kind: e.kind, icon: None }
}

fn index() -> Result<Vec<Entry>> {
    let mut all = apps()?;
    for (turkish, english, uri) in SETTINGS {
        // Searched in both languages, shown in the system language.
        let (name, other) = if i18n::turkish() { (turkish, english) } else { (english, turkish) };
        all.push(Entry { key: fold(&format!("{name} {other}")), also: Vec::new(), name: name.to_string(), target: format!("ms-settings:{uri}"), kind: Kind::Setting });
    }
    let mut files = 0;
    for folder in [&FOLDERID_Desktop, &FOLDERID_Documents, &FOLDERID_Downloads, &FOLDERID_Pictures, &FOLDERID_Music, &FOLDERID_Videos] {
        if let Some(p) = known_folder(folder) {
            walk(&p, 0, &mut files, &mut all);
        }
    }
    Ok(all)
}

fn known_folder(id: &windows::core::GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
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

fn apps() -> Result<Vec<Entry>> {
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
                windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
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

#[cfg(test)]
pub fn app_names() -> Vec<(String, String)> {
    apps().unwrap().into_iter().map(|e| (e.name, e.target)).collect()
}

pub fn shell_name(target: &str) -> Option<String> {
    if let Some(o) = Own::of_target(target) {
        return Some(o.name().into());
    }
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
        let p = item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?;
        let s = p.to_string().ok();
        windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as _));
        s
    }
}

pub fn shell_icon(target: &str) -> Option<Arc<Pixels>> {
    shell_icon_at(target, 48)
}

/// Installer package of a store app.
pub fn is_package(target: &str) -> bool {
    Path::new(target).extension().is_some_and(|e| ["msix", "msixbundle", "appx", "appxbundle"].iter().any(|p| e.eq_ignore_ascii_case(p)))
}

/// Does a program open files like this one?
fn has_opener(target: &str) -> bool {
    let Some(e) = Path::new(target).extension() else { return false };
    let mut len = 0;
    unsafe { AssocQueryStringW(ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_PROGID, &HSTRING::from(format!(".{}", e.to_string_lossy())), None, None, &mut len) }.is_ok()
}

fn shell_icon_at(target: &str, pixels: i32) -> Option<Arc<Pixels>> {
    if let Some(o) = Own::of_target(target) {
        return o.icon(pixels as u32);
    }
    // Without App Installer Windows has only a blank page for these; our own glyph says more.
    if is_package(target) && !has_opener(target) {
        return None;
    }
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(target), None).ok()?;
        let factory: IShellItemImageFactory = item.cast().ok()?;
        image::from_shell(factory.GetImage(SIZE { cx: pixels, cy: pixels }, SIIGBF_ICONONLY).ok()?)
    }
}

fn used_path() -> PathBuf {
    crate::log::dir().join("usage.txt")
}

fn load_used() -> HashMap<String, u32> {
    let text = std::fs::read_to_string(used_path()).unwrap_or_default();
    text.lines().filter_map(|l| l.split_once('\t')).filter_map(|(n, t)| Some((t.to_string(), n.parse().ok()?))).collect()
}

fn save_used(used: &HashMap<String, u32>) {
    let text: String = used.iter().map(|(t, n)| format!("{n}\t{t}\n")).collect();
    crate::sys::write_safely(&used_path(), &text);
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

#[cfg(test)]
mod tests {
    /// Brighter than their transparency allows, edges look jagged.
    #[test]
    fn icon_edges_are_mixed_with_their_transparency() {
        for (file, size) in [("explorer.exe", 48), ("explorer.exe", 96), ("regedit.exe", 48), ("System32\\cmd.exe", 64)] {
            let p = super::shell_icon_at(&format!("C:\\Windows\\{file}"), size).unwrap();
            assert!(p.bgra.chunks_exact(4).all(|p| p[..3].iter().all(|c| *c <= p[3])), "{file} {size}");
        }
    }

    use super::*;

    /// Steam games are such shortcuts. On a thread of the other kind this is a blank page.
    #[test]
    fn web_shortcuts_have_their_own_icon() {
        let path = std::env::temp_dir().join(format!("winperch-icon-{}.url", std::process::id()));
        let program = format!("{}\\regedit.exe", crate::sys::windows_dir());
        std::fs::write(&path, format!("[InternetShortcut]\r\nURL=steam://rungameid/1\r\nIconIndex=0\r\nIconFile={program}\r\n")).unwrap();
        let (tx, rx) = channel();
        let link = path.display().to_string();
        spawn_single("test-icons", move || {
            let _ = tx.send((shell_icon(&link), shell_icon(&program)));
            Ok(())
        });
        let got = rx.recv_timeout(Duration::from_secs(20));
        std::fs::remove_file(&path).unwrap();
        let (link, program) = got.unwrap();
        let (link, program) = (link.unwrap(), program.unwrap());
        // Windows may round a shade differently; a blank page is far off.
        let far = link.bgra.iter().zip(program.bgra.iter()).map(|(a, b)| a.abs_diff(*b)).max();
        assert_eq!(link.bgra.len(), program.bgra.len());
        assert!(far.is_some_and(|d| d <= 2), "{far:?}");
    }

    #[test]
    fn packages_have_their_own_glyph() {
        let hit = |target: &str, kind| Hit { name: String::new(), detail: String::new(), target: target.into(), kind, icon: None };
        assert_eq!(hit("C:\\a\\Setup-x64.MSIX", Kind::File).glyph(), '\u{E7B8}');
        assert_eq!(hit("C:\\a\\notes.txt", Kind::File).glyph(), Kind::File.glyph());
        assert_eq!(hit("C:\\a.msix", Kind::App).glyph(), Kind::App.glyph());
    }

    fn entry(name: &str, kind: Kind) -> Entry {
        Entry { name: name.into(), key: fold(name), also: Vec::new(), target: name.into(), kind }
    }

    /// Komut İstemi as Windows lists it.
    fn prompt() -> Entry {
        let file = format!("{}\\System32\\cmd.exe", crate::sys::windows_dir());
        Entry { also: aliases::of("{1AC14E77}\\cmd.exe", Some(&file)), ..entry("Komut İstemi", Kind::App) }
    }

    #[test]
    fn programs_are_found_by_what_they_are_also_typed_as() {
        let list = [entry("cmd notları.txt", Kind::File), entry("Cmder", Kind::App), prompt()];
        for q in ["cmd", "CMD.exe", "command prompt"] {
            assert_eq!(names(&list, &HashMap::new(), q).first().map(String::as_str), Some("Komut İstemi"), "{q}");
        }
    }

    #[test]
    fn a_typed_command_can_be_run() {
        let list = [prompt(), entry("Ping sonuçları.txt", Kind::File)];
        let search = |q: &str| with_command(q, &list, find(&list, &HashMap::new(), q)).into_iter().map(|h| (h.name, h.kind)).collect::<Vec<_>>();
        let command = |q: &str| (q.to_string(), Kind::Command);
        // Already found under its own name.
        assert_eq!(search("cmd"), [("Komut İstemi".to_string(), Kind::App)]);
        assert_eq!(search("cmd /k ver")[0], command("cmd /k ver"));
        // A file of that name comes first, unless there is no doubt.
        assert_eq!(search("ping"), [("Ping sonuçları.txt".to_string(), Kind::File), command("ping")]);
        assert_eq!(search("ping.exe")[0], command("ping.exe"));
        assert!(search("olmayan").is_empty());
    }

    fn names(list: &[Entry], used: &HashMap<String, u32>, q: &str) -> Vec<String> {
        find(list, used, q).into_iter().map(|h| h.name).collect()
    }

    #[test]
    fn turkish_letters_match_plain_ones() {
        assert_eq!(fold("MÜZİK Çalar Işık"), "muzik calar isik");
        let list = [entry("Müzik Çalar", Kind::App)];
        assert_eq!(names(&list, &HashMap::new(), "muzik ca"), ["Müzik Çalar"]);
    }

    #[test]
    fn better_matches_come_first() {
        let list = [entry("notlar.txt", Kind::File), entry("OneNote", Kind::App), entry("Notepad", Kind::App), entry("Visual Studio Code", Kind::App)];
        assert_eq!(names(&list, &HashMap::new(), "not"), ["Notepad", "notlar.txt", "OneNote"]);
        assert_eq!(names(&list, &HashMap::new(), "vsc"), ["Visual Studio Code"]);
        assert!(names(&list, &HashMap::new(), "zzz").is_empty());
    }

    #[test]
    fn typing_mistakes_are_forgiven_below_exact_finds() {
        let list = [entry("Google Chrome", Kind::App), entry("Müzik Çalar", Kind::App), entry("chorme.txt", Kind::File)];
        let used = HashMap::from([("Google Chrome".to_string(), 20)]);
        assert_eq!(names(&list, &used, "chorme"), ["chorme.txt", "Google Chrome"]);
        assert_eq!(names(&list, &used, "müzki"), ["Müzik Çalar"]);
        // With enough exact finds nothing is guessed.
        let many: Vec<Entry> = ["chorme 1", "chorme 2", "chorme 3", "Chrome"].map(|n| entry(n, Kind::App)).into();
        assert_eq!(names(&many, &used, "chorme").len(), 3);
    }

    #[test]
    fn a_result_comes_first() {
        let list: Vec<Entry> = (0..9).map(|i| entry(&format!("12*3 {i}.txt"), Kind::File)).collect();
        let search = |q: &str| with_answer(q, calc::COMMA, find(&list, &HashMap::new(), q));
        let hits = search("12*3");
        assert_eq!((hits.len(), hits[0].kind, hits[0].target.as_str()), (MAX_HITS, Kind::Answer, "36"));
        assert!(search("12").iter().all(|h| h.kind == Kind::File));
        let hits = search("20 dolar kaç tl");
        assert_eq!((hits[0].name.as_str(), hits[0].target.as_str()), ("1.000,00 TL", "1000,00"));
        assert!(hits[0].detail.contains("20,00 USD") && hits[0].detail.contains("22.12.2026"));
    }

    #[test]
    fn empty_query_shows_what_was_used_most() {
        let list = [entry("A", Kind::App), entry("B", Kind::App), entry("C", Kind::App)];
        let used = HashMap::from([("B".to_string(), 1), ("C".to_string(), 5)]);
        assert_eq!(names(&list, &used, "  "), ["C", "B"]);
    }
}
