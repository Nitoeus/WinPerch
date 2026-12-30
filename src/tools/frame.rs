//! The window around a tool: glass body, title bar, moving, resizing, minimising.

use crate::gfx::{Color, Font, Gfx, Rect};
use crate::own::Own;
use crate::theme::{self, Theme};
use crate::{focus, image, log, measure, size, sys};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, Result};

/// Height of the title bar.
pub const BAR: f32 = 44.0;
/// Free space the window's own buttons need at the right of the title bar.
pub const BUTTONS: f32 = 3.0 * SIDE + 12.0;
const SIDE: f32 = 36.0;
const RADIUS: f32 = 16.0;
/// How close to the edge the window can be grabbed to resize it.
const EDGE: f32 = 6.0;
/// Longer titles are shortened.
const TITLE_W: f32 = 164.0;
const TITLE: Font = Font::new(125, 600);
/// Rebuilds the drawing surface after the graphics card was lost.
const T_REBUILD: usize = 90;
pub const WM_MOUSELEAVE: u32 = 0x02A3;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Button {
    Small,
    Large,
    Close,
}

/// Sides that follow the mouse; none: the whole window does.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Grip {
    left: bool,
    top: bool,
    right: bool,
    bottom: bool,
}

impl Grip {
    fn any(self) -> bool {
        self != Self::default()
    }

    fn cursor(self) -> windows::core::PCWSTR {
        match self {
            Grip { left: true, top: true, .. } | Grip { right: true, bottom: true, .. } => IDC_SIZENWSE,
            Grip { left: true, bottom: true, .. } | Grip { right: true, top: true, .. } => IDC_SIZENESW,
            Grip { left: true, .. } | Grip { right: true, .. } => IDC_SIZEWE,
            _ => IDC_SIZENS,
        }
    }
}

struct Held {
    grip: Grip,
    from: POINT,
    place: RECT,
}

/// Colour laid over the glass, by theme.
type Tint = Box<dyn Fn(&Theme) -> Color>;

pub struct Frame {
    pub hwnd: HWND,
    pub gfx: Option<Gfx>,
    /// Screen pixels per dip.
    pub scale: f32,
    pub size: (f32, f32),
    pub dirty: bool,
    /// The keyboard is here.
    pub active: bool,
    pub tint: Option<Tint>,
    /// Height of the part it is moved by.
    bar: f32,
    /// No title and no buttons of its own.
    bare: bool,
    title: String,
    /// Smallest size; None if the size is fixed.
    least: Option<(f32, f32)>,
    held: Option<Held>,
    down: Option<Button>,
    hover: Option<Button>,
    /// Place before it filled the screen.
    before: Option<RECT>,
    last_title: Option<Instant>,
}

impl Frame {
    /// Turns the window into an ordinary one, in the middle of the screen the cursor is on.
    pub fn new(hwnd: HWND, tool: Own, wanted: impl FnOnce((f32, f32)) -> (f32, f32), least: Option<(f32, f32)>) -> Result<Self> {
        let (work, scale) = screen(None);
        let room = ((work.right - work.left) as f32 / scale, (work.bottom - work.top) as f32 / scale);
        let mut size = wanted(room);
        if least.is_some() {
            size = (size.0.min(room.0), size.1.min(room.1));
        }
        let (w, h) = ((size.0 * scale).ceil() as i32, (size.1 * scale).ceil() as i32);
        // One that is larger than the screen begins at its top left: the title bar must be in reach.
        let (x, y) = (((work.left + work.right - w) / 2).max(work.left), ((work.top + work.bottom - h) / 2).max(work.top));
        unsafe {
            SetWindowLongW(hwnd, GWL_EXSTYLE, (WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP).0 as i32);
            SetWindowPos(hwnd, Some(HWND_NOTOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_FRAMECHANGED)?;
        }
        let mut f = Self { hwnd, scale, size, least, ..Self::empty() };
        f.name(tool.name());
        f.wear_icon(tool);
        f.build()?;
        Ok(f)
    }

    /// A small window with only a bar to move it by, at a place in screen pixels; it is brought onto a screen if that
    /// one is gone. The taskbar does not list it.
    pub fn small(hwnd: HWND, place: [i32; 4], bar: f32, least: (f32, f32)) -> Result<Self> {
        let [x, y, w, h] = place;
        let (work, scale) = unsafe { about(MonitorFromRect(&RECT { left: x, top: y, right: x + w, bottom: y + h }, MONITOR_DEFAULTTONEAREST)) };
        let (w, h) = (w.max((least.0 * scale) as i32), h.max((least.1 * scale) as i32));
        let (x, y) = (x.min(work.right - w).max(work.left), y.min(work.bottom - h).max(work.top));
        unsafe {
            SetWindowLongW(hwnd, GWL_EXSTYLE, (WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP).0 as i32);
            SetWindowPos(hwnd, Some(HWND_NOTOPMOST), x, y, w, h, SWP_NOACTIVATE | SWP_FRAMECHANGED)?;
        }
        let mut f = Self { hwnd, scale, size: (w as f32 / scale, h as f32 / scale), least: Some(least), bar, bare: true, ..Self::empty() };
        f.build()?;
        Ok(f)
    }

    /// Without a window: takes the place of a real one while that is being drawn.
    pub fn empty() -> Self {
        Self { hwnd: HWND::default(), gfx: None, scale: 1.0, size: (1.0, 1.0), dirty: true, active: false, tint: None, bar: BAR, bare: false, title: String::new(), least: None, held: None, down: None, hover: None, before: None, last_title: None }
    }

    /// Left, top, width and height in screen pixels.
    pub fn place(&self) -> [i32; 4] {
        let mut r = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut r);
        }
        [r.left, r.top, r.right - r.left, r.bottom - r.top]
    }

    pub fn keep_on_top(&self, on: bool) {
        unsafe {
            let _ = SetWindowPos(self.hwnd, Some(if on { HWND_TOPMOST } else { HWND_NOTOPMOST }), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }

    pub fn show(&self) {
        unsafe {
            let _ = ShowWindow(self.hwnd, SW_SHOW);
        }
        focus::bring(self.hwnd);
    }

    /// To the front, if it is not there: a question must be seen even if the window was minimised.
    pub fn come(&self) {
        if unsafe { IsWindowVisible(self.hwnd).as_bool() && (GetForegroundWindow() != self.hwnd || IsIconic(self.hwnd).as_bool()) } {
            focus::bring(self.hwnd);
        }
    }

    /// Text in the title bar, the dock's previews and Alt+Tab.
    pub fn name(&mut self, title: &str) {
        if self.title != title {
            self.title = title.into();
            self.dirty = true;
            unsafe {
                let _ = SetWindowTextW(self.hwnd, &HSTRING::from(title));
            }
        }
    }

    fn wear_icon(&self, tool: Own) {
        for (kind, side) in [(ICON_SMALL, 16.0), (ICON_BIG, 32.0)] {
            // The icon lives as long as the process.
            if let Some(Ok(icon)) = tool.icon((side * self.scale) as u32).map(|p| image::window_icon(&p)) {
                unsafe { SendMessageW(self.hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon.0 as isize))) };
            }
        }
    }

    fn pixels(&self) -> (u32, u32) {
        ((self.size.0 * self.scale).ceil() as u32, (self.size.1 * self.scale).ceil() as u32)
    }

    fn build(&mut self) -> Result<()> {
        // A window takes one composition target: the old one goes first.
        self.gfx = None;
        let (w, h) = self.pixels();
        self.gfx = Some(Gfx::new(self.hwnd, w, h, self.scale)?);
        self.dirty = true;
        Ok(())
    }

    fn rebuild_soon(&mut self) {
        self.gfx = None;
        unsafe { SetTimer(Some(self.hwnd), T_REBUILD, 200, None) };
    }

    pub fn close(&self) {
        unsafe {
            let _ = PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
    }

    /// Place of the mouse in the window.
    pub fn at(&self, lp: LPARAM) -> (f32, f32) {
        (lp.0 as i16 as f32 / self.scale, (lp.0 >> 16) as i16 as f32 / self.scale)
    }

    /// Same for messages that carry a place on the screen.
    pub fn at_screen(&self, lp: LPARAM) -> (f32, f32) {
        let mut p = POINT { x: lp.0 as i16 as i32, y: (lp.0 >> 16) as i16 as i32 };
        unsafe {
            let _ = ScreenToClient(self.hwnd, &mut p);
        }
        (p.x as f32 / self.scale, p.y as f32 / self.scale)
    }

    fn full(&self) -> bool {
        self.before.is_some()
    }

    fn buttons(&self) -> impl Iterator<Item = (Rect, Button)> {
        let right = self.size.0 - 8.0;
        let shown = [Button::Close, Button::Large, Button::Small].into_iter().filter(|b| !self.bare && (*b != Button::Large || self.least.is_some()));
        shown.enumerate().map(move |(i, b)| (Rect::new(right - SIDE * (i + 1) as f32, (BAR - 30.0) / 2.0, SIDE, 30.0), b)).collect::<Vec<_>>().into_iter()
    }

    fn button_at(&self, at: (f32, f32)) -> Option<Button> {
        self.buttons().find(|(r, _)| r.has(at.0, at.1)).map(|(_, b)| b)
    }

    fn grip_at(&self, (x, y): (f32, f32)) -> Grip {
        if self.least.is_none() || self.full() {
            return Grip::default();
        }
        Grip { left: x < EDGE, top: y < EDGE, right: x >= self.size.0 - EDGE, bottom: y >= self.size.1 - EDGE }
    }

    /// Handles what belongs to the window itself. True if the tool should not look at the message. `taken`: something
    /// of the tool's own is under the mouse.
    pub fn on(&mut self, msg: u32, wp: WPARAM, lp: LPARAM, taken: bool) -> bool {
        let at = self.at(lp);
        match msg {
            WM_LBUTTONDOWN => {
                // The shared window does not take focus on its own.
                self.come();
                unsafe { SetCapture(self.hwnd) };
                self.down = self.button_at(at);
                if self.down.is_some() {
                    return true;
                }
                let grip = self.grip_at(at);
                if !grip.any() && (at.1 >= self.bar || taken) {
                    return false;
                }
                self.take(grip);
                true
            }
            WM_MOUSEMOVE => {
                let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: self.hwnd, dwHoverTime: 0 };
                unsafe {
                    let _ = TrackMouseEvent(&mut t);
                }
                if self.held.is_some() {
                    self.follow();
                    return true;
                }
                self.over(self.button_at(at));
                let grip = self.grip_at(at);
                if grip.any() && wp.0 & 1 == 0 {
                    point(grip.cursor());
                    return true;
                }
                false
            }
            WM_MOUSELEAVE => {
                self.over(None);
                false
            }
            WM_LBUTTONUP => {
                let (held, down) = (self.held.take(), self.down.take());
                unsafe {
                    let _ = ReleaseCapture();
                }
                if let Some(b) = down.filter(|b| self.button_at(at) == Some(*b)) {
                    self.press(b);
                }
                held.is_some() || down.is_some()
            }
            WM_CAPTURECHANGED => {
                (self.held, self.down) = (None, None);
                false
            }
            WM_ACTIVATE => {
                self.active = wp.0 & 0xffff != WA_INACTIVE as usize;
                self.dirty = true;
                if self.active {
                    unsafe {
                        let _ = SetFocus(Some(self.hwnd));
                    }
                    // The theme may have been changed in WinPerch's settings meanwhile.
                    self.repaint();
                }
                true
            }
            WM_SETTINGCHANGE => {
                self.repaint();
                true
            }
            WM_DPICHANGED => {
                self.rescale((wp.0 & 0xffff) as f32 / 96.0, unsafe { (lp.0 as *const RECT).as_ref() });
                true
            }
            WM_TIMER if wp.0 == T_REBUILD => {
                if self.build().is_ok() {
                    unsafe {
                        let _ = KillTimer(Some(self.hwnd), T_REBUILD);
                    }
                }
                true
            }
            _ => false,
        }
    }

    fn repaint(&mut self) {
        size::load();
        self.dirty = true;
    }

    fn over(&mut self, b: Option<Button>) {
        self.dirty |= self.hover != b;
        self.hover = b;
    }

    fn take(&mut self, grip: Grip) {
        if !grip.any() {
            // The second click in a row on the title.
            let twice = self.last_title.replace(Instant::now()).is_some_and(|t| t.elapsed() < Duration::from_millis(400));
            if twice && self.least.is_some() && !self.bare {
                self.last_title = None;
                return self.fill_screen();
            }
            if self.full() {
                return;
            }
        }
        let (mut from, mut place) = (POINT::default(), RECT::default());
        unsafe {
            if GetCursorPos(&mut from).is_ok() && GetWindowRect(self.hwnd, &mut place).is_ok() {
                self.held = Some(Held { grip, from, place });
            }
        }
    }

    fn follow(&mut self) {
        let Some(h) = &self.held else { return };
        let mut now = POINT::default();
        if unsafe { GetCursorPos(&mut now) }.is_err() {
            return;
        }
        let by = (now.x - h.from.x, now.y - h.from.y);
        if !h.grip.any() {
            // Only the place: on another screen the size may have changed with its scale.
            unsafe {
                let _ = SetWindowPos(self.hwnd, None, h.place.left + by.0, h.place.top + by.1, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            return;
        }
        let least = self.least.unwrap_or_default();
        let r = pulled(h.place, h.grip, by, ((least.0 * self.scale) as i32, (least.1 * self.scale) as i32));
        self.put(r);
    }

    fn put(&mut self, r: RECT) {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        unsafe {
            if SetWindowPos(self.hwnd, None, r.left, r.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE).is_err() {
                return;
            }
        }
        self.size = (w as f32 / self.scale, h as f32 / self.scale);
        self.dirty = true;
        if self.gfx.as_mut().is_some_and(|g| g.resize(w as u32, h as u32).is_err()) {
            self.rebuild_soon();
        }
    }

    /// `wanted`: where Windows would put the window. Anywhere else it may fall back to the screen it comes from.
    fn rescale(&mut self, scale: f32, wanted: Option<&RECT>) {
        if scale <= 0.0 || scale == self.scale {
            return;
        }
        let mut now = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut now);
        }
        let r = *wanted.unwrap_or(&now);
        self.scale = scale;
        if self.full() {
            // It goes on filling the screen, which has another size in dips now.
            self.put(screen(Some(self.hwnd)).0);
        } else {
            let (w, h) = self.pixels();
            self.put(RECT { right: r.left + w as i32, bottom: r.top + h as i32, ..r });
        }
        if let Some(h) = &mut self.held {
            unsafe {
                let _ = GetCursorPos(&mut h.from);
                let _ = GetWindowRect(self.hwnd, &mut h.place);
            }
        }
        // The scale is built into the surface.
        if self.build().is_err() {
            self.rebuild_soon();
        }
    }

    fn fill_screen(&mut self) {
        let mut now = RECT::default();
        unsafe {
            let _ = GetWindowRect(self.hwnd, &mut now);
        }
        match self.before.take() {
            Some(r) => self.put(r),
            None => {
                self.before = Some(now);
                self.put(screen(Some(self.hwnd)).0);
            }
        }
    }

    fn press(&mut self, b: Button) {
        match b {
            Button::Small => unsafe {
                let _ = ShowWindowAsync(self.hwnd, SW_MINIMIZE);
            },
            Button::Large => self.fill_screen(),
            Button::Close => self.close(),
        }
    }

    /// Draws the window and lets the tool draw the rest, if anything changed.
    pub fn paint(&mut self, rest: impl FnOnce(&mut Gfx, &Theme, (f32, f32))) {
        if !std::mem::take(&mut self.dirty) {
            return;
        }
        let t = theme::theme(sys::dark_mode());
        let title = if self.bare { String::new() } else { self.title.clone() };
        let look = Look { size: self.size, title, tint: self.tint.as_ref().map(|f| f(&t)), full: self.full(), hover: self.hover, buttons: self.buttons().collect() };
        let Some(g) = &mut self.gfx else { return };
        g.begin();
        look.draw(g, &t);
        rest(g, &t, self.size);
        if let Err(e) = g.end() {
            log::line(&format!("a tool lost the graphics device, rebuilding: {e}"));
            self.rebuild_soon();
        }
    }
}

/// What the window itself looks like.
struct Look {
    size: (f32, f32),
    title: String,
    tint: Option<Color>,
    full: bool,
    hover: Option<Button>,
    buttons: Vec<(Rect, Button)>,
}

impl Look {
    fn draw(&self, g: &mut Gfx, t: &Theme) {
        let all = Rect::new(0.0, 0.0, self.size.0, self.size.1);
        let radius = if self.full { 0.0 } else { RADIUS };
        // Worked in for longer than the perch: more solid.
        let ground = theme::glass(t);
        g.body(all, radius, 0.0, Color(ground.0, ground.1, ground.2, ground.3.max(0.9)));
        if let Some(c) = self.tint {
            g.fill(all, radius, c);
        }
        g.text(&self.title, Rect::new(16.0, 0.0, (self.size.0 - BUTTONS - 16.0).min(TITLE_W), BAR), TITLE, t.ink);
        for (r, b) in &self.buttons {
            let over = self.hover == Some(*b);
            if over {
                g.fill(*r, measure::R_SMALL, if *b == Button::Close { t.late.a(0.9) } else { t.hover() });
            }
            let icon = match b {
                Button::Small => '\u{E921}',
                Button::Large if self.full => '\u{E923}',
                Button::Large => '\u{E922}',
                Button::Close => '\u{E8BB}',
            };
            g.icon(icon, *r, 100, if over && *b == Button::Close { t.surface } else { t.ink });
        }
    }
}

/// Draws the window as it would stand on the screen (look tests).
#[cfg(test)]
pub fn look(g: &mut Gfx, t: &Theme, size: (f32, f32), title: &str, sizable: bool) {
    let least = sizable.then_some((1.0, 1.0));
    let f = Frame { size, least, ..Frame::empty() };
    Look { size, title: title.into(), tint: None, full: false, hover: None, buttons: f.buttons().collect() }.draw(g, t);
}

/// The window with some sides moved, never smaller than `least`: the opposite side stays where it is.
fn pulled(r: RECT, grip: Grip, by: (i32, i32), least: (i32, i32)) -> RECT {
    let mut new = r;
    if grip.left {
        new.left = (r.left + by.0).min(r.right - least.0);
    }
    if grip.right {
        new.right = (r.right + by.0).max(r.left + least.0);
    }
    if grip.top {
        new.top = (r.top + by.1).min(r.bottom - least.1);
    }
    if grip.bottom {
        new.bottom = (r.bottom + by.1).max(r.top + least.1);
    }
    new
}

/// Shape of the mouse cursor until it moves again.
pub fn point(cursor: windows::core::PCWSTR) {
    unsafe {
        let _ = LoadCursorW(None, cursor).map(|c| SetCursor(Some(c)));
    }
}

/// Free area and scale of the window's screen, or of the one the cursor is on.
fn screen(of: Option<HWND>) -> (RECT, f32) {
    unsafe {
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        about(of.map_or_else(|| MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST), |h| MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)))
    }
}

/// Place for the `n`th small window of this size (in dips): down the right edge of the window's screen, each a little
/// further from the corner than the one before.
pub fn beside(of: HWND, size: (f32, f32), n: usize) -> [i32; 4] {
    let (work, scale) = screen(Some(of));
    let px = |v: f32| (v * scale) as i32;
    let step = px(34.0) * (n % 8) as i32;
    [work.right - px(size.0 + 24.0) - step, work.top + px(24.0) + step, px(size.0), px(size.1)]
}

fn about(monitor: HMONITOR) -> (RECT, f32) {
    unsafe {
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

    #[test]
    fn pulling_one_side_leaves_the_other_in_place() {
        let r = RECT { left: 100, top: 100, right: 500, bottom: 400 };
        let edges = |r: RECT| [r.left, r.top, r.right, r.bottom];
        let corner = Grip { right: true, bottom: true, ..Default::default() };
        assert_eq!(edges(pulled(r, corner, (50, -20), (200, 200))), [100, 100, 550, 380]);
        // It stops at the smallest size instead of moving the window.
        assert_eq!(edges(pulled(r, corner, (-900, -900), (200, 200))), [100, 100, 300, 300]);
        let left = Grip { left: true, top: true, ..Default::default() };
        assert_eq!(edges(pulled(r, left, (900, 900), (200, 200))), [300, 200, 500, 400]);
    }
}
