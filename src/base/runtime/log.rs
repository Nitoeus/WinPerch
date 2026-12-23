//! Small log: %LOCALAPPDATA%\WinPerch\winperch.log. Starts over once it passes 256 KB.

use std::io::Write;
use std::path::PathBuf;

pub fn dir() -> PathBuf {
    base().join("WinPerch")
}

fn base() -> PathBuf {
    // Tests must not write to the user's real folder.
    if cfg!(test) {
        return std::env::temp_dir().join("winperch-test");
    }
    std::env::var_os("LOCALAPPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir)
}

pub fn line(text: &str) {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let dir = dir();
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join("winperch.log");
    let big = std::fs::metadata(&path).is_ok_and(|m| m.len() > 256 * 1024);
    let file = std::fs::OpenOptions::new().create(true).write(true).append(!big).truncate(big).open(path);
    if let Ok(mut f) = file {
        let t = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        let _ = writeln!(f, "{:04}-{:02}-{:02} {:02}:{:02}:{:02} {text}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    }
}
