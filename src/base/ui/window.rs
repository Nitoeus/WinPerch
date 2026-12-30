//! Window shared by the perch and dock: message loop, frame timing, foreground window tracking.

use std::cell::{Cell, RefCell};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::ValidateRect;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::WinRT::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

/// The foreground window changed (wParam 1), or its position/size changed (0).
pub const WM_FRONT: u32 = WM_APP + 3;
/// Windows opened or closed.
pub const WM_WINDOWS: u32 = WM_APP + 4;

/// To the perch: open the settings page (wParam 0), the volume mixer (1) or the settings of the sound bars (2).
pub const WM_SETTINGS: u32 = WM_APP + 5;
/// To the dock: size changed. wParam 0: slider still dragging, 1: done, 2: only colours changed.
pub const WM_SIZES: u32 = WM_APP + 6;

/// To the dock: the Win key was pressed on its own.
pub const WM_START: u32 = WM_APP + 7;
/// To the dock: the Windows taskbar or other AppBars moved.
pub const WM_APPBAR: u32 = WM_APP + 8;
/// To the perch: a screenshot key was pressed, for an area (wParam 0) or the whole screen (1).
pub const WM_SHOOT: u32 = WM_APP + 12;
/// To the perch: another of our programs takes a picture of the screen; stay out of it (wParam 0) or come back (1).
pub const WM_PICTURES: u32 = WM_APP + 13;
/// To a window of ours that was told to close: does it wait for the user? Answers with `ASKING` or `NOT_ASKING`; one
/// from before 1.4.0 with 0.
pub const WM_ASKING: u32 = WM_APP;
pub const ASKING: isize = 1;
pub const NOT_ASKING: isize = 2;

/// wParam of a `WM_CLOSE` that comes from us; see `refuse_closing`.
pub const OURS: usize = 0x5750;

/// Sends news to another window of the program; nothing happens if that window does not exist.
pub fn tell(class: PCWSTR, msg: u32, wp: usize) {
    unsafe {
        if let Ok(h) = FindWindowW(class, None) {
            let _ = PostMessageW(Some(h), msg, WPARAM(wp), LPARAM(0));
        }
    }
}

/// Top-level windows, topmost first. If the order changes while walking, `GetWindow` may wrap around and
/// never end; it stops when a window comes up twice.
pub fn stack() -> impl Iterator<Item = HWND> {
    let mut seen = std::collections::HashSet::new();
    let mut next = unsafe { GetTopWindow(None) }.ok();
    std::iter::from_fn(move || {
        let h = next.filter(|h| seen.insert(h.0 as isize))?;
        next = unsafe { GetWindow(h, GW_HWNDNEXT) }.ok();
        Some(h)
    })
}

pub trait Program {
    /// An animation is running: the loop draws frames without waiting for messages.
    fn moving(&self) -> bool;
    fn frame(&mut self);
    fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM);
}

thread_local! {
    static PROGRAM: RefCell<Option<Box<dyn Program>>> = const { RefCell::new(None) };
    /// Messages arriving while the program is busy (inside a Windows call) wait their turn here.
    static WAITING: RefCell<Vec<Message>> = const { RefCell::new(Vec::new()) };
    static WINDOW: Cell<HWND> = const { Cell::new(HWND(std::ptr::null_mut())) };
    static WINDOWS_TOLD: Cell<bool> = const { Cell::new(false) };
    static ASKS: Cell<bool> = const { Cell::new(false) };
    static ASKED: Cell<bool> = const { Cell::new(false) };
    static STAYS: Cell<bool> = const { Cell::new(false) };
    static HEARS: Cell<bool> = const { Cell::new(false) };
}

/// While on, closing the window only tells the program (`WM_CLOSE`): there is something unsaved to ask about.
pub fn ask_before_closing(on: bool) {
    ASKS.set(on);
}

/// Whether the question about what is unsaved stands in the window; see `WM_ASKING`.
pub fn asking(on: bool) {
    ASKED.set(on);
}

/// Alt+F4 and other programs cannot close this thread's window; only a `WM_CLOSE` with `OURS` does.
pub fn refuse_closing() {
    STAYS.set(true);
}

/// Alt+F4 does not close this thread's window but only tells the program (`WM_SYSCOMMAND`).
pub fn hear_alt_f4() {
    HEARS.set(true);
}

pub fn run(class: PCWSTR, make: impl FnOnce(HWND) -> Result<Box<dyn Program>>) -> Result<()> {
    unsafe {
        RoInitialize(RO_INIT_SINGLETHREADED)?;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _queue = glass_queue()?;
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        let info = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW)?, ..Default::default() };
        RegisterClassW(&info);
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        let hwnd = CreateWindowExW(style, class, w!("WinPerch"), WS_POPUP, 0, 0, 10, 10, None, None, Some(module), None)?;
        WINDOW.set(hwnd);
        PROGRAM.set(Some(make(hwnd)?));
        handle_waiting();
        pump();
        PROGRAM.set(None);
        Ok(())
    }
}

/// The glass background's compositor needs this queue; it must be kept for the window's lifetime.
pub fn glass_queue() -> Result<windows::System::DispatcherQueueController> {
    let options = DispatcherQueueOptions { dwSize: size_of::<DispatcherQueueOptions>() as u32, threadType: DQTYPE_THREAD_CURRENT, apartmentType: DQTAT_COM_STA };
    unsafe { CreateDispatcherQueueController(options) }
}

unsafe fn pump() {
    unsafe {
        let mut msg = MSG::default();
        loop {
            if !with(|p| p.moving()).unwrap_or(false) {
                if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    return;
                }
                dispatch(&msg);
            }
            while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                if msg.message == WM_QUIT {
                    return;
                }
                dispatch(&msg);
            }
            with(|p| p.frame());
            handle_waiting();
        }
    }
}

/// Lets the windows of this thread do what was asked of them.
#[cfg(test)]
pub fn settle() {
    unsafe {
        let mut msg = MSG::default();
        while PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
            dispatch(&msg);
        }
    }
}

unsafe fn dispatch(msg: &MSG) {
    unsafe {
        let _ = TranslateMessage(msg);
        DispatchMessageW(msg);
    }
}

fn with<R>(f: impl FnOnce(&mut dyn Program) -> R) -> Option<R> {
    PROGRAM.with(|p| p.try_borrow_mut().ok()?.as_mut().map(|p| f(p.as_mut())))
}

fn handle_waiting() {
    loop {
        let all = WAITING.take();
        if all.is_empty() {
            return;
        }
        for (m, wp, lp) in all {
            with(|p| p.on_message(m, wp, lp));
        }
    }
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let _ = ValidateRect(Some(hwnd), None);
                return LRESULT(0);
            }
            WM_QUERYENDSESSION => {
                // What is saved on its own is saved now; for the rest signing out waits, and Windows shows for what.
                with(|p| p.on_message(msg, wp, lp));
                return LRESULT(!ASKS.get() as isize);
            }
            WM_ENDSESSION => {
                // The process may be gone as soon as this returns.
                if wp.0 != 0 {
                    with(|p| p.on_message(msg, wp, lp));
                }
                return LRESULT(0);
            }
            WM_ASKING => return LRESULT(if ASKED.get() { ASKING } else { NOT_ASKING }),
            WM_CLOSE if STAYS.get() && wp.0 != OURS => return LRESULT(0),
            WM_CLOSE if ASKS.get() => {}
            WM_SYSCOMMAND if HEARS.get() && wp.0 & 0xFFF0 == SC_CLOSE as usize => {}
            WM_DESTROY => {
                PostQuitMessage(0);
                return LRESULT(0);
            }
            WM_WINDOWS => WINDOWS_TOLD.set(false),
            WM_MOUSEMOVE | WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_MOUSEWHEEL | WM_CAPTURECHANGED | WM_KEYDOWN | WM_CHAR | WM_ACTIVATE | WM_TIMER
            | WM_HOTKEY | WM_INPUT | WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE | WM_TIMECHANGE | WM_POWERBROADCAST | WM_CLIPBOARDUPDATE => {}
            m if (WM_APP..WM_APP + 16).contains(&m) || m >= 0xC000 => {}
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        let wp = match msg {
            WM_CHAR => match whole_char(wp.0 as u32) {
                Some(c) => WPARAM(c as usize),
                None => return LRESULT(0),
            },
            _ => wp,
        };
        if with(|p| p.on_message(msg, wp, lp)).is_none() {
            // The place Windows suggests is gone by the time this one is looked at.
            let lp = if msg == WM_DPICHANGED { LPARAM(0) } else { lp };
            WAITING.with_borrow_mut(|q| wait(q, (msg, wp, lp)));
        } else {
            handle_waiting();
        }
        // WM_INPUT must pass here too so the OS frees the memory.
        if msg == WM_INPUT { DefWindowProcW(hwnd, msg, wp, lp) } else { LRESULT(if msg == WM_POWERBROADCAST { 1 } else { 0 }) }
    }
}

type Message = (u32, WPARAM, LPARAM);

/// Timers do not pile up like in the Windows queue: if the same one is waiting, a new one is not added.
fn wait(q: &mut Vec<Message>, m: Message) {
    if m.0 != WM_TIMER || !q.contains(&m) {
        q.push(m);
    }
}

const WM_MOUSELEAVE: u32 = 0x02A3;

/// Characters such as emoji come in two WM_CHARs: None on the first, the full character on the second.
fn whole_char(unit: u32) -> Option<u32> {
    thread_local!(static FIRST: Cell<u32> = const { Cell::new(0) });
    match unit {
        0xD800..0xDC00 => {
            FIRST.set(unit);
            None
        }
        0xDC00..0xE000 => Some(FIRST.take()).filter(|f| *f != 0).map(|f| 0x10000 + ((f - 0xD800) << 10) + (unit - 0xDC00)),
        _ => {
            FIRST.set(0);
            Some(unit)
        }
    }
}

/// Message sent when Explorer restarts.
pub fn taskbar_created() -> u32 {
    thread_local!(static ID: u32 = unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) });
    ID.with(|i| *i)
}

pub const SETTLE: u32 = 5;

/// After the foreground changes, windows keep moving for a while; with a full-screen game they can also
/// shrink silently. When should we look again (ms)?
pub fn look_again(settle: u32, hidden: bool) -> Option<u32> {
    match (settle, hidden) {
        (1.., _) => Some(300),
        (0, true) => Some(1000),
        _ => None,
    }
}

/// Tracks the foreground window; only that app's events are listened to.
pub struct FrontWatch {
    front: HWINEVENTHOOK,
    shrink: HWINEVENTHOOK,
    place: HWINEVENTHOOK,
}

impl FrontWatch {
    pub fn new() -> Self {
        // A game shrinks after the foreground changed: the hook watching the foreground no longer hears it.
        let shrink = hook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND, on_front, 0);
        Self { front: hook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, on_front, 0), shrink, place: Default::default() }
    }

    pub fn follow(&mut self, front: HWND) {
        unhook(&mut self.place);
        let mut pid = 0;
        unsafe { GetWindowThreadProcessId(front, Some(&mut pid)) };
        if pid != 0 {
            self.place = hook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_LOCATIONCHANGE, on_front, pid);
        }
    }
}

impl Drop for FrontWatch {
    fn drop(&mut self) {
        unhook(&mut self.front);
        unhook(&mut self.shrink);
        unhook(&mut self.place);
    }
}

/// Reports window openings and closings as `WM_WINDOWS`, batched.
pub fn watch_windows() {
    hook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE, on_windows, 0);
    hook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED, on_windows, 0);
}

type Callback = unsafe extern "system" fn(HWINEVENTHOOK, u32, HWND, i32, i32, u32, u32);

fn hook(first: u32, last: u32, f: Callback, pid: u32) -> HWINEVENTHOOK {
    unsafe { SetWinEventHook(first, last, None, Some(f), pid, 0, WINEVENT_OUTOFCONTEXT) }
}

fn unhook(h: &mut HWINEVENTHOOK) {
    if !h.is_invalid() {
        unsafe {
            let _ = UnhookWinEvent(std::mem::take(h));
        }
    }
}

extern "system" fn on_front(_: HWINEVENTHOOK, event: u32, hwnd: HWND, object: i32, _: i32, _: u32, _: u32) {
    unsafe {
        if matches!(event, EVENT_SYSTEM_FOREGROUND | EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND) || (object == OBJID_WINDOW.0 && hwnd == GetForegroundWindow()) {
            let _ = PostMessageW(Some(WINDOW.get()), WM_FRONT, WPARAM((event == EVENT_SYSTEM_FOREGROUND) as usize), LPARAM(0));
        }
    }
}

extern "system" fn on_windows(_: HWINEVENTHOOK, _: u32, _: HWND, object: i32, child: i32, _: u32, _: u32) {
    if object == OBJID_WINDOW.0 && child == 0 && !WINDOWS_TOLD.replace(true) {
        unsafe {
            let _ = PostMessageW(Some(WINDOW.get()), WM_WINDOWS, WPARAM(0), LPARAM(0));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs on its own hidden desktop, walking while windows keep moving.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn walking_the_windows_always_ends() {
        use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, HDESK, SetThreadDesktop};
        static DONE: AtomicBool = AtomicBool::new(false);
        let desk = unsafe { CreateDesktopW(w!("WinPerchOrderTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None) }.unwrap().0 as isize;
        let enter = move || unsafe { SetThreadDesktop(HDESK(desk as _)) }.unwrap();
        let (ready, go) = std::sync::mpsc::channel();
        let mover = std::thread::spawn(move || unsafe {
            enter();
            let all: Vec<HWND> = (0..40).map(|_| CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap()).collect();
            ready.send(()).unwrap();
            let mut i = 0;
            while !DONE.load(Relaxed) {
                i += 7;
                let _ = SetWindowPos(all[i % 40], Some(if i % 3 == 0 { HWND_BOTTOM } else { HWND_TOP }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            }
        });
        std::thread::spawn(move || {
            enter();
            go.recv().unwrap();
            for _ in 0..2000 {
                let all: Vec<isize> = stack().map(|h| h.0 as isize).collect();
                assert!(!all.is_empty() && all.len() == all.iter().collect::<std::collections::HashSet<_>>().len());
            }
            DONE.store(true, Relaxed);
        })
        .join()
        .unwrap();
        mover.join().unwrap();
    }

    /// Runs on its own hidden desktop.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn alt_f4_is_told_and_closes_nothing() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
        struct Told(std::rc::Rc<Cell<u32>>);
        impl Program for Told {
            fn moving(&self) -> bool {
                false
            }
            fn frame(&mut self) {}
            fn on_message(&mut self, msg: u32, _: WPARAM, _: LPARAM) {
                self.0.set(self.0.get() + (msg == WM_SYSCOMMAND) as u32);
            }
        }
        let alt_f4 = |hears: bool| {
            std::thread::spawn(move || unsafe {
                SetThreadDesktop(CreateDesktopW(w!("WinPerchAltTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap()).unwrap();
                let told = std::rc::Rc::new(Cell::new(0));
                let mut there = false;
                run(w!("WinPerch.AltTest"), |hwnd| {
                    if hears {
                        hear_alt_f4();
                    }
                    PROGRAM.set(Some(Box::new(Told(told.clone()))));
                    SendMessageW(hwnd, WM_SYSCOMMAND, Some(WPARAM(SC_CLOSE as usize)), None);
                    there = IsWindow(Some(hwnd)).as_bool();
                    // A quit from elsewhere still works.
                    let _ = PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
                    Ok(Box::new(Told(told.clone())))
                })
                .unwrap();
                (there, told.get())
            })
            .join()
            .unwrap()
        };
        assert_eq!(alt_f4(true), (true, 1));
        assert_eq!(alt_f4(false), (false, 0));
    }

    #[test]
    fn timers_do_not_pile_up_while_a_menu_is_open() {
        let mut q = Vec::new();
        for (m, id) in [(WM_TIMER, 1), (WM_TIMER, 1), (WM_HOTKEY, 1), (WM_HOTKEY, 1), (WM_TIMER, 2), (WM_TIMER, 1)] {
            wait(&mut q, (m, WPARAM(id), LPARAM(0)));
        }
        assert_eq!(q.iter().map(|m| (m.0, m.1.0)).collect::<Vec<_>>(), [(WM_TIMER, 1), (WM_HOTKEY, 1), (WM_HOTKEY, 1), (WM_TIMER, 2)]);
    }

    #[test]
    fn emoji_arrive_whole() {
        let typed: String = "a🎂ş".encode_utf16().filter_map(|u| whole_char(u as u32)).filter_map(char::from_u32).collect();
        assert_eq!(typed, "a🎂ş");
        assert_eq!((whole_char(0xDC00), whole_char(0xD83C), whole_char('b' as u32), whole_char(0xDF82)), (None, None, Some('b' as u32), None));
    }
}
