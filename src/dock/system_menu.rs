//! Right click on the Start button: the menu Windows opens there and with Win+X, in the same order, plus the
//! Control Panel.

use super::start::power;
use super::*;
use crate::commands;

/// (icon, text key, target)
type Link = (char, &'static str, &'static str);

const SYSTEM: [Link; 8] = [
    ('\u{E71D}', "dock.system.installed_apps", "ms-settings:appsfeatures"),
    ('\u{E945}', "dock.system.power_options", "ms-settings:powersleep"),
    ('\u{E9F9}', "dock.system.event_viewer", "eventvwr.msc"),
    ('\u{E770}', "dock.system.system", "ms-settings:about"),
    ('\u{E772}', "dock.system.device_manager", "devmgmt.msc"),
    ('\u{E968}', "dock.system.network_connections", "ms-settings:network-status"),
    ('\u{EDA2}', "dock.system.disk_management", "diskmgmt.msc"),
    ('\u{E977}', "dock.system.computer_management", "compmgmt.msc"),
];

const DAILY: [Link; 5] = [
    (TASKS_ICON, "perch.pages.stats.task_manager", TASKS),
    ('\u{E713}', "dock.start.place.windows_settings", "ms-settings:"),
    ('\u{E90F}', "dock.system.control_panel", "control.exe"),
    ('\u{EC50}', "dock.system.file_explorer", "explorer.exe"),
    ('\u{E751}', "dock.system.run", "shell:::{2559a1f3-21d7-11d4-bdaf-00c04f60b9f0}"),
];

/// (icon, text key, what `power::now` does)
const LEAVE: [(char, &str, usize); 4] = [
    ('\u{F3B1}', "dock.system.sign_out", power::SIGN_OUT),
    ('\u{E708}', "dock.start.power.sleep", power::SLEEP),
    ('\u{E7E8}', "dock.start.power.shut_down", power::SHUT_DOWN),
    ('\u{E777}', "dock.start.power.restart", power::RESTART),
];

pub(super) const TASKS_ICON: char = '\u{E9D9}';
pub(super) const TASKS: &str = "taskmgr.exe";

const SHELL: usize = 1;
const SHELL_ADMIN: usize = 2;
const DESKTOP: usize = 3;
const LINKS: usize = 10;
const POWERS: usize = 50;

impl Dock {
    pub(super) fn system_menu(&mut self) {
        // Windows 10 and some editions of 11 come without the Terminal.
        let (name, file) = if commands::read("wt.exe").is_some() { ("Terminal", "wt.exe") } else { ("Windows PowerShell", "powershell.exe") };
        let picked = popup::ask(self.hwnd, rows(name), self.above(Some(Item::Start)));
        self.set_hover(None, None);
        match picked {
            0 => {}
            SHELL | SHELL_ADMIN => {
                unsafe {
                    let _ = AllowSetForegroundWindow(ASFW_ANY);
                }
                sys::run(file.into(), String::new(), picked == SHELL_ADMIN);
            }
            DESKTOP => desktop::show(),
            n if n >= POWERS => {
                if let Some((_, _, what)) = LEAVE.get(n - POWERS) {
                    power::now(*what);
                }
            }
            n => {
                if let Some((_, _, target)) = SYSTEM.iter().chain(&DAILY).nth(n - LINKS) {
                    open(target);
                }
            }
        }
    }
}

/// `shell`: name of the terminal.
fn rows(shell: &str) -> Vec<Row> {
    let link = |(n, (icon, key, _)): (usize, &Link)| Row::new(LINKS + n, *icon, i18n::t(key));
    let mut all: Vec<Row> = SYSTEM.iter().enumerate().map(link).collect();
    all.push(Row::new(SHELL, '\u{E756}', shell));
    all.push(Row::new(SHELL_ADMIN, '\u{E7EF}', &i18n::tf("dock.system.as_administrator", &[("name", &shell)])));
    all.push(Row::line());
    all.extend(DAILY.iter().enumerate().map(|(n, l)| link((SYSTEM.len() + n, l))));
    all.push(Row::line());
    let leave = LEAVE.iter().enumerate().map(|(n, (icon, key, _))| Row::new(POWERS + n, *icon, i18n::t(key))).collect();
    all.push(Row::more('\u{E7E8}', i18n::t("dock.system.shut_down_or_sign_out"), leave));
    all.push(Row::new(DESKTOP, '\u{E7F4}', i18n::t("dock.system.desktop")));
    all
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_row_has_its_text() {
        let keys = SYSTEM.iter().chain(&DAILY).map(|l| l.1).chain(LEAVE.iter().map(|l| l.1));
        for key in keys {
            assert_ne!(i18n::t(key), key);
        }
        assert!(LINKS + SYSTEM.len() + DAILY.len() <= POWERS);
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn screens() {
        popup::snapshot("menu-system", rows("Terminal"), 9);
    }
}
