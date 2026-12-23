//! Speaker volume and microphone. Reattaches to the new device when the device changes.

use crate::mixer::{self, Mixer, Reader};
use crate::service::{News, Outbox, spawn};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender};
use std::time::Duration;
use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::core::{PCWSTR, Result, implement};

pub enum Cmd {
    Level(f32),
    Step(f32),
    Mute,
    Mic,
    /// The mixer is visible: watch app volumes and devices too.
    Watch(bool),
    AppLevel(String, f32),
    AppMute(String),
    /// Play sound through this device.
    Use(String),
    /// The volume changed from outside.
    Read,
    /// The default device changed.
    Device,
    /// The dock closed.
    Stop,
}

pub fn start(out: Outbox, tx: Sender<Cmd>, rx: Receiver<Cmd>) {
    spawn("audio", move || run(&out, &tx, &rx));
}

fn run(out: &Outbox, tx: &Sender<Cmd>, rx: &Receiver<Cmd>) -> Result<()> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let watcher: IMMNotificationClient = DeviceWatch(Mutex::new(tx.clone())).into();
        devices.RegisterEndpointNotificationCallback(&watcher)?;
        let mut speaker = Bound::new(&devices, eRender, tx);
        let mut mic = Bound::new(&devices, eCapture, tx);
        let (mut reader, mut watching, mut last) = (Reader::default(), false, Mixer::default());
        let mut changed = true;
        let result = 'run: loop {
            if watching {
                let now = reader.read(&devices);
                if now != last {
                    out.send(News::Mixer(now.clone()));
                    last = now;
                }
            }
            if changed {
                if let Some(s) = &speaker {
                    if let (Ok(level), Ok(muted)) = (s.volume.GetMasterVolumeLevelScalar(), s.volume.GetMute()) {
                        out.send(News::Volume { level, muted: muted.as_bool() });
                    }
                }
                out.send(News::Mic(mic.as_ref().and_then(|m| m.volume.GetMute().ok()).map(|m| m.as_bool())));
            }
            changed = false;
            // App volumes change without notice; polled only while the mixer is open.
            let first = if watching { rx.recv_timeout(Duration::from_millis(700)) } else { rx.recv().map_err(|_| RecvTimeoutError::Disconnected) };
            let first = match first {
                Ok(c) => c,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => break Ok(()),
            };
            changed = true;
            for cmd in std::iter::once(first).chain(rx.try_iter()) {
                let s = speaker.as_ref().map(|s| &s.volume);
                // The device may have been unplugged at that moment; Device follows.
                match cmd {
                    Cmd::Level(v) => drop(s.map(|s| set(s, v))),
                    Cmd::Step(d) => drop(s.map(|s| set(s, s.GetMasterVolumeLevelScalar()? + d))),
                    Cmd::Mute => drop(s.map(|s| flip(s))),
                    Cmd::Mic => drop(mic.as_ref().map(|m| flip(&m.volume))),
                    Cmd::Read => {}
                    Cmd::Watch(on) => (watching, last) = (on, Mixer::default()),
                    Cmd::AppLevel(key, v) => reader.level(&key, v),
                    Cmd::AppMute(key) => reader.mute(&key),
                    Cmd::Use(id) => {
                        if let Err(e) = mixer::switch(&id, &[eConsole, eMultimedia, eCommunications]) {
                            crate::log::line(&format!("could not change sound output: {e}"));
                        }
                    }
                    Cmd::Stop => break 'run Ok(()),
                    Cmd::Device => {
                        speaker = Bound::new(&devices, eRender, tx);
                        mic = Bound::new(&devices, eCapture, tx);
                    }
                }
            }
        };
        let _ = devices.UnregisterEndpointNotificationCallback(&watcher);
        result
    }
}

unsafe fn set(v: &IAudioEndpointVolume, level: f32) -> Result<()> {
    unsafe {
        v.SetMasterVolumeLevelScalar(level.clamp(0.0, 1.0), std::ptr::null())?;
        v.SetMute(level <= 0.0, std::ptr::null())
    }
}

unsafe fn flip(v: &IAudioEndpointVolume) -> Result<()> {
    unsafe { v.SetMute(!v.GetMute()?.as_bool(), std::ptr::null()) }
}

struct Bound {
    volume: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
}

impl Bound {
    unsafe fn new(devices: &IMMDeviceEnumerator, flow: EDataFlow, tx: &Sender<Cmd>) -> Option<Self> {
        unsafe {
            let volume: IAudioEndpointVolume = devices.GetDefaultAudioEndpoint(flow, eMultimedia).ok()?.Activate(CLSCTX_ALL, None).ok()?;
            let callback: IAudioEndpointVolumeCallback = VolumeWatch(Mutex::new(tx.clone())).into();
            volume.RegisterControlChangeNotify(&callback).ok()?;
            Some(Self { volume, callback })
        }
    }
}

impl Drop for Bound {
    fn drop(&mut self) {
        unsafe {
            let _ = self.volume.UnregisterControlChangeNotify(&self.callback);
        }
    }
}

fn tell(tx: &Mutex<Sender<Cmd>>, cmd: Cmd) -> Result<()> {
    if let Ok(tx) = tx.lock() {
        let _ = tx.send(cmd);
    }
    Ok(())
}

#[implement(IAudioEndpointVolumeCallback)]
struct VolumeWatch(Mutex<Sender<Cmd>>);

impl IAudioEndpointVolumeCallback_Impl for VolumeWatch_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        tell(&self.0, Cmd::Read)
    }
}

#[implement(IMMNotificationClient)]
struct DeviceWatch(Mutex<Sender<Cmd>>);

impl IMMNotificationClient_Impl for DeviceWatch_Impl {
    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }
    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }
    fn OnDefaultDeviceChanged(&self, _: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if role == eMultimedia { tell(&self.0, Cmd::Device) } else { Ok(()) }
    }
    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}
