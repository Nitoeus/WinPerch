//! Per-app volume levels and output device choice. Runs on the `audio` thread.

use crate::image::Pixels;
use crate::search::{shell_icon, shell_name};
use crate::i18n;
use std::collections::HashMap;
use std::sync::Arc;
use windows::Win32::Foundation::{CloseHandle, PROPERTYKEY, S_OK};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance, CoTaskMemFree, STGM_READ};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName};
use windows::core::{GUID, HRESULT, HSTRING, IUnknown, Interface, PCWSTR, PWSTR, Result};

const DEVICE_NAME: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0), pid: 14 };
const FILE_DESCRIPTION: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x0cef7d53_fa64_11d1_a203_0000f81fedee), pid: 3 };
/// Key of Windows' own sounds; for apps it is the exe path.
const SYSTEM: &str = "";

#[derive(Clone, Default)]
pub struct Mixer {
    pub devices: Vec<Device>,
    pub apps: Vec<Channel>,
}

#[derive(Clone, PartialEq)]
pub struct Device {
    pub id: String,
    pub name: String,
    /// Device the sound plays on.
    pub on: bool,
}

#[derive(Clone)]
pub struct Channel {
    pub key: String,
    pub name: String,
    pub icon: Option<Arc<Pixels>>,
    pub level: f32,
    pub muted: bool,
}

impl PartialEq for Mixer {
    fn eq(&self, o: &Self) -> bool {
        let same = |a: &Channel, b: &Channel| a.key == b.key && a.muted == b.muted && (a.level - b.level).abs() < 0.001;
        self.devices == o.devices && self.apps.len() == o.apps.len() && self.apps.iter().zip(&o.apps).all(|(a, b)| same(a, b))
    }
}

/// Visible state and the Windows objects that change it.
#[derive(Default)]
pub struct Reader {
    /// An app may have several audio sessions; all are set together.
    sessions: HashMap<String, Vec<ISimpleAudioVolume>>,
    looks: HashMap<String, (String, Option<Arc<Pixels>>)>,
}

impl Reader {
    pub fn read(&mut self, all: &IMMDeviceEnumerator) -> Mixer {
        let devices = unsafe { devices(all) }.unwrap_or_default();
        self.sessions.clear();
        let mut apps = unsafe { self.channels(all) }.unwrap_or_default();
        apps.sort_by_cached_key(|c| (c.key == SYSTEM, c.name.to_lowercase(), c.key.clone()));
        Mixer { devices, apps }
    }

    unsafe fn channels(&mut self, all: &IMMDeviceEnumerator) -> Result<Vec<Channel>> {
        let mut apps: Vec<Channel> = Vec::new();
        unsafe {
            let manager: IAudioSessionManager2 = all.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)?;
            let list = manager.GetSessionEnumerator()?;
            for i in 0..list.GetCount()? {
                let Ok(session) = list.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                if session.GetState().is_ok_and(|s| s == AudioSessionStateExpired) {
                    continue;
                }
                let key = if session.IsSystemSoundsSession() == S_OK { Some(SYSTEM.to_string()) } else { session.GetProcessId().ok().and_then(|p| exe(p)) };
                let (Some(key), Ok(volume)) = (key, session.cast::<ISimpleAudioVolume>()) else { continue };
                let (Ok(level), Ok(muted)) = (volume.GetMasterVolume(), volume.GetMute()) else { continue };
                if !apps.iter().any(|a| a.key == key) {
                    let (name, icon) = self.looks.entry(key.clone()).or_insert_with(|| look(&key)).clone();
                    apps.push(Channel { key: key.clone(), name, icon, level, muted: muted.as_bool() });
                }
                self.sessions.entry(key).or_default().push(volume);
            }
        }
        Ok(apps)
    }

    /// The app may have closed meanwhile; the error does not matter.
    pub fn level(&self, key: &str, v: f32) {
        for s in self.sessions.get(key).into_iter().flatten() {
            unsafe {
                let _ = s.SetMasterVolume(v.clamp(0.0, 1.0), std::ptr::null());
                let _ = s.SetMute(false, std::ptr::null());
            }
        }
    }

    pub fn mute(&self, key: &str) {
        let Some(all) = self.sessions.get(key) else { return };
        let on = all.first().and_then(|s| unsafe { s.GetMute() }.ok()).is_some_and(|m| !m.as_bool());
        for s in all {
            unsafe {
                let _ = s.SetMute(on, std::ptr::null());
            }
        }
    }
}

unsafe fn devices(all: &IMMDeviceEnumerator) -> Result<Vec<Device>> {
    unsafe {
        let id = |d: &IMMDevice| d.GetId().map(take);
        let now = all.GetDefaultAudioEndpoint(eRender, eMultimedia).and_then(|d| id(&d)).unwrap_or_default();
        let list = all.EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)?;
        let mut found = Vec::new();
        for i in 0..list.GetCount()? {
            let Ok(d) = list.Item(i) else { continue };
            let name = d.OpenPropertyStore(STGM_READ).and_then(|s| s.GetValue(&DEVICE_NAME)).and_then(|v| PropVariantToStringAlloc(&v)).map(take);
            if let (Ok(id), Ok(name)) = (id(&d), name) {
                found.push(Device { on: id == now, id, name });
            }
        }
        Ok(found)
    }
}

/// Takes the string Windows allocated and frees its memory.
fn take(p: PWSTR) -> String {
    unsafe {
        let s = p.to_string().unwrap_or_default();
        CoTaskMemFree(Some(p.0 as _));
        s
    }
}

/// Path of a process's program.
pub fn exe(pid: u32) -> Option<String> {
    unsafe {
        let p = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut buf, mut len) = ([0u16; 1024], 1024);
        let got = QueryFullProcessImageNameW(p, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(p);
        got.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

fn look(key: &str) -> (String, Option<Arc<Pixels>>) {
    if key == SYSTEM {
        return (i18n::t("system.mixer.system_sounds").to_string(), None);
    }
    let described = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem2>(&HSTRING::from(key), None).and_then(|i| i.GetString(&FILE_DESCRIPTION)) }.map(take);
    let file = || shell_name(key).map(|n| n.trim_end_matches(".exe").to_string()).unwrap_or_default();
    (described.ok().filter(|d| !d.trim().is_empty()).unwrap_or_else(file), shell_icon(key))
}

/// Undocumented interface used by Windows sound settings: there is no other way to change the output. Only
/// `set_default_endpoint` is called; the earlier ones hold their places in the table.
#[windows_core::interface("f8679f50-850a-41cf-9c72-430f290290c8")]
unsafe trait IPolicyConfig: IUnknown {
    unsafe fn get_mix_format(&self) -> HRESULT;
    unsafe fn get_device_format(&self) -> HRESULT;
    unsafe fn reset_device_format(&self) -> HRESULT;
    unsafe fn set_device_format(&self) -> HRESULT;
    unsafe fn get_processing_period(&self) -> HRESULT;
    unsafe fn set_processing_period(&self) -> HRESULT;
    unsafe fn get_share_mode(&self) -> HRESULT;
    unsafe fn set_share_mode(&self) -> HRESULT;
    unsafe fn get_property_value(&self) -> HRESULT;
    unsafe fn set_property_value(&self) -> HRESULT;
    unsafe fn set_default_endpoint(&self, id: PCWSTR, role: ERole) -> HRESULT;
}

const POLICY: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

/// Changes the device the sound plays on.
pub fn switch(id: &str, roles: &[ERole]) -> Result<()> {
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&POLICY, None, CLSCTX_ALL)?;
        let id = HSTRING::from(id);
        roles.iter().try_for_each(|r| policy.set_default_endpoint(PCWSTR(id.as_ptr()), *r).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes this computer's mixer, changes no level: `cargo test real_mixer -- --ignored --nocapture`
    #[test]
    #[ignore = "reads the real audio devices"]
    fn real_mixer() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED) }.unwrap();
        let all: IMMDeviceEnumerator = unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) }.unwrap();
        let mut reader = Reader::default();
        let m = reader.read(&all);
        assert!(m == reader.read(&all));
        m.devices.iter().for_each(|d| println!("aygıt {} {}", d.on, d.name));
        m.apps.iter().for_each(|a| println!("ses {:.2} sessiz={} simge={} {} <- {}", a.level, a.muted, a.icon.is_some(), a.name, a.key));
        // Level and mute are tried only on this test's own silent session.
        let _mine = unsafe {
            let c: IAudioClient = all.GetDefaultAudioEndpoint(eRender, eMultimedia).unwrap().Activate(CLSCTX_ALL, None).unwrap();
            let format = c.GetMixFormat().unwrap();
            c.Initialize(AUDCLNT_SHAREMODE_SHARED, 0, 1_000_000, 0, format, None).unwrap();
            c.Start().unwrap();
            c
        };
        let key = exe(std::process::id()).unwrap();
        let mut mine = |act: &dyn Fn(&Reader)| {
            act(&reader);
            let now = reader.read(&all);
            now.apps.iter().find(|a| a.key == key).map(|a| ((a.level * 100.0).round(), a.muted))
        };
        assert!(mine(&|_| ()).is_some());
        assert_eq!(mine(&|r| r.level(&key, 0.3)), Some((30.0, false)));
        assert_eq!(mine(&|r| r.mute(&key)), Some((30.0, true)));
        assert_eq!(mine(&|r| r.level(&key, 1.0)), Some((100.0, false)));
        // Re-selecting the already selected device changes nothing; it shows the interface works.
        if let Some(d) = m.devices.iter().find(|d| d.on) {
            switch(&d.id, &[eMultimedia]).unwrap();
            assert!(reader.read(&all).devices == m.devices);
        }
        assert!(switch("yok", &[eMultimedia]).is_err());
    }
}
