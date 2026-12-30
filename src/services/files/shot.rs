//! Screenshot: area, window or screen. Saved as PNG to the Pictures folder and put on the clipboard.
//! Selection is done over a frozen image of the screen.

use super::{duplicate, flash};
use crate::image::Pixels;
use crate::own::{self, Own};
use crate::service::{News, Outbox};
use crate::{apps, clips, editor, focus, i18n, image, log, packed, sides};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::SystemInformation::GetLocalTime;
use windows::Win32::System::WinRT::{RO_INIT_MULTITHREADED, RoInitialize};
use windows::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, SetFocus, VK_ESCAPE};
use windows::Win32::UI::Shell::{FOLDERID_Pictures, FOLDERID_Screenshots, KF_FLAG_CREATE, SHGetKnownFolderPath};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Error, PCWSTR, Result, w};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum What {
    Area,
    /// A single screen: its index in `sides::sorted`, 0 the main screen.
    Screen(usize),
    /// Like `Screen`, with a game or another full-screen program on it.
    Game(usize),
    /// All screens side by side.
    All,
}

/// Saved shot and its thumbnail.
#[derive(Clone)]
pub struct Shot {
    pub path: PathBuf,
    pub look: Arc<Pixels>,
    /// It is on the clipboard too.
    pub copied: bool,
}

/// Box the thumbnail fits in.
const LOOK: (u32, u32) = (680, 204);

static BUSY: AtomicBool = AtomicBool::new(false);

/// Takes the shot; always sends a `News::Shot` at the end. False if one is being taken, here or in another of our programs.
pub fn start(what: What, out: Outbox) -> bool {
    on_own_thread("screenshot", out, move |owner| take(what, owner), News::Shot)
}

/// Runs something that looks at the screen; `news` tells how it ended. Only one at a time: false if another is running.
pub(super) fn on_own_thread<T: 'static>(name: &'static str, out: Outbox, work: impl FnOnce(isize) -> Result<Option<T>> + Send + 'static, news: fn(std::result::Result<Option<T>, ()>) -> News) -> bool {
    if choosing() || BUSY.swap(true, Ordering::SeqCst) {
        return false;
    }
    let work = move || {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        // The perch was hidden so it does not appear in the shot; waits for the screen to refresh.
        std::thread::sleep(Duration::from_millis(80));
        let done = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| work(out.hwnd)));
        BUSY.store(false, Ordering::SeqCst);
        let done = match done {
            Ok(Ok(t)) => Ok(t),
            Ok(Err(e)) => {
                log::line(&format!("{name} failed: {e}"));
                Err(())
            }
            Err(_) => Err(()),
        };
        out.send(news(done));
    };
    std::thread::Builder::new().name(name.into()).spawn(work).inspect_err(|_| BUSY.store(false, Ordering::SeqCst)).is_ok()
}

/// None if cancelled.
fn take(what: What, owner: isize) -> Result<Option<Shot>> {
    let all = whole();
    let main = sides::screens().into_iter().find(|s| s.main).map_or(all, |s| s.rect);
    let (canvas, part) = match what {
        What::Screen(i) | What::Game(i) => {
            // The main screen is not taken in place of a screen removed meanwhile.
            let r = sides::sorted().get(i).map(|s| s.rect).ok_or_else(|| Error::new(E_FAIL, "no such screen"))?;
            let from_card = || duplicate::grab(r).inspect_err(|e| log::line(&format!("the graphics card gave no picture, copying the screen: {e}"))).ok();
            let card = if matches!(what, What::Game(_)) { from_card().filter(|c| !c.is_black()) } else { None };
            (card.map_or_else(|| Canvas::grab(r), Ok)?, r)
        }
        What::All => (Canvas::grab(all)?, all),
        What::Area => {
            let canvas = Canvas::grab(all)?;
            match choose(&canvas, main)? {
                Some(r) => (canvas, r),
                None => return Ok(None),
            }
        }
    };
    let (w, h, px) = canvas.cut(part);
    drop(canvas);
    let shot = keep(&folder(), &name(), owner, w, h, &px)?;
    flash::show(if what == What::All { sides::screens().into_iter().map(|s| s.rect).collect() } else { vec![part] });
    Ok(Some(shot))
}

/// Puts it on the clipboard and saves it as a new file. Where `dir` cannot be written to, as when Windows guards the
/// folder, another one is taken: what was on the screen does not come back.
pub fn keep(dir: &Path, stem: &str, owner: isize, w: u32, h: u32, px: &[u8]) -> Result<Shot> {
    let copied = copy(owner, w, h, px);
    let path = save_somewhere(&[dir.into(), folder(), std::env::temp_dir()], stem, &packed::encode_png(w, h, px)?)?;
    Ok(Shot { path, look: small(w, h, px, LOOK), copied })
}

pub(super) fn whole() -> RECT {
    let m = |i| unsafe { GetSystemMetrics(i) };
    let (left, top) = (m(SM_XVIRTUALSCREEN), m(SM_YVIRTUALSCREEN));
    RECT { left, top, right: left + m(SM_CXVIRTUALSCREEN), bottom: top + m(SM_CYVIRTUALSCREEN) }
}

/// Image in memory: top to bottom, per pixel blue, green, red and an empty byte.
pub(super) struct Canvas {
    pub(super) dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    /// Its place on screen.
    pub(super) at: RECT,
}

impl Drop for Canvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bitmap.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

fn header(w: i32, h: i32) -> BITMAPINFOHEADER {
    BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB.0, ..Default::default() }
}

impl Canvas {
    pub(super) fn new(at: RECT) -> Result<Self> {
        let info = BITMAPINFO { bmiHeader: header(at.right - at.left, at.top - at.bottom), ..Default::default() };
        unsafe {
            let dc = CreateCompatibleDC(None);
            let mut bits = std::ptr::null_mut();
            match CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0) {
                Ok(bitmap) => Ok(Self { dc, bitmap, old: SelectObject(dc, bitmap.into()), bits: bits as _, at }),
                Err(e) => {
                    let _ = DeleteDC(dc);
                    Err(e)
                }
            }
        }
    }

    /// Current image of the screen within `at`.
    pub(super) fn grab(at: RECT) -> Result<Self> {
        let c = Self::new(at)?;
        unsafe {
            let screen = GetDC(None);
            let done = BitBlt(c.dc, 0, 0, at.right - at.left, at.bottom - at.top, Some(screen), at.left, at.top, SRCCOPY | CAPTUREBLT);
            ReleaseDC(None, screen);
            let _ = GdiFlush();
            done.map(|_| c)
        }
    }

    pub(super) fn pixels(&self) -> &[u8] {
        let n = (self.at.right - self.at.left) as usize * (self.at.bottom - self.at.top) as usize * 4;
        // SAFETY: the bitmap was created at this size and lives as long as `self`.
        unsafe { std::slice::from_raw_parts(self.bits, n) }
    }

    pub(super) fn pixels_mut(&mut self) -> &mut [u8] {
        let n = self.pixels().len();
        // SAFETY: as in `pixels`; `self` is borrowed alone.
        unsafe { std::slice::from_raw_parts_mut(self.bits, n) }
    }

    pub(super) fn is_black(&self) -> bool {
        self.pixels().chunks_exact(4).all(|p| p[..3] == [0; 3])
    }

    /// Dark copy kept behind during selection.
    fn dimmed(&self) -> Result<Self> {
        let c = Self::new(self.at)?;
        // SAFETY: both images are the same size; nobody else sees the new one.
        let to = unsafe { std::slice::from_raw_parts_mut(c.bits, self.pixels().len()) };
        to.iter_mut().zip(self.pixels()).for_each(|(t, f)| *t = (*f as u16 * 115 / 255) as u8);
        Ok(c)
    }

    /// The part inside `r`; the fourth byte becomes opaque.
    pub(super) fn cut(&self, r: RECT) -> (u32, u32, Vec<u8>) {
        let r = both(r, self.at);
        let (w, h) = ((r.right - r.left).max(0) as usize, (r.bottom - r.top).max(0) as usize);
        let row = (self.at.right - self.at.left) as usize * 4;
        let first = (r.top - self.at.top) as usize * row + (r.left - self.at.left) as usize * 4;
        let mut px: Vec<u8> = (0..h).flat_map(|y| &self.pixels()[first + y * row..][..w * 4]).copied().collect();
        px.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        (w as u32, h as u32, px)
    }
}

/// Intersection of two areas.
pub(super) fn both(a: RECT, b: RECT) -> RECT {
    RECT { left: a.left.max(b.left), top: a.top.max(b.top), right: a.right.min(b.right), bottom: a.bottom.min(b.bottom) }
}

/// "Pictures\Screenshots"
pub fn folder() -> PathBuf {
    let known = |id| unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_CREATE, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as _));
        s.map(PathBuf::from)
    };
    known(&FOLDERID_Screenshots).or_else(|| known(&FOLDERID_Pictures)).unwrap_or_else(std::env::temp_dir)
}

fn name() -> String {
    let t = unsafe { GetLocalTime() };
    format!("WinPerch {:04}-{:02}-{:02} {:02}.{:02}.{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond)
}

/// In the first of the folders that takes it.
fn save_somewhere(dirs: &[PathBuf], stem: &str, png: &[u8]) -> Result<PathBuf> {
    let mut failed = Error::from_hresult(E_FAIL);
    for dir in dirs {
        match save(dir, stem, png) {
            Ok(path) => return Ok(path),
            Err(e) => {
                log::line(&format!("could not save a picture in {}: {e}", dir.display()));
                failed = e;
            }
        }
    }
    Err(failed)
}

fn save(dir: &Path, stem: &str, png: &[u8]) -> Result<PathBuf> {
    // A second shot in the same second does not overwrite the previous one.
    let names = (1..1000).map(|n| dir.join(if n == 1 { format!("{stem}.png") } else { format!("{stem} ({n}).png") }));
    let path = names.into_iter().find(|p| !p.exists()).unwrap_or_else(|| dir.join("WinPerch.png"));
    if let Err(e) = std::fs::write(&path, png) {
        // No half file must remain.
        let _ = std::fs::remove_file(&path);
        return Err(Error::new(E_FAIL, e.to_string()));
    }
    Ok(path)
}

/// Puts it on the clipboard so it can be pasted with Ctrl+V. False if another app keeps holding that.
fn copy(owner: isize, w: u32, h: u32, px: &[u8]) -> bool {
    let done = clips::give(owner, &[clips::picture(w, h, px)]);
    if !done {
        log::line("a picture was not copied: the clipboard is in use");
    }
    done
}

/// Small version that fits `room`: each pixel is the average of the area it covers.
pub fn small(w: u32, h: u32, px: &[u8], room: (u32, u32)) -> Arc<Pixels> {
    let (sw, sh) = image::fit((w, h), room);
    let span = |i: u32, n: u32, from: u32| (i * from / n)..((i + 1) * from / n).max(i * from / n + 1).min(from);
    let mut out = Vec::with_capacity((sw * sh * 4) as usize);
    for y in 0..sh {
        for x in 0..sw {
            let (mut sum, mut n) = ([0u32; 3], 0);
            for row in span(y, sh, h) {
                for col in span(x, sw, w) {
                    let p = &px[((row * w + col) * 4) as usize..][..3];
                    (0..3).for_each(|i| sum[i] += p[i] as u32);
                    n += 1;
                }
            }
            out.extend([(sum[0] / n) as u8, (sum[1] / n) as u8, (sum[2] / n) as u8, 255]);
        }
    }
    Pixels::new(sw, sh, out)
}

struct Pick {
    bright: *const Canvas,
    dim: Canvas,
    main: RECT,
    /// Clickable windows, topmost first.
    windows: Vec<RECT>,
    from: Option<POINT>,
    now: POINT,
    active: bool,
    done: Option<RECT>,
}

thread_local!(static PICK: RefCell<Option<Pick>> = const { RefCell::new(None) });

/// A cursor that moves this little is a click, not a drag.
const STILL: i32 = 5;
const LINE: i32 = 2;

impl Pick {
    /// Currently selected area, in screen coordinates.
    fn area(&self) -> Option<RECT> {
        if let Some(f) = self.from {
            if self.dragging() {
                // The pixels at both ends belong to it.
                return Some(RECT { left: f.x.min(self.now.x), top: f.y.min(self.now.y), right: f.x.max(self.now.x) + 1, bottom: f.y.max(self.now.y) + 1 });
            }
        }
        self.windows.iter().find(|r| unsafe { PtInRect(*r, self.now) }.as_bool()).copied()
    }

    fn dragging(&self) -> bool {
        self.from.is_some_and(|f| (f.x - self.now.x).abs() > STILL || (f.y - self.now.y).abs() > STILL)
    }
}

/// Where the label showing the selection size goes: below it, inside if it does not fit.
fn tag(r: RECT, screen: RECT) -> RECT {
    let top = if r.bottom + 34 <= screen.bottom { r.bottom + 6 } else { r.bottom - 34 };
    let left = r.left.min(screen.right - 130);
    RECT { left, top, right: left + 130, bottom: top + 28 }
}

fn hint(main: RECT) -> RECT {
    let x = (main.left + main.right) / 2;
    RECT { left: x - 250, top: main.top + 60, right: x + 250, bottom: main.top + 100 }
}

const CLASS: PCWSTR = w!("WinPerch.Selection");

/// Is the selection window or the colour picker open? The perch and dock do not go above it meanwhile.
pub fn choosing() -> bool {
    [CLASS, super::picker::CLASS].into_iter().any(|c| unsafe { FindWindowW(c, None) }.is_ok())
}

/// Lets the user choose the area.
fn choose(bright: &Canvas, main: RECT) -> Result<Option<RECT>> {
    let at = bright.at;
    let mut now = POINT::default();
    unsafe {
        let _ = GetCursorPos(&mut now);
        PICK.set(Some(Pick { bright, dim: bright.dimmed()?, main, windows: windows_on(at), from: None, now, active: false, done: None }));
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_CROSS)?, ..Default::default() });
        let made = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, CLASS, w!("WinPerch"), WS_POPUP, at.left, at.top, at.right - at.left, at.bottom - at.top, None, None, Some(module), None);
        let hwnd = match made {
            Ok(h) => h,
            Err(e) => {
                PICK.set(None);
                return Err(e);
            }
        };
        let _ = ShowWindow(hwnd, SW_SHOW);
        // A key heard by the supervisor does not give this process the right to come forward on its own.
        focus::bring(hwnd);
        let _ = SetFocus(Some(hwnd));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        // The window closed; `bright` is still there.
        Ok(PICK.take().and_then(|p| p.done).map(|r| both(r, at)).filter(|r| r.right > r.left && r.bottom > r.top))
    }
}

/// Can the user mean a window of this class by a click? Not the desktop, nor the dock, the perch and what belongs to
/// them: those reach further than what is seen of them. Our own programs are windows like any other.
fn is_target(class: &str) -> bool {
    let ours = || Own::of_class(class).is_some() || [own::STICKY, editor::CLASS].into_iter().any(|c| unsafe { c.to_string() }.is_ok_and(|c| c == class));
    !matches!(class, "Progman" | "WorkerW") && (!class.starts_with("WinPerch.") || ours())
}

/// Positions of the windows visible on screen, without invisible borders and shadows.
fn windows_on(screen: RECT) -> Vec<RECT> {
    extern "system" fn add(h: HWND, all: LPARAM) -> BOOL {
        unsafe { (*(all.0 as *mut Vec<HWND>)).push(h) };
        true.into()
    }
    let mut all: Vec<HWND> = Vec::new();
    unsafe {
        let _ = EnumWindows(Some(add), LPARAM(&mut all as *mut _ as isize));
    }
    let place = |h: HWND| unsafe {
        let (mut hidden, mut cloaked, mut r) = (0, 0u32, RECT::default());
        // One that keeps out of pictures is not in this one either.
        let _ = GetWindowDisplayAffinity(h, &mut hidden);
        let style = WINDOW_EX_STYLE(GetWindowLongW(h, GWL_EXSTYLE) as u32);
        if hidden == WDA_EXCLUDEFROMCAPTURE.0 || !is_target(&apps::class_of(h)) || !IsWindowVisible(h).as_bool() || IsIconic(h).as_bool() || style.contains(WS_EX_TRANSPARENT) {
            return None;
        }
        let _ = DwmGetWindowAttribute(h, DWMWA_CLOAKED, &mut cloaked as *mut _ as _, 4);
        DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS, &mut r as *mut _ as _, size_of::<RECT>() as u32).ok()?;
        let r = both(r, screen);
        (cloaked == 0 && r.right - r.left > 20 && r.bottom - r.top > 20).then_some(r)
    };
    let mut out: Vec<RECT> = all.into_iter().filter_map(place).collect();
    // Clicking where there is no window takes that screen.
    out.extend(sides::screens().into_iter().map(|s| s.rect));
    out
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let finish = |r: Option<RECT>| {
            PICK.with_borrow_mut(|p| p.iter_mut().for_each(|p| p.done = r));
            let _ = ReleaseCapture();
            let _ = DestroyWindow(hwnd);
        };
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                PICK.with_borrow(|p| p.iter().for_each(|p| paint(dc, p, ps.rcPaint)));
                let _ = EndPaint(hwnd, &ps);
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN => PICK.with_borrow_mut(|p| {
                let Some(p) = p else { return };
                let (before, dragged) = (p.area(), p.dragging());
                p.now = POINT { x: lp.0 as i16 as i32 + p.dim.at.left, y: (lp.0 >> 16) as i16 as i32 + p.dim.at.top };
                if msg == WM_LBUTTONDOWN {
                    p.from = Some(p.now);
                    SetCapture(hwnd);
                }
                let after = p.area();
                if before != after {
                    let stale = |r: RECT| {
                        let t = tag(r, p.dim.at);
                        let all = RECT { left: r.left.min(t.left), top: r.top.min(t.top), right: r.right.max(t.right), bottom: r.bottom.max(t.bottom) };
                        let _ = InvalidateRect(Some(hwnd), Some(&shift(all, p.dim.at)), false);
                    };
                    before.into_iter().chain(after).for_each(stale);
                }
                if dragged != p.dragging() {
                    let _ = InvalidateRect(Some(hwnd), Some(&shift(hint(p.main), p.dim.at)), false);
                }
            }),
            WM_LBUTTONUP => {
                let picked = PICK.with_borrow_mut(|p| {
                    let p = p.as_mut().filter(|p| p.from.is_some())?;
                    let area = p.area();
                    // There is nothing to select in the gap between screens; the selection goes on.
                    p.from = None;
                    area
                });
                if picked.is_some() {
                    finish(picked);
                }
            }
            WM_RBUTTONUP => finish(None),
            WM_KEYDOWN if wp.0 == VK_ESCAPE.0 as usize => finish(None),
            WM_ACTIVATE => {
                // Switching to another program does not leave it stuck over the screen.
                let on = wp.0 & 0xffff != WA_INACTIVE as usize;
                let was = PICK.with_borrow_mut(|p| p.as_mut().is_some_and(|p| std::mem::replace(&mut p.active, on)));
                if was && !on && IsWindowVisible(hwnd).as_bool() {
                    let _ = PostMessageW(Some(hwnd), WM_RBUTTONUP, WPARAM(0), LPARAM(0));
                }
            }
            WM_DESTROY => PostQuitMessage(0),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        LRESULT(0)
    }
}

/// From screen position to position inside the window.
pub(super) fn shift(r: RECT, screen: RECT) -> RECT {
    RECT { left: r.left - screen.left, top: r.top - screen.top, right: r.right - screen.left, bottom: r.bottom - screen.top }
}

/// Only `clip` is refreshed; composed in memory first so it does not flicker.
fn paint(dc: HDC, p: &Pick, clip: RECT) {
    let (w, h) = (clip.right - clip.left, clip.bottom - clip.top);
    if w <= 0 || h <= 0 {
        return;
    }
    let Ok(back) = Canvas::new(RECT { left: 0, top: 0, right: w, bottom: h }) else { return };
    // SAFETY: image that lives until `choose` ends.
    let bright = unsafe { &*p.bright };
    let put = |from: &Canvas, r: RECT| {
        let r = both(r, clip);
        if r.right > r.left && r.bottom > r.top {
            unsafe {
                let _ = BitBlt(back.dc, r.left - clip.left, r.top - clip.top, r.right - r.left, r.bottom - r.top, Some(from.dc), r.left, r.top, SRCCOPY);
            }
        }
    };
    let local = |r: RECT| shift(shift(r, p.dim.at), clip);
    put(&p.dim, clip);
    if let Some(r) = p.area() {
        put(bright, shift(r, p.dim.at));
        let l = local(r);
        for side in [
            RECT { bottom: l.top + LINE, ..l },
            RECT { top: l.bottom - LINE, ..l },
            RECT { right: l.left + LINE, ..l },
            RECT { left: l.right - LINE, ..l },
        ] {
            fill(back.dc, side, 0x00FF_FFFF);
        }
        write(back.dc, local(tag(r, p.dim.at)), &format!("{} × {}", r.right - r.left, r.bottom - r.top));
    }
    if !p.dragging() {
        write(back.dc, local(hint(p.main)), i18n::t("files.shot.drag_area_click_window"));
    }
    unsafe {
        let _ = BitBlt(dc, clip.left, clip.top, w, h, Some(back.dc), 0, 0, SRCCOPY);
    }
}

pub(super) fn fill(dc: HDC, r: RECT, color: u32) {
    unsafe {
        let brush = CreateSolidBrush(COLORREF(color));
        FillRect(dc, &r, brush);
        let _ = DeleteObject(brush.into());
    }
}

/// Text centred in a dark box.
pub(super) fn write(dc: HDC, mut r: RECT, text: &str) {
    fill(dc, r, 0x001E_1C1C);
    unsafe {
        let font = CreateFontW(-15, 0, 0, 0, 500, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
        let old = SelectObject(dc, font.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, COLORREF(0x00FF_FFFF));
        let mut text: Vec<u16> = text.encode_utf16().collect();
        DrawTextW(dc, &mut text, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, old);
        let _ = DeleteObject(font.into());
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};

    /// Image with each pixel coloured by its position.
    pub(in crate::services::files) fn canvas(at: RECT) -> Canvas {
        let c = Canvas::new(at).unwrap();
        let n = ((at.right - at.left) * (at.bottom - at.top)) as usize;
        let px = unsafe { std::slice::from_raw_parts_mut(c.bits, n * 4) };
        for (i, p) in px.chunks_exact_mut(4).enumerate() {
            p.copy_from_slice(&[(i as i32 % (at.right - at.left)) as u8, (i as i32 / (at.right - at.left)) as u8, 200, 0]);
        }
        c
    }

    /// Black text on white, for reading and for looks.
    pub fn sign(text: &str) -> (u32, u32, Vec<u8>) {
        let r = rect(0, 0, 500, 70);
        let c = Canvas::new(r).unwrap();
        fill(c.dc, r, 0x00FF_FFFF);
        unsafe {
            let font = CreateFontW(-36, 0, 0, 0, 500, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, w!("Segoe UI"));
            let old = SelectObject(c.dc, font.into());
            SetBkMode(c.dc, TRANSPARENT);
            DrawTextW(c.dc, &mut text.encode_utf16().collect::<Vec<_>>(), &mut { r }, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(c.dc, old);
            let _ = DeleteObject(font.into());
            let _ = GdiFlush();
        }
        c.cut(r)
    }

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }

    #[test]
    fn the_right_part_is_cut_and_saved() {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        // The left screen's position may be negative; the part outside the screen is dropped.
        let c = canvas(rect(-100, -50, 100, 70));
        let (w, h, px) = c.cut(rect(-90, -40, -50, 500));
        assert_eq!((w, h, &px[..4], &px[px.len() - 4..]), (40, 110, &[10, 10, 200, 255][..], &[49, 119, 200, 255][..]));
        let dir = std::env::temp_dir().join(format!("winperch-shot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let png = packed::encode_png(w, h, &px).unwrap();
        let (a, b) = (save(&dir, "ekran", &png).unwrap(), save(&dir, "ekran", &png).unwrap());
        assert!(a != b && std::fs::read(&a).unwrap().starts_with(b"\x89PNG"));
        // A folder that cannot be written to does not cost the picture.
        assert!(save(&dir.join("yok"), "ekran", &png).is_err());
        let c_ = save_somewhere(&[dir.join("yok"), dir.clone()], "ekran", &png).unwrap();
        assert!(c_ != a && c_ != b && c_.parent() == Some(&dir) && std::fs::read(&c_).unwrap() == png);
        assert!(save_somewhere(&[dir.join("yok")], "ekran", &png).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(c.dimmed().unwrap().cut(rect(0, 0, 1, 1)).2[..3], [45, 22, 90]);
    }

    #[test]
    fn dragging_picks_an_area_and_a_click_picks_a_window() {
        let c = canvas(rect(0, 0, 400, 300));
        let mut p = Pick { bright: &c, dim: c.dimmed().unwrap(), main: c.at, windows: vec![rect(50, 50, 150, 150), c.at], from: None, now: POINT { x: 60, y: 60 }, active: false, done: None };
        assert_eq!(p.area(), Some(rect(50, 50, 150, 150)));
        p.from = Some(POINT { x: 58, y: 62 });
        assert!(p.area() == Some(rect(50, 50, 150, 150)) && !p.dragging());
        p.now = POINT { x: 20, y: 100 };
        // From the pixel pressed on to the one let go on.
        assert_eq!((p.area(), p.dragging()), (Some(rect(20, 62, 59, 101)), true));
        (p.from, p.now) = (Some(POINT { x: 0, y: 0 }), POINT { x: 399, y: 299 });
        assert_eq!(p.area(), Some(c.at));
        // The label does not overflow the bottom and right of the screen.
        let t = tag(rect(350, 200, 399, 299), c.at);
        assert!(t.right <= 400 && t.bottom <= 300);
    }

    #[test]
    fn a_click_means_a_program_not_the_dock() {
        for yes in ["Notepad", "WinPerch.Paint", "WinPerch.Notes", "WinPerch.TextFile", "WinPerch.Note", "WinPerch.Editor", "Shell_TrayWnd"] {
            assert!(is_target(yes), "{yes}");
        }
        for no in ["Progman", "WorkerW", "WinPerch.Dock", "WinPerch.SideDock", "WinPerch.Perch", "WinPerch.SidePerch", "WinPerch.Shadow", "WinPerch.Preview", "WinPerch.ContextMenu"] {
            assert!(!is_target(no), "{no}");
        }
    }

    #[test]
    fn the_small_one_keeps_its_shape() {
        let px = vec![90u8; 1920 * 1080 * 4];
        let s = small(1920, 1080, &px, LOOK);
        assert_eq!((s.w, s.h, s.bgra.len(), &s.bgra[..4]), (362, 204, 362 * 204 * 4, &[90, 90, 90, 255][..]));
        assert_eq!((small(3, 2, &px, LOOK).w, small(5000, 1, &px, LOOK).h), (3, 1));
    }

    /// Selection window and clipboard; run only on a window station separate from the user's.
    #[test]
    #[ignore = "changes the clipboard"]
    fn selection_and_clipboard() {
        if std::env::var_os("WINPERCH_SEPARATE_DESKTOP").is_none() {
            return;
        }
        let c = canvas(whole());
        let at = c.at;
        let act = |all: Vec<(u32, usize, i32, i32)>| {
            let hand = std::thread::spawn(move || unsafe {
                let h = (0..100).find_map(|_| {
                    std::thread::sleep(Duration::from_millis(50));
                    FindWindowW(w!("WinPerch.Selection"), None).ok()
                });
                let h = h.expect("selection window did not open");
                std::thread::sleep(Duration::from_millis(200));
                for (msg, key, x, y) in all {
                    PostMessageW(Some(h), msg, WPARAM(key), LPARAM((x | y << 16) as isize)).unwrap();
                    std::thread::sleep(Duration::from_millis(40));
                }
            });
            let r = choose(&c, at).unwrap();
            hand.join().unwrap();
            r
        };
        let drag = act(vec![(WM_MOUSEMOVE, 0, 300, 200), (WM_LBUTTONDOWN, 1, 300, 200), (WM_MOUSEMOVE, 1, 150, 260), (WM_LBUTTONUP, 0, 150, 260)]);
        assert_eq!(drag, Some(rect(at.left + 150, at.top + 200, at.left + 301, at.top + 261)));
        assert_eq!(act(vec![(WM_LBUTTONDOWN, 1, 300, 200), (WM_KEYDOWN, VK_ESCAPE.0 as usize, 0, 0)]), None);
        assert_eq!(act(vec![(WM_LBUTTONDOWN, 1, 300, 200), (WM_RBUTTONUP, 0, 0, 0)]), None);
        let (x, y) = (30 - at.left, 300 - at.top);
        assert!(act(vec![(WM_LBUTTONUP, 0, x, y), (WM_LBUTTONDOWN, 1, x, y), (WM_LBUTTONUP, 0, x, y)]).is_some());

        let (w, h, px) = c.cut(drag.unwrap());
        unsafe {
            let owner = CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!(""), WS_POPUP, 0, 0, 1, 1, None, None, None, None).unwrap();
            assert!(copy(owner.0 as isize, w, h, &px));
            OpenClipboard(Some(owner)).unwrap();
            let memory = HGLOBAL(GetClipboardData(8).unwrap().0);
            let p = GlobalLock(memory) as *const u8;
            let all = std::slice::from_raw_parts(p, 40 + px.len());
            assert_eq!(all[4..12], [(w as i32).to_le_bytes(), (h as i32).to_le_bytes()].concat());
            // The first row is the image's last row.
            let row = w as usize * 4;
            assert_eq!(all[40..40 + row], px[px.len() - row..]);
            let _ = GlobalUnlock(memory);
            CloseClipboard().unwrap();
        }
    }

    /// How the selection screen looks, with a made-up image: target/screens/selection.png
    #[test]
    #[ignore = "writes images into target/screens"]
    fn selection_screen() {
        unsafe {
            let _ = RoInitialize(RO_INIT_MULTITHREADED);
        }
        let c = canvas(rect(0, 0, 1000, 500));
        let p = Pick { bright: &c, dim: c.dimmed().unwrap(), main: c.at, windows: vec![rect(200, 150, 700, 400)], from: None, now: POINT { x: 300, y: 200 }, active: false, done: None };
        let to = Canvas::new(c.at).unwrap();
        paint(to.dc, &p, rect(0, 0, 1000, 500));
        unsafe {
            let _ = GdiFlush();
        }
        let (w, h, px) = to.cut(to.at);
        std::fs::create_dir_all("target/screens").unwrap();
        let _ = std::fs::remove_file("target/screens/selection.png");
        save(Path::new("target/screens"), "selection", &packed::encode_png(w, h, &px).unwrap()).unwrap();
    }
}
