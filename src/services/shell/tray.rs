//! Icons of background apps. Apps send their icons to the first `Shell_TrayWnd` window; while the dock is on,
//! that is ours. Every message is also forwarded to the Windows taskbar, so no icon is missing there when the
//! dock closes.

use crate::image::{Pixels, from_hicon};
use crate::service::{News, Outbox};
use crate::{held, taskbar};
use std::cell::RefCell;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use windows::Win32::Foundation::*;
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

/// Title of our window; older versions tell it apart from Windows' one by this.
const TITLE: PCWSTR = w!("WinPerch");
const BAND: PCWSTR = w!("TaskbandHWND");
const M_REFRESH: u32 = WM_APP + 1;
const M_STOP: u32 = WM_APP + 2;
/// Icons found in Windows are ready: `lp`, a boxed list.
const M_HELD: u32 = WM_APP + 3;

static HOST: AtomicIsize = AtomicIsize::new(0);
/// Reply given to apps asking where their icon is: the arrow button.
static ANCHOR: AtomicIsize = AtomicIsize::new(0);
/// The Windows taskbar got in front of us at some point.
static LOST: AtomicBool = AtomicBool::new(false);
/// Icons with nothing missing.
static KNOWN: Mutex<Vec<held::Id>> = Mutex::new(Vec::new());

#[derive(Clone, PartialEq)]
pub struct Icon {
    guid: Option<u128>,
    hwnd: u32,
    uid: u32,
    callback: u32,
    version: u32,
    hidden: bool,
    pub tip: String,
    pub image: Option<Arc<Pixels>>,
    /// If the icon was taken from Windows, its program; opened if the click message is unknown.
    exe: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Click {
    Left,
    Double,
    Right,
}

impl Icon {
    fn id(&self) -> held::Id {
        self.guid.map_or(held::Id::Window(self.hwnd, self.uid), held::Id::Guid)
    }

    /// Sound, network and battery are already on the dock.
    fn shown(&self) -> bool {
        let system = self.guid.is_some_and(|g| g as u32 >> 8 == 0x7820AE);
        !self.hidden && !system && self.image.is_some()
    }

    /// Reports the click to the app the way the Windows taskbar does.
    pub fn click(&self, click: Click, at: POINT) {
        if self.callback == 0 {
            // An open program brings its window forward when opened again.
            if let Some(exe) = self.exe.clone().filter(|_| click != Click::Double) {
                crate::sys::open(exe, false);
            }
            return;
        }
        let hwnd = window(self.hwnd);
        unsafe {
            let mut pid = 0;
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            let _ = AllowSetForegroundWindow(pid);
            for (wp, lp) in self.messages(click, at) {
                let _ = PostMessageW(Some(hwnd), self.callback, WPARAM(wp), LPARAM(lp));
            }
        }
    }

    fn messages(&self, click: Click, at: POINT) -> Vec<(usize, isize)> {
        const SELECT: u32 = WM_USER;
        let all: &[u32] = match click {
            Click::Left => &[WM_LBUTTONDOWN, WM_LBUTTONUP, SELECT],
            Click::Double => &[WM_LBUTTONDBLCLK, WM_LBUTTONUP],
            Click::Right => &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
        };
        // Icons of the old version only know mouse messages.
        let known = all.iter().filter(|m| self.version >= 3 || !matches!(**m, SELECT | WM_CONTEXTMENU));
        let spot = at.x as u16 as usize | (at.y as u16 as usize) << 16;
        let pack = |m: u32| if self.version >= 4 { (spot, (m | (self.uid & 0xFFFF) << 16) as isize) } else { (self.uid as usize, m as isize) };
        known.map(|m| pack(*m)).collect()
    }
}

/// Window handles in messages are 32 bit.
fn window(h: u32) -> HWND {
    HWND(h as i32 as isize as _)
}

pub fn start(out: Outbox) {
    std::thread::spawn(move || {
        if let Err(e) = run(out) {
            crate::log::line(&format!("cannot get tray icons: {e}"));
        }
        HOST.store(0, Relaxed);
    });
}

fn tell(msg: u32) {
    let h = HOST.load(Relaxed);
    if h != 0 {
        unsafe {
            let _ = PostMessageW(Some(HWND(h as _)), msg, WPARAM(0), LPARAM(0));
        }
    }
}

/// Gets back in front of a Windows taskbar that came forward, drops icons of closed apps, looks for missing ones.
pub fn refresh() {
    tell(M_REFRESH);
}

/// Looks for icons that never reached us: a few times after start-up, then on request, such as when the panel opens.
fn seek(wanted: Receiver<()>) {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
    // The first search comes after icons of those answering the call have arrived.
    let mut waits = [2, 8, 25].into_iter().map(Duration::from_secs);
    loop {
        let go = match waits.next() {
            Some(t) => wanted.recv_timeout(t),
            None => wanted.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        if go == Err(RecvTimeoutError::Disconnected) {
            return;
        }
        // At sign-in the answers to the first call may have gone to Windows. Repeated only at start-up.
        if go.is_err() && LOST.swap(false, Relaxed) {
            call_all();
        }
        std::thread::sleep(Duration::from_millis(200));
        while wanted.try_recv().is_ok() {}
        let known = KNOWN.lock().unwrap().clone();
        let found = held::search(&known);
        if found.is_empty() {
            continue;
        }
        // If one with an unknown click message adds its icon itself, that is learned too.
        let ask: Vec<u32> = found.iter().filter(|f| f.callback == 0).map(|f| f.hwnd).collect();
        let all = Box::into_raw(Box::new(found));
        unsafe {
            if PostMessageW(Some(HWND(HOST.load(Relaxed) as _)), M_HELD, WPARAM(0), LPARAM(all as isize)).is_err() {
                drop(Box::from_raw(all));
                return;
            }
        }
        held::ask_again(&ask);
    }
}

/// Adds the found ones; for those we have only what is missing is filled in.
fn fill(icons: &mut Vec<Icon>, found: Vec<held::Found>) {
    for f in found {
        let Some(old) = icons.iter_mut().find(|i| i.id() == f.id()) else {
            // Version unknown; with 3 the app gets every message it may expect.
            icons.push(Icon { guid: f.guid, hwnd: f.hwnd, uid: f.uid, callback: f.callback, version: 3, hidden: false, tip: f.tip, image: f.image, exe: f.exe });
            continue;
        };
        if old.callback == 0 {
            old.callback = f.callback;
        }
        if old.tip.is_empty() {
            old.tip = f.tip;
        }
        old.image = old.image.take().or(f.image);
        old.exe = old.exe.take().or(f.exe);
    }
}

/// Waits for the window to close so settings sent to the taskbar on exit go straight to Windows' one.
pub fn stop() {
    tell(M_STOP);
    for _ in 0..50 {
        if HOST.load(Relaxed) == 0 {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
}

pub fn set_anchor(x: i32, y: i32) {
    ANCHOR.store((x as u16 as u32 | (y as u16 as u32) << 16) as isize, Relaxed);
}

struct Host {
    out: Outbox,
    icons: Vec<Icon>,
    seek: Sender<()>,
}

thread_local!(static STATE: RefCell<Option<Host>> = const { RefCell::new(None) });

fn run(out: Outbox) -> windows::core::Result<()> {
    unsafe {
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        for class in [w!("Shell_TrayWnd"), w!("TrayNotifyWnd")] {
            RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: class, ..Default::default() });
        }
        let (seek_tx, wanted) = channel();
        KNOWN.lock().unwrap().clear();
        STATE.set(Some(Host { out, icons: Vec::new(), seek: seek_tx }));
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, w!("Shell_TrayWnd"), TITLE, WS_POPUP, 0, 0, 0, 0, None, None, Some(module), None)?;
        CreateWindowExW(WINDOW_EX_STYLE(0), w!("TrayNotifyWnd"), None, WS_CHILD, 0, 0, 0, 0, Some(hwnd), None, Some(module), None)?;
        HOST.store(hwnd.0 as isize, Relaxed);
        come_first(hwnd);
        std::thread::spawn(move || seek(wanted));
        LOST.store(false, Relaxed);
        call_all();
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
        let _ = RemovePropW(hwnd, BAND);
        let _ = DestroyWindow(hwnd);
        Ok(())
    }
}

fn come_first(hwnd: HWND) {
    unsafe {
        // Apps that take their windows off the taskbar and put them back find the button area through this
        // link.
        if let Some(real) = taskbar::window() {
            let band = GetPropW(real, BAND);
            if !band.is_invalid() && GetPropW(hwnd, BAND) != band {
                let _ = SetPropW(hwnd, BAND, Some(band));
            }
        }
        if FindWindowW(w!("Shell_TrayWnd"), None).ok() != Some(hwnd) {
            let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            // An icon that went to Windows in between may have been missed.
            LOST.store(true, Relaxed);
            want();
        }
    }
}

/// Running apps should add their icons again.
fn call_all() {
    unsafe {
        let _ = PostMessageW(Some(HWND_BROADCAST), crate::window::taskbar_created(), WPARAM(0), LPARAM(0));
    }
}

fn want() {
    STATE.with_borrow(|s| {
        if let Some(s) = s {
            let _ = s.seek.send(());
        }
    });
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            M_REFRESH => {
                come_first(hwnd);
                change(|icons| icons.retain(|i| IsWindow(Some(window(i.hwnd))).as_bool()));
                want();
                LRESULT(0)
            }
            M_HELD => {
                let found = Box::from_raw(lp.0 as *mut Vec<held::Found>);
                change(|icons| fill(icons, *found));
                LRESULT(0)
            }
            M_STOP => {
                PostQuitMessage(0);
                LRESULT(0)
            }
            WM_CLOSE => LRESULT(0),
            WM_COPYDATA if lp.0 != 0 => {
                let data = &*(lp.0 as *const COPYDATASTRUCT);
                let bytes = if data.lpData.is_null() { &[] } else { std::slice::from_raw_parts(data.lpData as *const u8, data.cbData as usize) };
                match data.dwData {
                    1 => {
                        // The icon is copied while the sender waits for the reply; it may be deleted
                        // afterwards.
                        let ok = change(|icons| parse(bytes).is_some_and(|m| apply(icons, m)));
                        let theirs = forward(msg, wp, lp);
                        // An icon Windows knows but we do not changed.
                        if !ok && theirs.0 != 0 {
                            want();
                        }
                        if ok { LRESULT(1) } else { theirs }
                    }
                    // "Where is my icon?": 1 its corner, 2 its size.
                    // One we do not have may have gone to Windows; if it is not there either, there is no
                    // such icon.
                    3 => {
                        let ours = STATE.with_borrow(|s| s.as_ref().is_some_and(|s| asked_for(&s.icons, bytes)));
                        if !ours && forward(msg, wp, lp).0 == 0 {
                            return LRESULT(0);
                        }
                        LRESULT(match u32_at(bytes, 4) {
                            1 => ANCHOR.load(Relaxed),
                            2 => 24 | 24 << 16,
                            _ => 0,
                        })
                    }
                    _ => forward(msg, wp, lp),
                }
            }
            m if m == crate::window::taskbar_created() => LRESULT(0),
            m if m == WM_COMMAND || (WM_USER..WM_APP).contains(&m) || m >= 0xC000 => {
                if InSendMessage().as_bool() {
                    return forward(msg, wp, lp);
                }
                if let Some(real) = taskbar::window() {
                    let _ = PostMessageW(Some(real), msg, wp, lp);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

fn forward(msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let mut answer = 0;
    if let Some(real) = taskbar::window() {
        unsafe { SendMessageTimeoutW(real, msg, wp, lp, SMTO_ABORTIFHUNG, 2000, Some(&mut answer)) };
    }
    LRESULT(answer as isize)
}

/// Changes the list; tells the dock if something visible changed.
fn change<R>(f: impl FnOnce(&mut Vec<Icon>) -> R) -> R {
    STATE.with_borrow_mut(|s| {
        let s = s.as_mut().unwrap();
        let shown = |icons: &[Icon]| icons.iter().filter(|i| i.shown()).cloned().collect::<Vec<_>>();
        let before = shown(&s.icons);
        let r = f(&mut s.icons);
        let after = shown(&s.icons);
        *KNOWN.lock().unwrap() = s.icons.iter().filter(|i| i.image.is_some() && (i.callback != 0 || i.exe.is_some())).map(Icon::id).collect();
        if before != after {
            s.out.send(News::Tray(after));
        }
        r
    })
}

struct Message {
    op: u32,
    flags: u32,
    state: (u32, u32),
    icon: Icon,
}

fn u32_at(b: &[u8], at: usize) -> u32 {
    b.get(at..at + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()))
}

const NIF_MESSAGE: u32 = 1;
const NIF_ICON: u32 = 2;
const NIF_TIP: u32 = 4;
const NIF_STATE: u32 = 8;
const NIF_GUID: u32 = 32;

/// What `Shell_NotifyIcon` sends: signature, operation, then a 32-bit NOTIFYICONDATAW.
fn parse(b: &[u8]) -> Option<Message> {
    if b.len() < 32 || u32_at(b, 0) != 0x3475_3423 {
        return None;
    }
    let n = &b[8..];
    let n = &n[..n.len().min(u32_at(n, 0) as usize)];
    let flags = u32_at(n, 12);
    let tip: Vec<u16> = n.get(24..).unwrap_or(&[]).chunks_exact(2).take(128).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    let guid = n.get(936..952).filter(|_| flags & NIF_GUID != 0).map(|g| u128::from_le_bytes(g.try_into().unwrap()));
    let image = (flags & NIF_ICON != 0).then(|| from_hicon(HICON(window(u32_at(n, 20)).0))).flatten();
    let icon = Icon { guid, hwnd: u32_at(n, 4), uid: u32_at(n, 8), callback: u32_at(n, 16), version: u32_at(n, 800), hidden: false, tip: String::from_utf16_lossy(&tip), image, exe: None };
    Some(Message { op: u32_at(b, 4), flags, state: (u32_at(n, 280), u32_at(n, 284)), icon })
}

/// Do we have the icon a "where is my icon?" question is about? After the question come a 32-bit
/// NOTIFYICONIDENTIFIER: size, padding, window, number, GUID.
fn asked_for(icons: &[Icon], b: &[u8]) -> bool {
    let guid = b.get(24..40).map_or(0, |g| u128::from_le_bytes(g.try_into().unwrap()));
    let id = (u32_at(b, 16), u32_at(b, 20));
    icons.iter().any(|i| if guid != 0 { i.guid == Some(guid) } else { (i.hwnd, i.uid) == id })
}

/// Would Windows accept this operation?
fn apply(icons: &mut Vec<Icon>, m: Message) -> bool {
    let new = m.icon;
    let at = icons.iter().position(|i| if new.guid.is_some() { i.guid == new.guid } else { i.guid.is_none() && (i.hwnd, i.uid) == (new.hwnd, new.uid) });
    let i = match (m.op, at) {
        (0, None) => {
            icons.push(Icon { guid: new.guid, hwnd: new.hwnd, uid: new.uid, callback: 0, version: 0, hidden: false, tip: String::new(), image: None, exe: None });
            icons.len() - 1
        }
        // An app whose icon we already have also answers our "re-add" call.
        (0 | 1, Some(i)) => i,
        (2, Some(i)) => {
            icons.remove(i);
            return true;
        }
        (3, _) => return true,
        (4, Some(i)) => {
            icons[i].version = new.version;
            return true;
        }
        _ => return false,
    };
    let old = &mut icons[i];
    // The app itself added an icon taken from Windows: its version is now what the app says.
    if m.op == 0 && old.callback == 0 {
        old.version = 0;
    }
    if new.guid.is_some() && new.hwnd != 0 {
        (old.hwnd, old.uid) = (new.hwnd, new.uid);
    }
    if m.flags & NIF_MESSAGE != 0 {
        old.callback = new.callback;
    }
    // If the same image comes again the old one stays; no needless redraw.
    if m.flags & NIF_ICON != 0 && old.image.as_ref().map(|p| &p.bgra) != new.image.as_ref().map(|p| &p.bgra) {
        old.image = new.image;
    }
    if m.flags & NIF_TIP != 0 {
        old.tip = new.tip;
    }
    if m.flags & NIF_STATE != 0 && m.state.1 & 1 != 0 {
        old.hidden = m.state.0 & 1 != 0;
    }
    true
}

#[cfg(test)]
pub mod tests {
    use super::*;

    pub fn icon(tip: &str, image: Option<Arc<Pixels>>) -> Icon {
        Icon { guid: None, hwnd: 1, uid: 1, callback: 0x500, version: 4, hidden: false, tip: tip.into(), image, exe: None }
    }

    fn message(op: u32, flags: u32, uid: u32, tip: &str) -> Vec<u8> {
        let mut b = vec![0u8; 8 + 956];
        let mut put = |at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
        for (at, v) in [(0, 0x3475_3423), (4, op), (8, 956), (12, 77), (16, uid), (20, flags), (24, 0x501), (288, 1), (292, 1), (808, 4)] {
            put(at, v);
        }
        for (i, c) in tip.encode_utf16().enumerate() {
            b[32 + i * 2..34 + i * 2].copy_from_slice(&c.to_le_bytes());
        }
        b
    }

    #[test]
    fn icons_follow_their_messages() {
        let mut all = Vec::new();
        let mut send = |op, flags, uid, tip: &str| apply(&mut all, parse(&message(op, flags, uid, tip)).unwrap());
        assert!(!send(1, 4, 5, "yok"));
        assert!(send(0, 5, 5, "Çalar") && send(0, 5, 6, "Sohbet") && send(1, 4, 5, "Çalıyor") && send(4, 0, 5, ""));
        assert!(send(1, 8, 6, ""));
        assert!(all.len() == 2 && all[0].tip == "Çalıyor" && all[0].callback == 0x501 && all[0].version == 4 && all[1].hidden);
        assert!(apply(&mut all, parse(&message(2, 0, 5, "")).unwrap()) && all.len() == 1);
        assert!(parse(&[0; 40]).is_none() && parse(&message(0, 5, 1, "x")[..40]).is_some());
    }

    #[test]
    fn icons_windows_already_had_are_filled_in() {
        let found = |uid, callback| held::Found { guid: None, hwnd: 77, uid, callback, tip: "Eski".into(), image: Some(Pixels::new(1, 1, vec![9; 4])), exe: Some("a.exe".into()) };
        let mut all = Vec::new();
        assert!(apply(&mut all, parse(&message(0, 5, 5, "Kendi")).unwrap()));
        fill(&mut all, vec![found(5, 0), found(6, 0), found(7, 0x8123)]);
        // What the app says stays, what is missing is filled in.
        assert!(all.len() == 3 && all[0].tip == "Kendi" && all[0].callback == 0x501 && all[0].shown());
        assert!((all[1].callback, all[1].version) == (0, 3) && all[1].shown() && all[2].callback == 0x8123);
        // One that adds itself later does not appear twice; its click goes to it now.
        assert!(apply(&mut all, parse(&message(0, 5, 6, "Yeni")).unwrap()));
        assert!(all.len() == 3 && (all[1].callback, all[1].version) == (0x501, 0) && all[1].tip == "Yeni");
    }

    /// Such as ChatGPT: known by a GUID, and the window found for it may be another one of the program.
    #[test]
    fn an_icon_with_a_guid_is_filled_in_once() {
        let found = || held::Found { guid: Some(9), hwnd: 50, uid: 0, callback: 0, tip: String::new(), image: Some(Pixels::new(1, 1, vec![9; 4])), exe: Some("a.exe".into()) };
        let mut all = Vec::new();
        fill(&mut all, vec![found()]);
        assert!(all.len() == 1 && all[0].shown() && all[0].id() == held::Id::Guid(9));
        let mut own = message(0, 5 | NIF_GUID, 0, "ChatGPT");
        own[8 + 936] = 9;
        assert!(apply(&mut all, parse(&own).unwrap()));
        assert!(all.len() == 1 && (all[0].hwnd, all[0].callback) == (77, 0x501) && all[0].tip == "ChatGPT");
        fill(&mut all, vec![found()]);
        assert!(all.len() == 1 && all[0].hwnd == 77);
    }

    #[test]
    fn only_icons_we_have_are_said_to_be_here() {
        let ask = |hwnd: u32, uid: u32, guid: u128| {
            let mut b: Vec<u8> = [0x3475_3423, 2, 32, 0, hwnd, uid].iter().flat_map(|v: &u32| v.to_le_bytes()).collect();
            b.extend(guid.to_le_bytes());
            b
        };
        let all = [icon("", None), Icon { guid: Some(9), hwnd: 2, ..icon("", None) }];
        assert!(asked_for(&all, &ask(1, 1, 0)) && asked_for(&all, &ask(0, 0, 9)));
        assert!(!asked_for(&all, &ask(1, 2, 0)) && !asked_for(&all, &ask(3, 1, 0)) && !asked_for(&all, &ask(1, 1, 8)) && !asked_for(&all, &[]));
    }

    #[test]
    fn clicks_depend_on_icon_version() {
        let at = POINT { x: 10, y: 20 };
        assert_eq!(icon("", None).messages(Click::Left, at)[2], (10 | 20 << 16, 0x400 | 1 << 16));
        assert_eq!(Icon { version: 0, ..icon("", None) }.messages(Click::Right, at), [(1, 0x204), (1, 0x205)]);
    }
}
