//! System status: CPU usage, memory and uptime. Sampled only while the page is open.

use crate::service::{News, Outbox, spawn};
use crate::i18n;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::SystemInformation::{GetSystemInfo, GetTickCount64, GlobalMemoryStatusEx, MEMORYSTATUSEX, SYSTEM_INFO};
use windows::Win32::System::Threading::GetSystemTimes;

const TICK: Duration = Duration::from_secs(1);
const HISTORY: usize = 24;

pub enum Cmd {
    Watch(bool),
}

#[derive(Clone, Default, PartialEq, Debug)]
pub struct Snapshot {
    /// 0.0..=1.0
    pub cpu: f32,
    /// 0.0..=1.0
    pub ram_pct: f32,
    pub ram_used_gb: f32,
    pub ram_total_gb: f32,
    pub uptime_secs: u64,
    pub cores: u32,
    pub history: Vec<f32>,
}

pub fn start(out: Outbox, rx: Receiver<Cmd>) {
    spawn("system stats", move || {
        loop {
            match rx.recv() {
                Ok(Cmd::Watch(true)) => watch(&out, &rx),
                Ok(Cmd::Watch(false)) => {}
                Err(_) => return Ok(()),
            }
        }
    });
}

fn watch(out: &Outbox, rx: &Receiver<Cmd>) {
    let cores = core_count();
    let mut prev = cpu_times();
    let mut history = Vec::with_capacity(HISTORY);
    let mut first = true;
    loop {
        let now = cpu_times();
        let cpu = match (prev, now) {
            (Some(a), Some(b)) if !first => cpu_percent(a, b),
            _ => 0.0,
        };
        prev = now;
        if !first {
            if history.len() >= HISTORY {
                history.remove(0);
            }
            history.push(cpu);
        }
        first = false;
        let (ram_pct, ram_used_gb, ram_total_gb) = memory();
        let snap = Snapshot {
            cpu,
            ram_pct,
            ram_used_gb,
            ram_total_gb,
            uptime_secs: unsafe { GetTickCount64() / 1000 },
            cores,
            history: history.clone(),
        };
        if !out.send(News::Stats(snap)) {
            return;
        }
        match rx.recv_timeout(TICK) {
            Ok(Cmd::Watch(false)) | Err(RecvTimeoutError::Disconnected) => return,
            Ok(Cmd::Watch(true)) | Err(RecvTimeoutError::Timeout) => {}
        }
    }
}

fn core_count() -> u32 {
    let mut info = SYSTEM_INFO::default();
    unsafe { GetSystemInfo(&mut info) };
    info.dwNumberOfProcessors.max(1)
}

fn cpu_times() -> Option<(u64, u64, u64)> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    unsafe { GetSystemTimes(Some(&mut idle), Some(&mut kernel), Some(&mut user)).ok()? };
    let val = |t: FILETIME| ((t.dwHighDateTime as u64) << 32) | t.dwLowDateTime as u64;
    Some((val(idle), val(kernel), val(user)))
}

pub fn cpu_percent(prev: (u64, u64, u64), now: (u64, u64, u64)) -> f32 {
    let idle = now.0.saturating_sub(prev.0);
    let total = now.1.saturating_sub(prev.1).saturating_add(now.2.saturating_sub(prev.2));
    if total == 0 {
        return 0.0;
    }
    (total.saturating_sub(idle) as f32 / total as f32).clamp(0.0, 1.0)
}

fn memory() -> (f32, f32, f32) {
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    if unsafe { GlobalMemoryStatusEx(&mut m) }.is_err() {
        return (0.0, 0.0, 0.0);
    }
    let gib = 1024.0 * 1024.0 * 1024.0;
    let total = m.ullTotalPhys as f32 / gib;
    let used = m.ullTotalPhys.saturating_sub(m.ullAvailPhys) as f32 / gib;
    let pct = if total > 0.0 { (used / total).clamp(0.0, 1.0) } else { m.dwMemoryLoad as f32 / 100.0 };
    (pct, used, total)
}

pub fn format_uptime(secs: u64) -> String {
    let mins = secs / 60;
    let hours = mins / 60;
    let days = hours / 24;
    if days > 0 {
        i18n::tf("system.stats.days_hours", &[("d", &days), ("h", &(hours % 24))])
    } else if hours > 0 {
        i18n::tf("system.stats.hours_minutes", &[("h", &hours), ("m", &(mins % 60))])
    } else {
        i18n::tf("system.stats.minutes", &[("m", &mins.max(1))])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cpu_percent_computes_delta_ratio() {
        assert_eq!(cpu_percent((100, 100, 100), (100, 100, 100)), 0.0);
        assert!((cpu_percent((100, 200, 100), (150, 250, 150)) - 0.5).abs() < 0.001);
        assert!((cpu_percent((100, 200, 100), (100, 300, 100)) - 1.0).abs() < 0.001);
    }

    #[test]
    fn uptime_formatting_is_compact() {
        assert_eq!(format_uptime(30), i18n::t("system.stats.1m"));
        assert_eq!(format_uptime(3 * 3600 + 18 * 60), i18n::t("system.stats.3h_18m"));
        assert_eq!(format_uptime(2 * 86_400 + 5 * 3600), i18n::t("system.stats.2d_5h"));
    }
}
