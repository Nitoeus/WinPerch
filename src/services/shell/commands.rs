//! Commands typed into the search, as in Windows' Run box: "services.msc", "ping 1.1.1.1", "%appdata%",
//! "shell:startup".

use crate::{reg, search};
use std::path::{Path, PathBuf};
use windows::core::{HSTRING, PCWSTR};

/// Kinds of files that are run by their name alone, in the order they are looked for.
const KINDS: [&str; 5] = ["exe", "msc", "cpl", "bat", "cmd"];
/// Between the file and its options in a target; cannot be in either.
const SPLIT: char = '\t';

#[derive(PartialEq, Debug)]
pub struct Command {
    pub file: String,
    pub options: String,
}

impl Command {
    pub fn target(&self) -> String {
        format!("{}{SPLIT}{}", self.file, self.options)
    }
}

/// File and options of a target; no options at all if it is not a command.
pub fn parts(target: &str) -> (&str, Option<&str>) {
    target.split_once(SPLIT).map_or((target, None), |(file, options)| (file, Some(options)))
}

/// What the text would run; None if there is no such program, file or place.
pub fn read(text: &str) -> Option<Command> {
    let text = text.trim();
    // A path may have spaces in it without quotes.
    let whole = expand(text);
    if is_there(&whole) || is_place(&whole) {
        return Some(Command { file: whole, options: String::new() });
    }
    let (head, options) = split(text)?;
    let head = expand(head);
    let file = if is_there(&head) { head } else { look_up(&head)? };
    Some(Command { file, options: expand(options) })
}

fn split(text: &str) -> Option<(&str, &str)> {
    let (head, options) = match text.strip_prefix('"') {
        Some(rest) => rest.split_once('"')?,
        None => text.split_once(' ').unwrap_or((text, "")),
    };
    Some((head, options.trim_start()))
}

/// Fills in `%name%`; an unknown one stays as it is.
fn expand(text: &str) -> String {
    let mut done = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once('%') {
        done.push_str(before);
        let value = after.split_once('%').filter(|(name, _)| !name.is_empty() && !name.contains('=')).and_then(|(name, tail)| Some((std::env::var(name).ok()?, tail)));
        rest = match value {
            Some((value, tail)) => {
                done.push_str(&value);
                tail
            }
            None => {
                done.push('%');
                after
            }
        };
    }
    done + rest
}

/// Paths on the network are left out: one that does not answer would hold the search up.
fn is_local(path: &Path) -> bool {
    path.is_absolute() && !path.as_os_str().to_string_lossy().starts_with("\\\\")
}

fn is_there(path: &str) -> bool {
    is_local(Path::new(path)) && Path::new(path).exists()
}

/// "shell:startup" and the like.
fn is_place(text: &str) -> bool {
    text.get(..6).is_some_and(|s| s.eq_ignore_ascii_case("shell:")) && text.len() > 6 && search::shell_name(text).is_some()
}

/// Finds a program by its name, in the folders of PATH and among those registered with Windows.
fn look_up(name: &str) -> Option<String> {
    let plain = name.len() > 1 && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c)) && name.chars().any(|c| c.is_ascii_alphabetic());
    if !plain {
        return None;
    }
    let whole = name.rsplit_once('.').is_some_and(|(_, end)| KINDS.contains(&end.to_ascii_lowercase().as_str()));
    let names: Vec<String> = if whole { vec![name.into()] } else { KINDS.iter().map(|k| format!("{name}.{k}")).collect() };
    let dirs: Vec<PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).filter(|d| is_local(d)).collect()).unwrap_or_default();
    let in_path = |n: &String| dirs.iter().map(|d| d.join(n)).find(|p| is_file(p)).map(|p| p.to_string_lossy().into_owned());
    names.iter().find_map(in_path).or_else(|| names.iter().find_map(|n| registered(n)))
}

/// Store apps leave links here that cannot be followed ("wt.exe"): they are not looked into.
fn is_file(path: &Path) -> bool {
    path.symlink_metadata().is_ok_and(|m| !m.is_dir())
}

fn registered(name: &str) -> Option<String> {
    let key = HSTRING::from(format!("Software\\Microsoft\\Windows\\CurrentVersion\\App Paths\\{name}"));
    let path = reg::text(&key, PCWSTR::null()).or_else(|| reg::machine_text(&key, PCWSTR::null()))?;
    let path = path.trim_matches('"');
    is_there(path).then(|| path.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(text: &str) -> Option<String> {
        read(text).map(|c| c.file.rsplit('\\').next().unwrap_or_default().to_lowercase())
    }

    #[test]
    fn programs_are_found_by_name() {
        assert_eq!(file("ipconfig").as_deref(), Some("ipconfig.exe"));
        assert_eq!(file(" services.msc ").as_deref(), Some("services.msc"));
        let ping = read("ping 1.1.1.1  -n 2").unwrap();
        assert!(ping.file.to_lowercase().ends_with("\\ping.exe") && ping.options == "1.1.1.1  -n 2");
        assert_eq!(parts(&ping.target()), (ping.file.as_str(), Some("1.1.1.1  -n 2")));
        assert_eq!(parts("C:\\a.exe"), ("C:\\a.exe", None));
    }

    #[test]
    fn plain_words_sums_and_files_are_not_commands() {
        for text in ["", "a", "müzik", "12*3", "12", "no-such-program-here", "\"open quote", "rapor.txt", "%nosuchname%", "\\\\server\\share", "..\\cmd", "shell:"] {
            assert_eq!(read(text), None, "{text}");
        }
    }

    #[test]
    fn folders_and_names_between_percents_are_opened() {
        let windows = crate::sys::windows_dir();
        assert_eq!(read("%SystemRoot%").unwrap().file, windows);
        let quoted = read("\"%SystemRoot%\\System32\\cmd.exe\" /k ver").unwrap();
        assert_eq!((quoted.file, quoted.options.as_str()), (format!("{windows}\\System32\\cmd.exe"), "/k ver"));
        assert_eq!(expand("50% of %nosuchname% %%"), "50% of %nosuchname% %%");
    }
}
