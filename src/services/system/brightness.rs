//! Brightness: the driver (\\.\LCD) on a laptop panel, DDC/CI on an external screen. DDC is slow; it runs on
//! its own thread and writes only the last value while dragging. The perch and dock of each screen have one of these.

use crate::service::{News, Outbox, spawn};
use std::ffi::c_void;
use std::sync::mpsc::Receiver;
use std::sync::{Mutex, MutexGuard};
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, POINT};
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::{Result, w};

const QUERY_SUPPORTED: u32 = 0x230494;
const QUERY: u32 = 0x230498;
const SET: u32 = 0x23049C;
const ON_BOTH_POWER_SOURCES: u8 = 3;

pub enum Cmd {
    Set(f32),
    /// It may have been changed elsewhere: with the keys of the keyboard, the buttons of the screen or in Windows.
    Read,
    /// A screen was plugged in/removed.
    Find,
}

/// `side`: name of the screen, None for the main one.
pub fn start(out: Outbox, rx: Receiver<Cmd>, side: Option<String>) {
    spawn("brightness", move || {
        let side = side.as_deref();
        let mut screen = Screen::find(side);
        out.send(News::Brightness(screen.as_ref().and_then(Screen::now)));
        while let Ok(first) = rx.recv() {
            let (mut want, mut find, mut read) = (None, false, false);
            for cmd in std::iter::once(first).chain(rx.try_iter()) {
                match cmd {
                    Cmd::Set(v) => want = Some(v.clamp(0.0, 1.0)),
                    Cmd::Read => read = true,
                    Cmd::Find => find = true,
                }
            }
            // One that was asleep or being switched may answer by now.
            let mut now = screen.as_ref().and_then(Screen::now).filter(|_| read && !find);
            if find || read && now.is_none() {
                drop(screen.take());
                screen = Screen::find(side);
                now = screen.as_ref().and_then(Screen::now);
            }
            match (want, &screen) {
                // The user is moving it: what it was a moment ago does not matter.
                (Some(v), Some(s)) => s.set(v),
                _ if find || read => _ = out.send(News::Brightness(now)),
                _ => {}
            }
        }
        Ok(())
    });
}

enum Screen {
    Panel { file: HANDLE, levels: Vec<u8> },
    Ddc { monitor: HANDLE, min: u32, max: u32 },
}

/// A screen hears one question at a time over DDC; perch and dock must not talk to it together.
fn alone() -> MutexGuard<'static, ()> {
    static LINE: Mutex<()> = Mutex::new(());
    LINE.lock().unwrap_or_else(|e| e.into_inner())
}

impl Screen {
    fn find(side: Option<&str>) -> Option<Self> {
        let _alone = alone();
        unsafe {
            match side {
                None => panel().ok().flatten().or_else(|| ddc(MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY)).ok().flatten()),
                Some(name) => crate::sides::screens().into_iter().find(|s| s.name == name).and_then(|s| ddc(s.handle).ok().flatten()),
            }
        }
    }

    /// Present brightness, 0..1. None if the screen does not answer.
    fn now(&self) -> Option<f32> {
        let _alone = alone();
        self.read()
    }

    fn read(&self) -> Option<f32> {
        unsafe {
            match self {
                Screen::Panel { file, levels } => {
                    let (mut now, mut got) = ([0u8; 3], 0);
                    DeviceIoControl(*file, QUERY, None, 0, Some(now.as_mut_ptr() as _), 3, Some(&mut got), None).ok()?;
                    Some(part_of(levels, if now[0] == 1 { now[1] } else { now[2] }))
                }
                Screen::Ddc { monitor, .. } => range(*monitor).map(|(min, now, max)| now.saturating_sub(min) as f32 / (max - min) as f32),
            }
        }
    }

    fn set(&self, v: f32) {
        let _alone = alone();
        unsafe {
            match self {
                Screen::Panel { file, levels } => {
                    let level = levels[(v * (levels.len() - 1) as f32).round() as usize];
                    let data = [ON_BOTH_POWER_SOURCES, level, level];
                    let _ = DeviceIoControl(*file, SET, Some(data.as_ptr() as *const c_void), 3, None, 0, None, None);
                }
                Screen::Ddc { monitor, min, max } => {
                    SetMonitorBrightness(*monitor, min + ((max - min) as f32 * v).round() as u32);
                }
            }
        }
    }
}

impl Drop for Screen {
    fn drop(&mut self) {
        unsafe {
            let _ = match self {
                Screen::Panel { file, .. } => CloseHandle(*file),
                Screen::Ddc { monitor, .. } => DestroyPhysicalMonitor(*monitor),
            };
        }
    }
}

/// Where this level stands among those of the panel.
fn part_of(levels: &[u8], level: u8) -> f32 {
    let last = levels.len() - 1;
    levels.iter().position(|l| *l >= level).unwrap_or(last) as f32 / last as f32
}

/// Least, present and most brightness of a screen that can be asked.
unsafe fn range(monitor: HANDLE) -> Option<(u32, u32, u32)> {
    let (mut min, mut now, mut max) = (0, 0, 0);
    let answered = unsafe { GetMonitorBrightness(monitor, &mut min, &mut now, &mut max) } != 0;
    (answered && max > min).then_some((min, now, max))
}

unsafe fn panel() -> Result<Option<Screen>> {
    unsafe {
        let file = CreateFileW(w!("\\\\.\\LCD"), GENERIC_READ.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None)?;
        let mut screen = Screen::Panel { file, levels: Vec::new() };
        let (mut buf, mut got) = ([0u8; 256], 0);
        DeviceIoControl(file, QUERY_SUPPORTED, None, 0, Some(buf.as_mut_ptr() as _), 256, Some(&mut got), None)?;
        if let Screen::Panel { levels, .. } = &mut screen {
            *levels = buf[..got as usize].to_vec();
        }
        Ok((got > 1 && screen.read().is_some()).then_some(screen))
    }
}

unsafe fn ddc(monitor: HMONITOR) -> Result<Option<Screen>> {
    unsafe {
        let mut n = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut n)?;
        let mut all = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(monitor, &mut all)?;
        let mut found = None;
        for m in &all {
            let h = m.hPhysicalMonitor;
            match range(h).filter(|_| found.is_none()) {
                Some((min, _, max)) => found = Some(Screen::Ddc { monitor: h, min, max }),
                None => _ = DestroyPhysicalMonitor(h),
            }
        }
        Ok(found)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_level_of_the_panel_stands_at_its_place() {
        let levels: Vec<u8> = (0..=10).map(|i| i * 10).collect();
        assert_eq!((part_of(&levels, 0), part_of(&levels, 50), part_of(&levels, 100)), (0.0, 0.5, 1.0));
        // One between two steps, and one beyond the last.
        assert_eq!((part_of(&levels, 41), part_of(&levels, 255)), (0.5, 1.0));
    }
}
