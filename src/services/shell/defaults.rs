//! Lets the user choose our programs as defaults in Windows. A program may only offer itself: the choice is made in
//! Windows' own settings.

use crate::own::Own;
use crate::{i18n, log, reg, sys};
use windows::Win32::UI::Shell::*;
use windows::core::{HSTRING, PCWSTR, PWSTR, Result};

/// What the exe is started with by the installer.
pub const OFFER: &str = "--offer-defaults";
pub const WITHDRAW: &str = "--withdraw-defaults";

const CLASSES: &str = "Software\\Classes";
const OURS: &str = "Software\\WinPerch";
const LIST: &str = "Software\\RegisteredApplications";
/// Kinds of pictures, the most common first.
const PICTURES: [&str; 9] = [".jpg", ".jpeg", ".png", ".gif", ".bmp", ".webp", ".tif", ".tiff", ".heic"];

/// Programs that can be chosen, in the order they are listed.
pub const ALL: [Own; 5] = [Own::Pictures, Own::Paint, Own::Notes, Own::Calculator, Own::Clock];

/// Name of what it opens in the registry, its icon in the exe (see build.rs) and what it opens: endings of files, or
/// links, which have no dot.
fn offer(own: Own) -> (&'static str, u32, &'static [&'static str]) {
    match own {
        Own::Pictures => ("WinPerch.Picture", 2, &PICTURES),
        Own::Paint => ("WinPerch.Drawing", 3, &PICTURES),
        // The calculator that comes with Windows, and so the key on the keyboard, opens the first.
        Own::Calculator => ("WinPerch.Calculation", 4, &["ms-calculator", "calculator"]),
        Own::Clock => ("WinPerch.Time", 5, &["ms-clock"]),
        Own::Notes => ("WinPerch.Text", 6, &[".txt", ".log", ".md"]),
        // Opens nothing, so it is not in `ALL`.
        Own::Snip => ("", 1, &[]),
    }
}

fn is_file(kind: &str) -> bool {
    kind.starts_with('.')
}

/// Name under which Windows lists it.
fn listed(own: Own) -> String {
    format!("WinPerch.{own:?}")
}

/// Everything to be written: key, name (empty: the default value) and value.
fn entries(exe: &str) -> Vec<(String, String, String)> {
    let mut all = Vec::new();
    let mut put = |key: String, name: &str, value: &str| all.push((key, name.to_string(), value.to_string()));
    for own in ALL {
        let (id, icon, kinds) = offer(own);
        let (class, abilities) = (format!("{CLASSES}\\{id}"), format!("{OURS}\\{}", listed(own)));
        let icon = format!("\"{exe}\",-{icon}");
        put(class.clone(), "", own.name());
        if !kinds.iter().all(|k| is_file(k)) {
            put(class.clone(), "URL Protocol", "");
        }
        put(format!("{class}\\DefaultIcon"), "", &icon);
        put(format!("{class}\\Application"), "ApplicationName", own.name());
        put(format!("{class}\\Application"), "ApplicationIcon", &icon);
        // Without it Windows takes them all for one program, as they share the exe.
        put(format!("{class}\\Application"), "AppUserModelID", &listed(own));
        put(format!("{class}\\shell\\open\\command"), "", &format!("\"{exe}\" {} \"%1\"", own.option()));
        put(abilities.clone(), "ApplicationName", own.name());
        put(abilities.clone(), "ApplicationDescription", own.name());
        put(abilities.clone(), "ApplicationIcon", &icon);
        for kind in kinds {
            if is_file(kind) {
                put(format!("{abilities}\\FileAssociations"), kind, id);
                put(format!("{CLASSES}\\{kind}\\OpenWithProgids"), id, "");
            } else {
                put(format!("{abilities}\\UrlAssociations"), kind, id);
            }
        }
        put(LIST.into(), &listed(own), &abilities);
    }
    all
}

/// Puts our programs on the lists of Windows. What is the default stays as it is.
pub fn register() -> Result<()> {
    let exe = std::env::current_exe().map_err(|e| windows::core::Error::new(windows::Win32::Foundation::E_FAIL, e.to_string()))?;
    let all = entries(&exe.to_string_lossy());
    let old = |(key, name, value): &(String, String, String)| reg::text(&key.into(), PCWSTR(HSTRING::from(name).as_ptr())).as_ref() == Some(value);
    if all.iter().all(old) {
        return Ok(());
    }
    for (key, name, value) in &all {
        reg::set_text(&key.into(), &name.into(), value)?;
    }
    changed();
    Ok(())
}

pub fn unregister() {
    for own in ALL {
        let (id, _, kinds) = offer(own);
        for kind in kinds.iter().filter(|k| is_file(k)) {
            reg::remove(&format!("{CLASSES}\\{kind}\\OpenWithProgids").into(), &id.into());
        }
        reg::remove(&LIST.into(), &listed(own).into());
        reg::remove_tree(&format!("{CLASSES}\\{id}").into());
    }
    reg::remove_tree(&OURS.into());
    changed();
}

/// After a move to another folder or a change of language the old entries would be wrong.
pub fn refresh() {
    if reg::text(&LIST.into(), PCWSTR(HSTRING::from(listed(ALL[0])).as_ptr())).is_some() {
        register().unwrap_or_else(|e| log::line(&format!("could not renew the entries for default apps: {e}")));
    }
}

fn changed() {
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, SHCNF_IDLIST, None, None) };
}

/// Opens the page of Windows on which this program is chosen.
pub fn choose(own: Own) -> Result<()> {
    register()?;
    sys::open(format!("ms-settings:defaultapps?registeredAppUser={}", listed(own)), false);
    Ok(())
}

fn ask(kind: &str, what: ASSOCSTR) -> Option<String> {
    let flags = if is_file(kind) { ASSOCF_NONE } else { ASSOCF_IS_PROTOCOL };
    let mut buf = [0u16; 260];
    let mut n = buf.len() as u32;
    unsafe { AssocQueryStringW(flags, what, &HSTRING::from(kind), None, Some(PWSTR(buf.as_mut_ptr())), &mut n) }.ok().ok()?;
    let text = String::from_utf16_lossy(&buf[..buf.iter().position(|c| *c == 0)?]);
    // A name that could not be looked up comes as an address inside a package.
    (!text.is_empty() && !text.starts_with('@')).then_some(text)
}

/// What opens its kinds now, in words.
pub fn now(own: Own) -> String {
    let (id, _, kinds) = offer(own);
    let ours = kinds.iter().filter(|k| ask(k, ASSOCSTR_PROGID).as_deref() == Some(id)).count();
    let other = || kinds.iter().find_map(|k| ask(k, ASSOCSTR_PROGID).filter(|p| p != id).and_then(|_| ask(k, ASSOCSTR_FRIENDLYAPPNAME)));
    words(ours, kinds.len(), other())
}

fn words(ours: usize, all: usize, other: Option<String>) -> String {
    match (ours, other) {
        (n, _) if n == all => i18n::t("shell.defaults.chosen").into(),
        (0, Some(name)) => i18n::tf("shell.defaults.now", &[("name", &name)]),
        (0, None) => i18n::t("shell.defaults.nothing").into(),
        (n, _) => i18n::tf("shell.defaults.partly", &[("n", &n), ("all", &all)]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_offer_names_its_program() {
        let all = entries("C:\\Program Files\\WinPerch\\winperch.exe");
        let value = |key: &str, name: &str| all.iter().find(|e| e.0 == key && e.1 == name).map(|e| e.2.as_str());
        assert_eq!(value("Software\\Classes\\WinPerch.Picture\\shell\\open\\command", ""), Some("\"C:\\Program Files\\WinPerch\\winperch.exe\" --pictures \"%1\""));
        assert_eq!(value("Software\\WinPerch\\WinPerch.Calculator\\UrlAssociations", "ms-calculator"), Some("WinPerch.Calculation"));
        for own in ALL {
            // The taskbar and Windows' lists must mean the same program.
            assert_eq!(listed(own), unsafe { own.class().to_string() }.unwrap());
            assert_eq!(value(LIST, &listed(own)), Some(&*format!("{OURS}\\{}", listed(own))));
        }
        // Nothing touches what opens a kind by default.
        assert!(all.iter().all(|e| !e.0.contains("UserChoice") && (!e.0.starts_with("Software\\Classes\\.") || e.0.ends_with("OpenWithProgids"))));
    }

    #[test]
    fn what_opens_it_now_is_told_in_words() {
        let name = || Some("Fotoğraflar".to_string());
        assert_eq!(words(9, 9, None), i18n::t("shell.defaults.chosen"));
        assert!(words(0, 9, name()).contains("Fotoğraflar"));
        assert!(words(2, 9, name()).contains('2'));
        assert_eq!(words(0, 1, None), i18n::t("shell.defaults.nothing"));
    }
}
