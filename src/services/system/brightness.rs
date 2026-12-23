//! Brightness: the driver (\\.\LCD) on a laptop panel, DDC/CI on an external screen. DDC is slow; it runs on
//! its own thread and writes only the last value while dragging.

use crate::service::{News, Outbox, spawn};
use std::ffi::c_void;
use std::sync::mpsc::Receiver;
use windows::Win32::Devices::Display::*;
use windows::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, POINT};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::core::{Result, w};

const QUERY_SUPPORTED: u32 = 0x230494;
const QUERY: u32 = 0x230498;
const SET: u32 = 0x23049C;
const ON_BOTH_POWER_SOURCES: u8 = 3;

pub enum Cmd {
    Set(f32),
    /// A screen was plugged in/removed.
    Find,
}

pub fn start(out: Outbox, rx: Receiver<Cmd>) {
    spawn("brightness", move || {
        let mut screen = Screen::find();
        out.send(News::Brightness(screen.as_ref().map(|s| s.1)));
        while let Ok(first) = rx.recv() {
            let mut want = None;
            for cmd in std::iter::once(first).chain(rx.try_iter()) {
                match cmd {
                    Cmd::Set(v) => want = Some(v.clamp(0.0, 1.0)),
                    Cmd::Find => {
                        drop(screen.take());
                        screen = Screen::find();
                        out.send(News::Brightness(screen.as_ref().map(|s| s.1)));
                    }
                }
            }
            if let (Some(v), Some(s)) = (want, &screen) {
                s.0.set(v);
            }
        }
        Ok(())
    });
}

struct Screen(Kind, f32);

enum Kind {
    Panel { file: HANDLE, levels: Vec<u8> },
    Ddc { monitor: HANDLE, min: u32, max: u32 },
}

impl Screen {
    fn find() -> Option<Self> {
        unsafe { panel().ok().flatten().or_else(|| ddc().ok().flatten()) }
    }
}

impl Kind {
    fn set(&self, v: f32) {
        unsafe {
            match self {
                Kind::Panel { file, levels } => {
                    let level = levels[(v * (levels.len() - 1) as f32).round() as usize];
                    let data = [ON_BOTH_POWER_SOURCES, level, level];
                    let _ = DeviceIoControl(*file, SET, Some(data.as_ptr() as *const c_void), 3, None, 0, None, None);
                }
                Kind::Ddc { monitor, min, max } => {
                    SetMonitorBrightness(*monitor, min + ((max - min) as f32 * v).round() as u32);
                }
            }
        }
    }
}

impl Drop for Kind {
    fn drop(&mut self) {
        unsafe {
            let _ = match self {
                Kind::Panel { file, .. } => CloseHandle(*file),
                Kind::Ddc { monitor, .. } => DestroyPhysicalMonitor(*monitor),
            };
        }
    }
}

unsafe fn panel() -> Result<Option<Screen>> {
    unsafe {
        let file = CreateFileW(w!("\\\\.\\LCD"), GENERIC_READ.0, FILE_SHARE_READ | FILE_SHARE_WRITE, None, OPEN_EXISTING, FILE_FLAGS_AND_ATTRIBUTES(0), None)?;
        let mut kind = Kind::Panel { file, levels: Vec::new() };
        let (mut buf, mut got) = ([0u8; 256], 0);
        DeviceIoControl(file, QUERY_SUPPORTED, None, 0, Some(buf.as_mut_ptr() as _), 256, Some(&mut got), None)?;
        let supported = buf[..got as usize].to_vec();
        let mut now = [0u8; 3];
        DeviceIoControl(file, QUERY, None, 0, Some(now.as_mut_ptr() as _), 3, Some(&mut got), None)?;
        if supported.len() < 2 {
            return Ok(None);
        }
        let level = if now[0] == 1 { now[1] } else { now[2] };
        let at = supported.iter().position(|l| *l >= level).unwrap_or(supported.len() - 1) as f32 / (supported.len() - 1) as f32;
        if let Kind::Panel { levels, .. } = &mut kind {
            *levels = supported;
        }
        Ok(Some(Screen(kind, at)))
    }
}

unsafe fn ddc() -> Result<Option<Screen>> {
    unsafe {
        let monitor = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
        let mut n = 0;
        GetNumberOfPhysicalMonitorsFromHMONITOR(monitor, &mut n)?;
        let mut all = vec![PHYSICAL_MONITOR::default(); n as usize];
        GetPhysicalMonitorsFromHMONITOR(monitor, &mut all)?;
        let mut found = None;
        for m in &all {
            let h = m.hPhysicalMonitor;
            let (mut min, mut now, mut max) = (0, 0, 0);
            if found.is_none() && GetMonitorBrightness(h, &mut min, &mut now, &mut max) != 0 && max > min {
                found = Some(Screen(Kind::Ddc { monitor: h, min, max }, now.saturating_sub(min) as f32 / (max - min) as f32));
            } else {
                let _ = DestroyPhysicalMonitor(h);
            }
        }
        Ok(found)
    }
}
