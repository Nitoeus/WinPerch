//! Icons that are on the Windows taskbar but never reached us. The "re-add" call is not heard by those
//! running as administrator and by message-only windows (NVIDIA); those acting before us at sign-in (Steam)
//! also slip through. Windows keeps every icon's image and program in its settings, so they are taken from
//! there.

use crate::image::Pixels;
use crate::packed::decode_square;
use crate::reg::{self, number, text};
use crate::taskbar;
use std::collections::HashMap;
use std::sync::{Arc, Once};
use windows::Win32::Foundation::*;
use windows::Win32::Security::{GetSidSubAuthority, GetSidSubAuthorityCount, GetTokenInformation, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TokenIntegrityLevel};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::Diagnostics::ToolHelp::*;
use windows::Win32::System::Registry::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PWSTR, w};

const KEY: &str = "Control Panel\\NotifyIconSettings";
/// Icon number no program uses.
const NOBODY: u32 = 0x5EED_FACE;

/// How Windows tells icons apart: by GUID if the program gave one, otherwise by window and number.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Id {
    Guid(u128),
    Window(u32, u32),
}

/// A found icon. `callback` is 0 if it could not be learned. With a GUID `hwnd` is only one of the program's windows.
pub struct Found {
    pub guid: Option<u128>,
    pub hwnd: u32,
    pub uid: u32,
    pub callback: u32,
    pub tip: String,
    pub image: Option<Arc<Pixels>>,
    pub exe: Option<String>,
}

struct Owner {
    hwnd: HWND,
    pid: u32,
}

/// `C:\\Apps\\ChatGPT.exe`: `ChatGPT`.
fn stem(exe: &str) -> &str {
    let name = exe.rsplit('\\').next().unwrap_or("");
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// Icons not in `known`. Waits for Windows' reply; must be called on a separate thread.
pub fn search(known: &[Id]) -> Vec<Found> {
    let Some(real) = taskbar::window() else { return Vec::new() };
    find(known, real.0 as usize as u32, |id| holds(real, id))
}

/// `holds`: does the taskbar have this icon? `bar`: the taskbar's own window.
fn find(known: &[Id], bar: u32, holds: impl Fn(Id) -> bool) -> Vec<Found> {
    // A taskbar that says yes to an icon that does not exist would give one icon for every window of a program.
    if holds(Id::Window(bar, NOBODY)) {
        static TOLD: Once = Once::new();
        TOLD.call_once(|| crate::log::line("the taskbar says it has every icon; missing icons are not looked for"));
        return Vec::new();
    }
    let owners = owners();
    let mut out: Vec<Found> = Vec::new();
    for key in keys() {
        let sub = HSTRING::from(format!("{KEY}\\{key}"));
        let Some(exe) = text(&sub, w!("ExecutablePath")) else { continue };
        let guid = text(&sub, w!("IconGuid")).and_then(|g| guid_of(&g));
        let Some(uid) = number(&sub, w!("UID")).or(guid.map(|_| 0)) else { continue };
        let name = exe.rsplit('\\').next().unwrap_or("").to_lowercase();
        for o in owners.get(&name).into_iter().flatten() {
            let hwnd = o.hwnd.0 as usize as u32;
            let id = guid.map_or(Id::Window(hwnd, uid), Id::Guid);
            if known.contains(&id) || out.iter().any(|f| f.id() == id) || !holds(id) {
                continue;
            }
            out.push(Found {
                guid,
                hwnd,
                uid,
                callback: if above_us(o.pid) { open_message(o.hwnd, uid).unwrap_or(0) } else { 0 },
                // Windows keeps no text for some; the name of the program is better than nothing.
                tip: text(&sub, w!("InitialTooltip")).filter(|t| !t.is_empty()).unwrap_or_else(|| stem(&exe).into()),
                image: picture(&sub),
                exe: path_of(o.pid),
            });
        }
    }
    out
}

impl Found {
    pub fn id(&self) -> Id {
        self.guid.map_or(Id::Window(self.hwnd, self.uid), Id::Guid)
    }
}

/// `{E5768D8B-6936-4F45-B1AD-4C5FB414CB35}` as it stands in memory.
fn guid_of(text: &str) -> Option<u128> {
    let hex: String = text.trim_matches(['{', '}']).split('-').collect();
    let g = windows::core::GUID::from_u128(u128::from_str_radix(&hex, 16).ok().filter(|_| hex.len() == 32)?);
    let mut b = [0; 16];
    b[..4].copy_from_slice(&g.data1.to_le_bytes());
    b[4..6].copy_from_slice(&g.data2.to_le_bytes());
    b[6..8].copy_from_slice(&g.data3.to_le_bytes());
    b[8..].copy_from_slice(&g.data4);
    Some(u128::from_le_bytes(b))
}

/// Tells all windows of the app to add their icon again; the listener is often another window.
pub fn ask_again(hwnds: &[u32]) {
    let pid = |h: HWND| unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(h, Some(&mut pid));
        pid
    };
    let pids: Vec<u32> = hwnds.iter().map(|h| pid(HWND(*h as i32 as isize as _))).filter(|p| *p != 0).collect();
    for o in owners().values().flatten().filter(|o| pids.contains(&o.pid)) {
        unsafe {
            let _ = PostMessageW(Some(o.hwnd), crate::window::taskbar_created(), WPARAM(0), LPARAM(0));
        }
    }
}

/// Does the Windows taskbar have this icon?
fn holds(real: HWND, id: Id) -> bool {
    const WHERE: usize = 3;
    const SIZE: u32 = 2;
    // Signature, question, struct size, padding, window, number, GUID.
    let (hwnd, uid, guid) = match id {
        Id::Guid(g) => (0, 0, g),
        Id::Window(hwnd, uid) => (hwnd, uid, 0),
    };
    let part = |i: u32| (guid >> (32 * i)) as u32;
    let ask = [0x3475_3423, SIZE, 32, 0, hwnd, uid, part(0), part(1), part(2), part(3)];
    let data = COPYDATASTRUCT { dwData: WHERE, cbData: size_of_val(&ask) as u32, lpData: ask.as_ptr() as _ };
    let mut answer = 0;
    let sent = unsafe { SendMessageTimeoutW(real, WM_COPYDATA, WPARAM(hwnd as usize), LPARAM(&data as *const _ as isize), SMTO_ABORTIFHUNG, 500, Some(&mut answer)) };
    sent.0 != 0 && answer != 0
}

/// Windows by program name (lower case); excluding ours and Explorer's.
fn owners() -> HashMap<String, Vec<Owner>> {
    let mut names = HashMap::new();
    unsafe {
        if let Ok(all) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) {
            let mut p = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
            let mut more = Process32FirstW(all, &mut p).is_ok();
            while more {
                let n = p.szExeFile.iter().position(|c| *c == 0).unwrap_or(0);
                names.insert(p.th32ProcessID, String::from_utf16_lossy(&p.szExeFile[..n]).to_lowercase());
                more = Process32NextW(all, &mut p).is_ok();
            }
            let _ = CloseHandle(all);
        }
        names.remove(&GetCurrentProcessId());
    }
    let mut out: HashMap<String, Vec<Owner>> = HashMap::new();
    for parent in [None, Some(HWND_MESSAGE)] {
        let mut after = None;
        // Must not loop if the order changes.
        for _ in 0..20_000 {
            let Ok(hwnd) = (unsafe { FindWindowExW(parent, after, None, None) }) else { break };
            after = Some(hwnd);
            let mut pid = 0;
            unsafe { GetWindowThreadProcessId(hwnd, Some(&mut pid)) };
            if let Some(name) = names.get(&pid).filter(|n| *n != "explorer.exe") {
                out.entry(name.clone()).or_default().push(Owner { hwnd, pid });
            }
        }
    }
    out
}

/// Does the program run with higher privileges than us?
fn above_us(pid: u32) -> bool {
    let level = |process: HANDLE| unsafe {
        let (mut token, mut buf, mut n) = (HANDLE::default(), [0u64; 16], 0);
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let got = GetTokenInformation(token, TokenIntegrityLevel, Some(buf.as_mut_ptr() as _), size_of_val(&buf) as u32, &mut n);
        let _ = CloseHandle(token);
        got.ok()?;
        let sid = (*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL)).Label.Sid;
        Some(*GetSidSubAuthority(sid, *GetSidSubAuthorityCount(sid) as u32 - 1))
    };
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return true };
        let theirs = level(process);
        let _ = CloseHandle(process);
        // High if it cannot be read too.
        theirs.is_none_or(|t| Some(t) > level(GetCurrentProcess()))
    }
}

/// Windows lets through only allowed messages to an elevated window; the only one opened for an icon is its
/// click message. The probe is sent like the cursor passing over the icon.
fn open_message(hwnd: HWND, uid: u32) -> Option<u32> {
    only(|m| unsafe { PostMessageW(Some(hwnd), *m, WPARAM(uid as usize), LPARAM(WM_MOUSEMOVE as isize)) }.is_ok())
}

fn only(passes: impl FnMut(&u32) -> bool) -> Option<u32> {
    let mut open = (WM_USER..0xC000).filter(passes);
    let first = open.next()?;
    open.next().is_none().then_some(first)
}

pub fn path_of(pid: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let (mut buf, mut n) = ([0u16; 1024], 1024);
        let got = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut n);
        let _ = CloseHandle(process);
        got.is_ok().then(|| String::from_utf16_lossy(&buf[..n as usize]))
    }
}

fn keys() -> Vec<String> {
    let mut root = HKEY::default();
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, &HSTRING::from(KEY), None, KEY_READ, &mut root).is_err() {
            return Vec::new();
        }
        let next = |i| {
            let (mut name, mut n) = ([0u16; 256], 256);
            RegEnumKeyExW(root, i, Some(PWSTR(name.as_mut_ptr())), &mut n, None, None, None, None).is_ok().then(|| String::from_utf16_lossy(&name[..n as usize]))
        };
        let all = (0..).map_while(next).collect();
        let _ = RegCloseKey(root);
        all
    }
}

fn picture(sub: &HSTRING) -> Option<Arc<Pixels>> {
    let p = decode_square(&reg::bytes(sub, w!("IconSnapshot"))?, 32).ok()?;
    Some(Pixels::new(p.w, p.h, without_plate(p.w as usize, p.bgra.clone())))
}

/// Windows stores some images with a flat dark square (NVIDIA). If all four corners are the same and opaque,
/// that colour is removed.
fn without_plate(w: usize, mut px: Vec<u8>) -> Vec<u8> {
    let corner = |i: usize| [px[i * 4], px[i * 4 + 1], px[i * 4 + 2], px[i * 4 + 3]];
    let n = px.len() / 4;
    let back = corner(0);
    let dark = back[..3].iter().all(|c| *c < 64);
    if back[3] != 255 || !dark || [w - 1, n - w, n - 1].iter().any(|i| corner(*i) != back) {
        return px;
    }
    for p in px.chunks_exact_mut(4) {
        let far = (0..3).map(|i| p[i].abs_diff(back[i])).max().unwrap_or(0) as u32;
        let a = (far * 6).min(255);
        p.iter_mut().for_each(|c| *c = (*c as u32 * a / 255) as u8);
    }
    px
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_only_open_message_is_the_click() {
        assert_eq!(only(|m| *m == 0x8123), Some(0x8123));
        // If all of them pass, it cannot be known which it is.
        assert_eq!((only(|_| true), only(|_| false)), (None, None));
    }

    #[test]
    fn a_taskbar_that_always_says_yes_is_not_believed() {
        assert!(find(&[], 1, |_| true).is_empty());
    }

    #[test]
    fn a_guid_is_read_as_it_stands_in_memory() {
        let bytes = [0x8b, 0x8d, 0x76, 0xe5, 0x36, 0x69, 0x45, 0x4f, 0xb1, 0xad, 0x4c, 0x5f, 0xb4, 0x14, 0xcb, 0x35];
        assert_eq!(guid_of("{E5768D8B-6936-4F45-B1AD-4C5FB414CB35}"), Some(u128::from_le_bytes(bytes)));
        assert_eq!((guid_of(""), guid_of("{E5768D8B}")), (None, None));
        assert_eq!((stem("C:\\Apps 1.2\\ChatGPT.exe"), stem("a")), ("ChatGPT", "a"));
    }

    #[test]
    fn a_plain_dark_plate_is_removed() {
        let mut px = [30u8, 30, 30, 255].repeat(16);
        px[20..24].copy_from_slice(&[0, 185, 118, 255]);
        let out = without_plate(4, px.clone());
        assert_eq!((&out[..4], &out[20..24]), (&[0, 0, 0, 0][..], &[0, 185, 118, 255][..]));
        // An icon with a transparent or light corner stays as is.
        px[3] = 0;
        assert_eq!(without_plate(4, px.clone()), px);
        let white = [250u8, 250, 250, 255].repeat(16);
        assert_eq!(without_plate(4, white.clone()), white);
    }

    /// Icons Windows keeps on this computer. Only reads; sends cursor messages to elevated ones.
    #[test]
    #[ignore = "writes this computer's icons"]
    fn kept_icons() {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
        let since = std::time::Instant::now();
        let all = search(&[]);
        println!("{} simge, {} ms", all.len(), since.elapsed().as_millis());
        for f in all {
            println!("guid {} uid {} mesaj {:#x} resim {} ipucu {} program {:?}", f.guid.is_some(), f.uid, f.callback, f.image.is_some(), f.tip.len(), f.exe.and_then(|e| e.rsplit('\\').next().map(str::to_string)));
        }
    }
}
