//! Picture editor: a window of its own for drawing arrows and boxes on a screenshot, blurring parts and copying
//! the text in it. The original file is never changed; the result is saved next to it.

mod view;

use crate::gfx::{Gfx, Rect};
use crate::image::{self, Pixels};
use crate::marks::{self, Canvas, Mark, Shape};
use crate::service::{News, Outbox, WM_NEWS};
use crate::window::{self, Program};
use crate::{focus, i18n, keys, log, ocr, packed, shot, sys, theme};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use view::{COLORS, Part, Scene};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{Error, PCWSTR, Result, w};

pub const CLASS: PCWSTR = w!("WinPerch.Editor");
/// Share of the screen the window may take.
const SHARE: f32 = 0.88;
/// A drag shorter than this (in picture preview pixels) is a slip, not a mark.
const SLIP: f32 = 6.0;
const T_NOTE: usize = 1;
const NOTE_MS: u32 = 3500;
const T_LAYOUT: usize = 2;
const WM_MOUSELEAVE: u32 = 0x02A3;

static OPEN: AtomicBool = AtomicBool::new(false);

/// Opens the picture for editing. One at a time: if one is open it comes to the front. What is saved goes to
/// `out` like a new screenshot.
pub fn open(path: PathBuf, out: Outbox) {
    if OPEN.swap(true, Ordering::SeqCst) {
        if let Ok(h) = unsafe { FindWindowW(CLASS, None) } {
            focus::bring(h);
        }
        return;
    }
    std::thread::spawn(move || {
        let tell = out.clone();
        let run = || window::run(CLASS, |hwnd| Ok(Box::new(Editor::new(hwnd, path, out)?)));
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(run));
        OPEN.store(false, Ordering::SeqCst);
        if let Ok(Err(e)) = &done {
            log::line(&format!("could not open the picture editor: {e}"));
        }
        if !matches!(done, Ok(Ok(()))) {
            tell.send(News::Say { icon: '\u{E783}', title: i18n::t("files.ocr.couldnt_open_the_picture").into(), ms: 2500, target: None });
        }
    });
}

/// Is one open in this process?
pub fn is_open() -> bool {
    OPEN.load(Ordering::SeqCst)
}

struct Editor {
    hwnd: HWND,
    gfx: Option<Gfx>,
    /// Screen pixels per dip.
    scale: f32,
    size: (f32, f32),
    at: Rect,
    path: PathBuf,
    out: Outbox,
    original: Picture,
    /// Same picture at the size on screen, before and after the finished marks.
    plain: Picture,
    marked: Vec<u8>,
    shown: Arc<Pixels>,
    marks: Vec<Mark>,
    /// Mark being dragged.
    draft: Option<Mark>,
    tool: Shape,
    color: usize,
    hover: Option<Part>,
    down: Option<Part>,
    note: Option<String>,
    /// Asked once to close with unsaved marks.
    leaving: bool,
    /// Text is being read.
    reading: bool,
    told: (Sender<String>, Receiver<String>),
    dirty: bool,
}

struct Picture {
    w: u32,
    h: u32,
    px: Vec<u8>,
}

impl Picture {
    fn open(path: &Path) -> Result<Self> {
        let bytes = std::fs::read(path).map_err(|e| Error::new(E_FAIL, e.to_string()))?;
        let (w, h, px) = packed::decode(&bytes)?;
        Ok(Self { w, h, px })
    }

    /// Smaller copy that fits; never enlarged.
    fn fitted(&self, room: (u32, u32)) -> Result<Self> {
        let (w, h) = image::fit((self.w, self.h), room);
        let px = if (w, h) == (self.w, self.h) { self.px.clone() } else { packed::resize((self.w, self.h), &self.px, (w, h))? };
        Ok(Self { w, h, px })
    }

    fn with<'a>(&self, marks: impl IntoIterator<Item = &'a Mark>) -> Vec<u8> {
        let mut px = self.px.clone();
        marks.into_iter().for_each(|m| marks::draw(&mut Canvas { w: self.w, h: self.h, px: &mut px }, m, 1.0));
        px
    }
}

impl Editor {
    fn new(hwnd: HWND, path: PathBuf, out: Outbox) -> Result<Self> {
        let original = Picture::open(&path)?;
        let (work, scale) = screen();
        let most = ((work.right - work.left) as f32 * SHARE / scale, (work.bottom - work.top) as f32 * SHARE / scale);
        let room = view::room(most);
        let plain = original.fitted(((room.0 * scale) as u32, (room.1 * scale) as u32))?;
        let (size, at) = view::place((plain.w as f32 / scale, plain.h as f32 / scale));
        let (w, h) = ((size.0 * scale).ceil() as i32, (size.1 * scale).ceil() as i32);
        let (x, y) = ((work.left + work.right - w) / 2, (work.top + work.bottom - h) / 2);
        unsafe {
            // Unlike the perch it is an ordinary window: other windows may cover it and Alt+Tab lists it.
            SetWindowLongW(hwnd, GWL_EXSTYLE, (WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP).0 as i32);
            SetWindowPos(hwnd, Some(HWND_NOTOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_FRAMECHANGED)?;
        }
        let shown = Pixels::new(plain.w, plain.h, plain.px.clone());
        let mut e = Self {
            hwnd,
            gfx: None,
            scale,
            size,
            at,
            path,
            out,
            marked: plain.px.clone(),
            original,
            plain,
            shown,
            marks: Vec::new(),
            draft: None,
            tool: Shape::Arrow,
            color: 0,
            hover: None,
            down: None,
            note: None,
            leaving: false,
            reading: false,
            told: channel(),
            dirty: true,
        };
        e.set_up()?;
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
        focus::bring(hwnd);
        Ok(e)
    }

    fn set_up(&mut self) -> Result<()> {
        let px = |v: f32| (v * self.scale).ceil() as u32;
        self.gfx = Some(Gfx::new(self.hwnd, px(self.size.0), px(self.size.1), self.scale)?);
        self.dirty = true;
        Ok(())
    }

    /// Closes; marks are not lost to a single key or click.
    fn leave(&mut self) {
        if self.marks.is_empty() || self.leaving {
            return self.close();
        }
        self.say(i18n::t("editor.esc_again").into());
        self.leaving = true;
        // It may have been closed from the taskbar while something else stood over it.
        focus::bring(self.hwnd);
    }

    fn close(&mut self) {
        // Saved or given up: nothing holds the window back.
        self.marks.clear();
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    fn say(&mut self, text: String) {
        self.note = Some(text);
        self.dirty = true;
        unsafe { SetTimer(Some(self.hwnd), T_NOTE, NOTE_MS, None) };
    }

    fn quiet(&mut self) {
        unsafe {
            let _ = KillTimer(Some(self.hwnd), T_NOTE);
        }
        (self.note, self.leaving, self.dirty) = (None, false, true);
    }

    /// Preview pixels per pixel of the original.
    fn shrunk(&self) -> f32 {
        self.plain.w as f32 / self.original.w as f32
    }

    /// From a place in the window to a place in the original picture; stays inside it.
    fn on_picture(&self, (x, y): (f32, f32)) -> (f32, f32) {
        let (w, h) = (self.original.w as f32, self.original.h as f32);
        (((x - self.at.x) / self.at.w * w).clamp(0.0, w), ((y - self.at.y) / self.at.h * h).clamp(0.0, h))
    }

    /// Puts the finished marks, and the one being dragged, on the preview.
    fn refresh(&mut self, finished: bool) {
        let (k, w, h) = (self.shrunk(), self.plain.w, self.plain.h);
        if finished {
            self.marked = self.plain.px.clone();
            self.marks.iter().for_each(|m| marks::draw(&mut Canvas { w, h, px: &mut self.marked }, m, k));
        }
        let mut px = self.marked.clone();
        if let Some(m) = &self.draft {
            marks::draw(&mut Canvas { w, h, px: &mut px }, m, k);
        }
        let old = std::mem::replace(&mut self.shown, Pixels::new(w, h, px));
        if let Some(g) = &mut self.gfx {
            g.forget(old.id);
        }
        self.dirty = true;
    }

    /// What is still being drawn goes before what is finished.
    fn undo(&mut self) {
        if self.draft.take().is_some() || self.marks.pop().is_some() {
            self.refresh(true);
        }
    }

    fn save(&mut self) {
        let stem = self.path.file_stem().unwrap_or_default().to_string_lossy();
        let edited = i18n::t("editor.edited");
        // Editing an edited picture again does not make the name longer.
        let stem = if stem.contains(edited) { stem.into_owned() } else { format!("{stem} {edited}") };
        let dir = self.path.parent().map(Path::to_path_buf).unwrap_or_default();
        match shot::keep(&dir, &stem, self.out.hwnd, self.original.w, self.original.h, &self.original.with(&self.marks)) {
            Ok(s) => {
                self.out.send(News::Shot(Ok(Some(s))));
                self.close();
            }
            Err(e) => {
                log::line(&format!("could not save the edited picture: {e}"));
                self.say(i18n::t("editor.couldnt_save").into());
            }
        }
    }

    /// Reads the text without freezing the window. What was blurred is not read.
    fn read_text(&mut self) {
        if std::mem::replace(&mut self.reading, true) {
            return;
        }
        let (w, h) = (self.original.w, self.original.h);
        let px = self.original.with(self.marks.iter().filter(|m| m.shape == Shape::Blur));
        let (tell, hwnd) = (self.told.0.clone(), self.hwnd.0 as isize);
        std::thread::spawn(move || {
            unsafe {
                let _ = RoInitialize(RO_INIT_MULTITHREADED);
            }
            let _ = tell.send(ocr::copy(hwnd, w, h, &px).1);
            unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as _)), WM_NEWS, WPARAM(0), LPARAM(0));
            }
        });
    }

    fn press(&mut self, part: Part) {
        if part == Part::Close {
            return self.leave();
        }
        self.quiet();
        match part {
            Part::Tool(t) => self.tool = t,
            Part::Color(i) => self.color = i,
            Part::Undo => self.undo(),
            Part::Text => self.read_text(),
            Part::Save => self.save(),
            Part::Close => {}
        }
    }

    /// `held`: the key has not been let go since it was pressed.
    fn key(&mut self, key: VIRTUAL_KEY, held: bool) {
        let ctrl = keys::ctrl();
        match key {
            VK_Z if ctrl => self.press(Part::Undo),
            // A finger resting on Esc or Enter asked for one thing, not for several.
            _ if held => {}
            VK_ESCAPE if self.draft.take().is_some() => self.refresh(false),
            VK_ESCAPE => self.leave(),
            VK_S if ctrl => self.press(Part::Save),
            VK_RETURN => self.press(Part::Save),
            _ => {}
        }
    }

    fn part_at(&self, (x, y): (f32, f32)) -> Option<Part> {
        let noted = self.note.is_some() || self.reading;
        view::parts(self.size.0).into_iter().find(|(r, p)| r.has(x, y) && !view::covered(*p, noted)).map(|(_, p)| p)
    }

    fn moved(&mut self, at: (f32, f32)) {
        let to = self.on_picture(at);
        if let Some(m) = &mut self.draft {
            if m.to != to {
                m.to = to;
                self.refresh(false);
            }
            return;
        }
        if self.at.has(at.0, at.1) {
            unsafe {
                let _ = LoadCursorW(None, IDC_CROSS).map(|c| SetCursor(Some(c)));
            }
        }
        let hover = self.part_at(at);
        self.dirty |= hover != self.hover;
        self.hover = hover;
    }

    fn released(&mut self, at: (f32, f32)) {
        if let Some(m) = self.draft.take() {
            let k = self.shrunk();
            if (m.to.0 - m.from.0).hypot(m.to.1 - m.from.1) * k >= SLIP {
                self.marks.push(m);
            }
            return self.refresh(true);
        }
        let down = self.down.take();
        if let Some(p) = self.part_at(at).filter(|p| down == Some(*p)) {
            self.press(p);
        }
    }
}

impl Program for Editor {
    fn moving(&self) -> bool {
        false
    }

    fn frame(&mut self) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        let Some(g) = &mut self.gfx else { return };
        let reading = self.reading.then(|| i18n::t("editor.reading"));
        let scene = Scene { size: self.size, picture: &self.shown, at: self.at, tool: self.tool, color: self.color, hover: self.hover, marked: !self.marks.is_empty(), note: self.note.as_deref().or(reading) };
        g.begin();
        view::draw(g, &theme::theme(sys::dark_mode()), &scene);
        if let Err(e) = g.end() {
            log::line(&format!("picture editor lost the graphics device, rebuilding: {e}"));
            self.gfx = None;
            unsafe { SetTimer(Some(self.hwnd), T_LAYOUT, 200, None) };
        }
    }

    fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) {
        let at = (lp.0 as i16 as f32 / self.scale, (lp.0 >> 16) as i16 as f32 / self.scale);
        match msg {
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut t);
                }
                self.moved(at);
            }
            WM_MOUSELEAVE => (self.hover, self.dirty) = (None, true),
            WM_LBUTTONDOWN => {
                // The shared window does not take focus on its own.
                if unsafe { GetForegroundWindow() } != self.hwnd {
                    focus::bring(self.hwnd);
                }
                unsafe { SetCapture(self.hwnd) };
                self.down = self.part_at(at);
                if self.down.is_none() && self.at.has(at.0, at.1) {
                    self.quiet();
                    let p = self.on_picture(at);
                    let c = COLORS[self.color];
                    self.draft = Some(Mark { shape: self.tool, from: p, to: p, color: [c as u8, (c >> 8) as u8, (c >> 16) as u8] });
                }
            }
            WM_LBUTTONUP => {
                self.released(at);
                unsafe {
                    let _ = ReleaseCapture();
                }
            }
            // Another window took the mouse: the half mark is dropped.
            WM_CAPTURECHANGED => {
                self.down = None;
                if self.draft.take().is_some() {
                    self.refresh(false);
                }
            }
            WM_KEYDOWN => self.key(VIRTUAL_KEY(wp.0 as u16), lp.0 & 1 << 30 != 0),
            // Only comes while there are marks.
            WM_CLOSE => self.leave(),
            WM_ACTIVATE if wp.0 & 0xffff != WA_INACTIVE as usize => unsafe {
                let _ = SetFocus(Some(self.hwnd));
            },
            WM_NEWS => {
                if let Ok(text) = self.told.1.try_recv() {
                    self.reading = false;
                    self.say(text);
                }
            }
            WM_TIMER if wp.0 == T_NOTE => self.quiet(),
            WM_TIMER if wp.0 == T_LAYOUT => {
                if self.set_up().is_ok() {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), T_LAYOUT);
                    }
                }
            }
            WM_SETTINGCHANGE => self.dirty = true,
            _ => {}
        }
        window::ask_before_closing(!self.marks.is_empty());
        window::asking(self.leaving);
    }
}

/// Free area and scale of the screen the cursor is on.
fn screen() -> (RECT, f32) {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        (info.rcWork, dx as f32 / 96.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
    use windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED;

    /// The real window on its own hidden desktop: drawing, undoing and the two-step Esc. Nothing is saved or
    /// copied, so the user's clipboard stays as it is.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn marks_are_drawn_undone_and_not_lost_to_one_key() {
        let run = || unsafe {
            let desk = CreateDesktopW(w!("WinPerchEditorTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = window::glass_queue().unwrap();
            let path = std::env::temp_dir().join(format!("winperch-editor-{}.png", std::process::id()));
            std::fs::write(&path, packed::encode_png(3000, 1500, &vec![255; 3000 * 1500 * 4]).unwrap()).unwrap();
            let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let (tx, _rx) = channel();
            let made = Editor::new(hwnd, path.clone(), Outbox { tx, hwnd: 0 });
            let _ = std::fs::remove_file(&path);
            let mut e = made.unwrap();
            let mouse = |e: &mut Editor, msg: u32, (x, y): (f32, f32)| e.on_message(msg, WPARAM(0), LPARAM(((x * e.scale) as i32 | ((y * e.scale) as i32) << 16) as isize));
            let on = |e: &Editor, x: f32, y: f32| (e.at.x + e.at.w * x, e.at.y + e.at.h * y);
            let drag = |e: &mut Editor, a: (f32, f32), b: (f32, f32)| {
                mouse(e, WM_LBUTTONDOWN, a);
                mouse(e, WM_MOUSEMOVE, b);
                e.frame();
                mouse(e, WM_LBUTTONUP, b);
                e.frame();
            };
            let click = |e: &mut Editor, part: Part| {
                let r = view::parts(e.size.0).into_iter().find(|p| p.1 == part).unwrap().0;
                drag(e, (r.x + r.w / 2.0, r.y + r.h / 2.0), (r.x + r.w / 2.0, r.y + r.h / 2.0));
            };
            let clean = e.shown.bgra.clone();
            let (a, b) = (on(&e, 0.25, 0.5), on(&e, 0.75, 0.5));
            drag(&mut e, a, b);
            // In the original picture's own pixels, to the nearest screen pixel.
            let m = e.marks[0];
            assert!(m.shape == Shape::Arrow && (m.from.0 - 750.0).abs() < 6.0 && (m.to.0 - 2250.0).abs() < 6.0 && (m.to.1 - 750.0).abs() < 6.0, "{m:?}");
            assert!(e.shown.bgra != clean && e.original.with(&e.marks) != e.original.px);
            click(&mut e, Part::Tool(Shape::Blur));
            click(&mut e, Part::Color(3));
            assert_eq!((e.tool, e.color, e.marks.len()), (Shape::Blur, 3, 1));
            // A slip of the hand is not a mark.
            drag(&mut e, a, (a.0 + 1.0, a.1));
            assert_eq!(e.marks.len(), 1);
            e.on_message(WM_KEYDOWN, WPARAM(VK_ESCAPE.0 as usize), LPARAM(0));
            assert!(e.leaving && e.note.is_some() && e.marks.len() == 1);
            // Held down it is still one key.
            (0..5).for_each(|_| e.on_message(WM_KEYDOWN, WPARAM(VK_ESCAPE.0 as usize), LPARAM(1 << 30)));
            assert_eq!(e.marks.len(), 1);
            e.on_message(WM_TIMER, WPARAM(T_NOTE), LPARAM(0));
            assert!(!e.leaving && e.note.is_none());
            // The X and the taskbar ask as well.
            click(&mut e, Part::Close);
            assert!(e.leaving && e.note.is_some() && e.marks.len() == 1);
            e.quiet();
            e.on_message(WM_CLOSE, WPARAM(0), LPARAM(0));
            assert!(e.leaving && e.marks.len() == 1);
            e.quiet();
            // AltGr+Z types a letter on some keyboards.
            keys::hold(&[VK_CONTROL, VK_MENU]);
            e.on_message(WM_KEYDOWN, WPARAM(VK_Z.0 as usize), LPARAM(0));
            keys::hold(&[]);
            assert_eq!(e.marks.len(), 1);
            click(&mut e, Part::Undo);
            assert!(e.marks.is_empty() && e.shown.bgra == clean);
            assert!(e.gfx.is_some());
            // Asked twice it goes, and nothing holds it back.
            drag(&mut e, a, b);
            click(&mut e, Part::Close);
            click(&mut e, Part::Close);
            assert!(e.marks.is_empty());
        };
        std::thread::spawn(run).join().unwrap();
    }
}
