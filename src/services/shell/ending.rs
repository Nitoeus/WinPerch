//! Ending an app that no longer answers, as "End task" on the Windows taskbar does.

use crate::apps::class_of;
use crate::log;
use windows::Win32::Foundation::{CloseHandle, HWND};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetWindowThreadProcessId};
use windows::core::PWSTR;

/// Processes of these windows that may be ended: not Explorer, which is also the desktop, not ourselves, and
/// not those running as administrator.
pub fn processes(windows: &[isize]) -> Vec<u32> {
    let mut all: Vec<u32> = windows.iter().filter_map(|h| process_of(HWND(*h as _))).collect();
    all.sort_unstable();
    all.dedup();
    all.retain(|pid| *pid != std::process::id() && may_end(*pid));
    all
}

/// Ends them at once; what is not saved is lost.
pub fn end(all: &[u32]) {
    for pid in all {
        unsafe {
            let done = OpenProcess(PROCESS_TERMINATE, false, *pid).and_then(|p| {
                let done = TerminateProcess(p, 1);
                let _ = CloseHandle(p);
                done
            });
            if let Err(e) = done {
                log::line(&format!("could not end process {pid}: {e}"));
            }
        }
    }
}

fn owner(h: HWND) -> Option<u32> {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

/// The frame around a Store app belongs to a process all of them share: the app is the window inside it.
fn process_of(h: HWND) -> Option<u32> {
    let frame = owner(h)?;
    if class_of(h) != "ApplicationFrameWindow" {
        return Some(frame);
    }
    let mut last = None;
    loop {
        last = unsafe { FindWindowExW(Some(h), last, None, None) }.ok();
        let app = owner(last?).filter(|pid| *pid != frame);
        if app.is_some() {
            return app;
        }
    }
}

fn may_end(pid: u32) -> bool {
    unsafe {
        let Ok(p) = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return false };
        let (mut buf, mut len) = ([0u16; 1024], 1024);
        let got = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(p);
        got.is_ok() && !String::from_utf16_lossy(&buf[..len as usize]).to_lowercase().ends_with("\\explorer.exe")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn we_do_not_end_ourselves_or_what_is_gone() {
        assert!(!may_end(0));
        assert!(may_end(std::process::id()));
        assert!(processes(&[0]).is_empty());
    }

    #[test]
    fn a_process_ends() {
        let mut child = std::process::Command::new("ping.exe").args(["-n", "30", "127.0.0.1"]).stdout(std::process::Stdio::null()).spawn().unwrap();
        assert!(may_end(child.id()));
        end(&[child.id()]);
        assert_eq!(child.wait().unwrap().code(), Some(1));
    }
}
