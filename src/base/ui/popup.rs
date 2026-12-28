//! Context menu: same glass as the panels, in its own window. `ask` waits until something is chosen or
//! cancelled; meanwhile news for its owner is queued in `window`.

use crate::gfx::{Align, Font, Gfx, Rect};
use crate::image::Pixels;
use crate::shadow::{Cast, DROP, REACH};
use crate::theme::{self, Theme};
use crate::window::{WM_SETTINGS, WM_START};
use crate::flow::Flow;
use crate::{glide, log, measure, plate, sys};
use std::cell::RefCell;
use std::sync::Arc;
use std::time::Instant;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

const CLASS: PCWSTR = w!("WinPerch.ContextMenu");
const PAD: f32 = 6.0;
const ITEM: f32 = 34.0;
const TITLE: f32 = 26.0;
const LINE: f32 = 9.0;
const WIDTH: (f32, f32) = (210.0, 340.0);
const RADIUS: f32 = measure::R_LARGE;
/// Room the shadow fits in.
const AROUND: f32 = REACH + DROP;
/// Minimum gap left to the screen edge.
const EDGE: f32 = 8.0;

const TEXT: Font = measure::BODY;
const STRONG: Font = measure::HEADING;
const SMALL: Font = measure::TINY;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Item,
    Line,
    Title,
    /// Opens the submenu.
    More,
    /// Goes back from the submenu.
    Back,
}

pub struct Row {
    kind: Kind,
    id: usize,
    icon: char,
    picture: Option<Arc<Pixels>>,
    text: String,
    /// Faint text on the right.
    note: String,
    on: bool,
    sub: Vec<Row>,
}

impl Row {
    fn make(kind: Kind, id: usize, icon: char, text: &str) -> Self {
        let text = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        Self { kind, id, icon, picture: None, text, note: String::new(), on: false, sub: Vec::new() }
    }

    /// `id` cannot be 0: 0 means cancelled.
    pub fn new(id: usize, icon: char, text: &str) -> Self {
        Self::make(Kind::Item, id, icon, text)
    }

    pub fn line() -> Self {
        Self::make(Kind::Line, 0, ' ', "")
    }

    pub fn title(text: &str) -> Self {
        Self::make(Kind::Title, 0, ' ', text)
    }

    pub fn more(icon: char, text: &str, mut sub: Vec<Row>) -> Self {
        sub.insert(0, Self::line());
        sub.insert(0, Self::make(Kind::Back, 0, '\u{E76B}', text));
        Self { sub, ..Self::make(Kind::More, 0, icon, text) }
    }

    /// Image instead of an icon.
    pub fn picture(self, picture: Option<Arc<Pixels>>) -> Self {
        Self { picture, ..self }
    }

    pub fn note(self, note: &str) -> Self {
        Self { note: note.into(), ..self }
    }

    pub fn on(self, on: bool) -> Self {
        Self { on, ..self }
    }

    fn h(&self) -> f32 {
        match self.kind {
            Kind::Line => LINE,
            Kind::Title => TITLE,
            _ => ITEM,
        }
    }

    fn picks(&self) -> bool {
        !matches!(self.kind, Kind::Line | Kind::Title)
    }
}

/// Where the menu opens, in screen pixels.
#[derive(Clone, Copy)]
pub enum Spot {
    /// Above this point, centred on it.
    Above(POINT),
    /// Its corner is at this point; does not open towards a side where it does not fit.
    At(POINT),
}

impl Spot {
    pub fn cursor() -> Self {
        let mut p = POINT::default();
        unsafe {
            let _ = GetCursorPos(&mut p);
        }
        Self::At(p)
    }
}

fn height(rows: &[Row]) -> f32 {
    rows.iter().map(Row::h).sum::<f32>() + 2.0 * PAD
}

enum Did {
    Nothing,
    Picked(usize),
    Closed,
}

struct Menu {
    rows: Vec<Row>,
    /// Row of the open submenu.
    open: Option<usize>,
    hover: Option<usize>,
    /// The hidden part scrolled off the top.
    top: f32,
    w: f32,
    /// Height of the longest page that fits on screen.
    tall: f32,
    /// Bottom edge fixed, opens upwards.
    up: bool,
    /// Opening, 0..1.
    grown: f32,
}

impl Menu {
    fn new(rows: Vec<Row>) -> Self {
        Self { rows, open: None, hover: None, top: 0.0, w: WIDTH.0, tall: 0.0, up: false, grown: 1.0 }
    }

    fn page(&self) -> &[Row] {
        self.open.map_or(&self.rows, |i| &self.rows[i].sub)
    }

    fn tallest(&self) -> f32 {
        self.rows.iter().filter(|r| r.kind == Kind::More).map(|r| height(&r.sub)).fold(height(&self.rows), f32::max)
    }

    fn measure(&self, g: &mut Gfx) -> f32 {
        let all = self.rows.iter().chain(self.rows.iter().flat_map(|r| &r.sub));
        let widest = all.map(|r| {
            let note = if r.note.is_empty() { 0.0 } else { g.width(&r.note, SMALL) + 18.0 };
            let side = if r.on || r.kind == Kind::More { 26.0 } else { 0.0 };
            g.width(&r.text, if r.kind == Kind::Back { STRONG } else { TEXT }) + note + side
        });
        (widest.fold(0.0, f32::max) + 2.0 * PAD + 58.0).ceil().clamp(WIDTH.0, WIDTH.1)
    }

    fn body(&self) -> Rect {
        let h = height(self.page()).min(self.tall);
        Rect::new(AROUND, AROUND + if self.up { self.tall - h } else { 0.0 }, self.w, h)
    }

    /// Positions of the rows; in a scrolling list they may overflow the body.
    fn places(&self) -> Vec<Rect> {
        let b = self.body();
        let mut y = b.y + PAD - self.top;
        let place = |r: &Row| {
            y += r.h();
            Rect::new(b.x + PAD, y - r.h(), b.w - 2.0 * PAD, r.h())
        };
        self.page().iter().map(place).collect()
    }

    fn at(&self, x: f32, y: f32) -> Option<usize> {
        if !self.body().has(x, y) {
            return None;
        }
        self.places().iter().position(|r| r.has(x, y)).filter(|i| self.page()[*i].picks())
    }

    fn scroll(&mut self, by: f32) {
        self.top = (self.top + by).clamp(0.0, (height(self.page()) - self.body().h).max(0.0));
    }

    fn turn(&mut self, open: Option<usize>) {
        // After going back, the row it came from stays selected.
        self.hover = if open.is_some() { Some(0) } else { self.open };
        (self.open, self.top) = (open, 0.0);
        self.reveal();
    }

    fn press(&mut self, i: usize) -> Did {
        let row = &self.page()[i];
        match row.kind {
            Kind::Item => return Did::Picked(row.id),
            Kind::More => self.turn(Some(i)),
            Kind::Back => self.turn(None),
            _ => {}
        }
        Did::Nothing
    }

    /// The selected row stays visible in a scrolling list.
    fn reveal(&mut self) {
        let Some(r) = self.hover.and_then(|i| self.places().get(i).copied()) else { return };
        let b = self.body().inset(PAD);
        self.scroll((r.y + r.h - b.y - b.h).max(0.0) + (r.y - b.y).min(0.0));
    }

    fn step(&mut self, by: isize) {
        let n = self.page().len() as isize;
        let from = self.hover.map_or(if by > 0 { -1 } else { n }, |i| i as isize);
        self.hover = (1..=n).map(|k| (from + by * k).rem_euclid(n) as usize).find(|i| self.page()[*i].picks());
        self.reveal();
    }

    fn key(&mut self, key: VIRTUAL_KEY) -> Did {
        let more = |m: &Self| m.hover.filter(|i| m.page()[*i].kind == Kind::More);
        match key {
            VK_UP => self.step(-1),
            VK_DOWN | VK_TAB => self.step(1),
            VK_ESCAPE | VK_LEFT | VK_BACK if self.open.is_some() => self.turn(None),
            VK_ESCAPE | VK_MENU | VK_F10 => return Did::Closed,
            VK_RIGHT => self.turn_if(more(self)),
            VK_RETURN | VK_SPACE => return self.hover.map_or(Did::Nothing, |i| self.press(i)),
            _ => {}
        }
        Did::Nothing
    }

    fn turn_if(&mut self, open: Option<usize>) {
        if open.is_some() {
            self.turn(open);
        }
    }

    fn draw(&self, g: &mut Gfx, t: &Theme) {
        let e = 1.0 - (1.0 - self.grown).powi(3);
        let slide = (1.0 - e) * if self.up { 10.0 } else { -10.0 };
        // Another page may be shorter or longer: the menu changes its size on the way.
        let mut body = glide::place("body", self.body());
        body.y += slide;
        let (k, side) = glide::turn("page", self.open.map_or(0, |i| i as i32 + 1));
        glide::scope(self.open);
        let late = self.top - glide::to("top", self.top, glide::SCROLL);
        g.shadow(&Cast { body, radius: RADIUS, shoulder: 0.0, strength: e });
        g.body(body, RADIUS, 0.0, theme::glass(t));
        g.push_clip(body, RADIUS);
        g.alpha = e * glide::shown(k);
        g.shifted(side * 20.0 * (1.0 - k), 0.0, |g| self.rows(g, t, body, slide + late));
        g.alpha = e;
        let all = height(self.page());
        if all > body.h {
            let k = (body.h - 2.0 * RADIUS) / all;
            g.fill(Rect::new(body.x + body.w - 5.0, body.y + RADIUS + k * (self.top - late), 3.0, k * body.h), 1.5, t.veil.a(0.25));
        }
        g.pop_clip();
        g.edge(body, RADIUS, 0.0, t.edge());
    }

    /// Rows of the open page, `down` from their places.
    fn rows(&self, g: &mut Gfx, t: &Theme, body: Rect, down: f32) {
        for (i, (row, mut r)) in self.page().iter().zip(self.places()).enumerate() {
            r.y += down;
            if r.y + r.h < body.y || r.y > body.y + body.h {
                continue;
            }
            match row.kind {
                Kind::Line => g.fill(Rect::new(r.x + 8.0, r.y + LINE / 2.0, r.w - 16.0, 1.0), 0.0, t.veil.a(0.10)),
                Kind::Title => g.text(&row.text, Rect::new(r.x + 10.0, r.y, r.w - 20.0, r.h), SMALL, t.dim),
                _ => row.draw(g, t, r, self.hover == Some(i)),
            }
        }
    }
}

impl Row {
    fn draw(&self, g: &mut Gfx, t: &Theme, r: Rect, over: bool) {
        plate::hover(g, t, r, measure::R_SMALL, over);
        match &self.picture {
            Some(p) => g.image(p, Rect::new(r.x + 10.0, r.y + (r.h - 18.0) / 2.0, 18.0, 18.0), 0.0),
            None => g.icon(self.icon, Rect::new(r.x + 8.0, r.y, 22.0, r.h), if self.kind == Kind::Back || self.icon == '\u{E8BB}' { 110 } else { 145 }, t.ink),
        }
        let mut right = r.x + r.w - 10.0;
        let mark = match self.kind {
            Kind::More => Some(('\u{E76C}', 100, t.dim)),
            _ if self.on => Some(('\u{E73E}', 120, t.accent())),
            _ => None,
        };
        if let Some((glyph, size, color)) = mark {
            g.icon(glyph, Rect::new(right - 18.0, r.y, 20.0, r.h), size, color);
            right -= 26.0;
        }
        if !self.note.is_empty() {
            let w = g.width(&self.note, SMALL) + 2.0;
            g.text(&self.note, Rect::new(right - w, r.y, w, r.h), SMALL.align(Align::Right), t.dim);
            right -= w + 12.0;
        }
        let x = r.x + 40.0;
        g.text(&self.text, Rect::new(x, r.y, right - x, r.h), if self.kind == Kind::Back { STRONG } else { TEXT }, t.ink);
    }
}

/// Opens the menu and returns the `id` of the chosen row; 0 if cancelled.
pub fn ask(owner: HWND, rows: Vec<Row>, spot: Spot) -> usize {
    unsafe {
        let Some(hwnd) = window() else { return 0 };
        let before = GetForegroundWindow();
        // The keyboard goes to the owner; switching to another program closes the menu.
        let _ = SetForegroundWindow(owner);
        let picked = run(hwnd, owner, Menu::new(rows), spot).unwrap_or_else(|e| {
            log::line(&format!("could not open the context menu: {e}"));
            let _ = DestroyWindow(hwnd);
            0
        });
        // On cancel, the keyboard returns to the window that had it before the menu.
        if picked == 0 && before != owner && !before.is_invalid() && GetForegroundWindow() == owner {
            let _ = SetForegroundWindow(before);
        }
        picked
    }
}

fn window() -> Option<HWND> {
    unsafe {
        let module: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        // A second registration fails; the class already exists.
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_ARROW).ok()?, ..Default::default() });
        let style = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        CreateWindowExW(style, CLASS, w!("WinPerch"), WS_POPUP, 0, 0, 10, 10, None, None, Some(module), None).ok()
    }
}

unsafe fn run(hwnd: HWND, owner: HWND, mut m: Menu, spot: Spot) -> windows::core::Result<usize> {
    unsafe {
        let (Spot::Above(p) | Spot::At(p)) = spot;
        let monitor = MonitorFromPoint(p, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let screen = info.rcMonitor;
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let k = dx as f32 / 96.0;
        let px = |v: f32| (v * k).round() as i32;

        let tall = m.tallest();
        let (over, below) = ((p.y - screen.top) as f32 / k - EDGE, (screen.bottom - p.y) as f32 / k - EDGE);
        m.up = matches!(spot, Spot::Above(_)) || (below < tall && over > below);
        m.tall = tall.min(if m.up { over } else { below }).max(ITEM + 2.0 * PAD);
        let size = (px(WIDTH.1 + 2.0 * AROUND), px(m.tall + 2.0 * AROUND));
        let mut g = Gfx::new(hwnd, size.0 as u32, size.1 as u32, k)?;
        m.w = m.measure(&mut g);
        let w = px(m.w);
        let left = match spot {
            Spot::Above(_) => p.x - w / 2,
            Spot::At(_) if p.x + w > screen.right - px(EDGE) => p.x - w,
            Spot::At(_) => p.x,
        };
        let left = left.min(screen.right - w - px(EDGE)).max(screen.left + px(EDGE));
        let top = if m.up { p.y - px(m.tall) } else { p.y };

        let (mut flow, dark) = (Flow::default(), sys::dark_mode());
        m.grown = if sys::animated() { 0.0 } else { 1.0 };
        m.draw_on(&mut g, &mut flow, dark)?;
        SetWindowPos(hwnd, Some(HWND_TOPMOST), left - px(AROUND), top - px(AROUND), size.0, size.1, SWP_NOACTIVATE | SWP_SHOWWINDOW)?;

        let front = GetForegroundWindow();
        let begun = Instant::now();
        SetTimer(Some(hwnd), T_WATCH, 30, None);
        clicks();
        let cursor = || {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = ScreenToClient(hwnd, &mut p);
            (p.x as f32 / k, p.y as f32 / k)
        };
        // The press started in the menu; releasing the click that opened the menu does not count as a choice.
        let mut down = false;
        let (mut dirty, mut by_mouse) = (false, false);
        let mut msg = MSG::default();
        let picked = loop {
            if m.grown < 1.0 {
                m.grown = (begun.elapsed().as_secs_f32() * sys::tempo() / 0.16).min(1.0);
                dirty = true;
            }
            dirty |= flow.moving();
            if std::mem::take(&mut dirty) {
                m.draw_on(&mut g, &mut flow, dark)?;
            }
            if m.grown < 1.0 || flow.moving() {
                if !PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE).as_bool() {
                    continue;
                }
            } else if !GetMessageW(&mut msg, None, 0, 0).as_bool() {
                msg.message = WM_QUIT;
            }
            let ours = msg.hwnd == hwnd;
            let (x, y) = (msg.lParam.0 as i16 as f32 / k, (msg.lParam.0 >> 16) as i16 as f32 / k);
            let did = match msg.message {
                WM_QUIT => {
                    PostQuitMessage(msg.wParam.0 as i32);
                    Did::Closed
                }
                WM_TIMER if ours => {
                    let now = GetForegroundWindow();
                    let (x, y) = cursor();
                    let inside = m.body().has(x, y);
                    if (now != front && now != owner && !now.is_invalid()) || (clicks() && !inside) {
                        Did::Closed
                    } else {
                        if by_mouse && !inside && m.hover.take().is_some() {
                            dirty = true;
                        }
                        Did::Nothing
                    }
                }
                WM_MOUSEMOVE if ours => {
                    let hover = m.at(x, y);
                    // Also arrives when the window opens; must not spoil the keyboard selection.
                    if hover != m.hover && (hover.is_some() || by_mouse) {
                        (m.hover, dirty) = (hover, true);
                    }
                    by_mouse = true;
                    Did::Nothing
                }
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_LBUTTONDBLCLK if ours => {
                    clicks();
                    down = true;
                    if m.body().has(x, y) { Did::Nothing } else { Did::Closed }
                }
                WM_LBUTTONUP | WM_RBUTTONUP if ours => {
                    clicks();
                    dirty = true;
                    let at = m.at(x, y).filter(|_| std::mem::take(&mut down));
                    at.map_or(Did::Nothing, |i| m.press(i))
                }
                // Another part of the dock was pressed: the menu closes and the press goes where it belongs.
                WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
                    let _ = PostMessageW(Some(msg.hwnd), msg.message, msg.wParam, msg.lParam);
                    Did::Closed
                }
                WM_MOUSEWHEEL => {
                    m.scroll((msg.wParam.0 >> 16) as i16 as f32 / -120.0 * 2.0 * ITEM);
                    let (x, y) = cursor();
                    (m.hover, dirty) = (m.at(x, y), true);
                    Did::Nothing
                }
                WM_KEYDOWN | WM_SYSKEYDOWN => {
                    (dirty, by_mouse) = (true, false);
                    let key = VIRTUAL_KEY(msg.wParam.0 as u16);
                    let did = m.key(key);
                    if key == VK_ESCAPE && matches!(did, Did::Closed) {
                        let _ = ShowWindow(hwnd, SW_HIDE);
                        let_go(VK_ESCAPE);
                    }
                    did
                }
                // Win key, shortcut or settings: the menu closes and the job is done at once.
                WM_START | WM_SETTINGS | WM_HOTKEY => {
                    DispatchMessageW(&msg);
                    Did::Closed
                }
                WM_MOUSEMOVE | WM_LBUTTONUP | WM_RBUTTONUP | WM_MBUTTONUP | WM_KEYUP | WM_SYSKEYUP => Did::Nothing,
                _ => {
                    DispatchMessageW(&msg);
                    Did::Nothing
                }
            };
            match did {
                Did::Nothing => {}
                Did::Picked(id) => break id,
                Did::Closed => break 0,
            }
        };
        fade_away(hwnd, g);
        Ok(picked)
    }
}

thread_local! {
    /// Menus that are fading out, with their drawings.
    static LEAVING: RefCell<Vec<(HWND, Gfx)>> = const { RefCell::new(Vec::new()) };
}

const LEAVE_MS: u32 = 110;
const T_WATCH: usize = 1;
const T_GONE: usize = 2;

/// The choice is carried out at once; the menu fades meanwhile and lets clicks through.
fn fade_away(hwnd: HWND, g: Gfx) {
    unsafe {
        let _ = KillTimer(Some(hwnd), T_WATCH);
        if sys::animated() && SetTimer(Some(hwnd), T_GONE, LEAVE_MS + 20, None) != 0 {
            let style = GetWindowLongW(hwnd, GWL_EXSTYLE) | (WS_EX_LAYERED | WS_EX_TRANSPARENT).0 as i32;
            SetWindowLongW(hwnd, GWL_EXSTYLE, style);
            if let Err(e) = g.leave(LEAVE_MS) {
                log::line(&format!("could not fade the context menu: {e}"));
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
            LEAVING.with_borrow_mut(|all| all.push((hwnd, g)));
        } else {
            drop(g);
            let _ = DestroyWindow(hwnd);
        }
    }
}

impl Menu {
    fn draw_on(&self, g: &mut Gfx, flow: &mut Flow, dark: bool) -> windows::core::Result<()> {
        g.wait();
        flow.begin(dark);
        g.begin();
        self.draw(g, &theme::theme(dark));
        flow.end();
        g.end()
    }
}

/// Briefly waits for the key to be released: the same press must not also close the panel under the menu.
fn let_go(key: VIRTUAL_KEY) {
    let begun = Instant::now();
    while unsafe { GetAsyncKeyState(key.0 as i32) } < 0 && begun.elapsed().as_millis() < 400 {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Was a mouse button pressed since the last call? Presses in other windows are seen too.
fn clicks() -> bool {
    [VK_LBUTTON, VK_RBUTTON, VK_MBUTTON].into_iter().fold(false, |any, k| unsafe { GetAsyncKeyState(k.0 as i32) } != 0 || any)
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_ERASEBKGND => LRESULT(1),
            WM_PAINT => {
                let _ = ValidateRect(Some(hwnd), None);
                LRESULT(0)
            }
            WM_TIMER if wp.0 == T_GONE => {
                let gone = LEAVING.with_borrow_mut(|all| all.iter().position(|(h, _)| *h == hwnd).map(|i| all.swap_remove(i)));
                drop(gone);
                let _ = DestroyWindow(hwnd);
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

/// Draws a menu into `target/screens`, in both themes, with row `hover` under the cursor.
#[cfg(test)]
pub fn snapshot(name: &str, rows: Vec<Row>, hover: usize) {
    let mut m = Menu::new(rows);
    (m.tall, m.hover) = (m.tallest(), Some(hover));
    for dark in [true, false] {
        theme::snapshot(&format!("{name}{}", if dark { "" } else { "-light" }), WIDTH.1 + 2.0 * AROUND, m.tall + 2.0 * AROUND, |g| {
            m.w = m.measure(g);
            m.draw(g, &theme::theme(dark));
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn menu(files: usize) -> Menu {
        use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};
        // The shell gives no icon to a thread that has not asked for its services.
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut rows = vec![Row::title("Son kullanılanlar")];
        rows.extend((0..files).map(|i| Row::new(100 + i, '\u{E8A5}', ["Rapor 2026.docx", "Bütçe taslağı, son hali, düzeltilmiş ve onaylanmış.xlsx", "notlar.txt"][i % 3])));
        rows.extend([
            Row::line(),
            Row::new(10, ' ', "Belge1 - Word").picture(crate::search::shell_icon("C:\\Windows\\notepad.exe")),
            Row::line(),
            Row::new(1, '\u{E8A7}', "Yeni pencere"),
            Row::new(2, '\u{E77A}', "Sabitlemeyi kaldır").note("Ctrl + P"),
            Row::more('\u{E8DE}', "Klasöre ekle", vec![Row::new(30, '\u{E8B7}', "İş"), Row::new(31, '\u{E8B7}', "Oyunlar"), Row::line(), Row::new(5, '\u{E8F4}', "Yeni klasör")]),
            Row::new(4, '\u{E768}', "Windows ile başlat").on(true),
            Row::new(3, '\u{E8BB}', "Kapat"),
        ]);
        let mut m = Menu::new(rows);
        (m.w, m.tall) = (300.0, m.tallest());
        m
    }

    #[test]
    fn keys_walk_over_lines_and_into_the_list() {
        let mut m = menu(2);
        m.key(VK_DOWN);
        assert_eq!(m.hover, Some(1));
        m.key(VK_UP);
        assert_eq!(m.page()[m.hover.unwrap()].id, 3);
        (0..2).for_each(|_| drop(m.key(VK_UP)));
        let more = m.hover;
        m.key(VK_RIGHT);
        assert!(m.open == more && m.page()[m.hover.unwrap()].kind == Kind::Back);
        m.key(VK_DOWN);
        assert!(matches!(m.key(VK_RETURN), Did::Picked(30)));
        // Esc first leaves the submenu, then closes.
        assert!(matches!(m.key(VK_ESCAPE), Did::Nothing) && m.hover == more);
        assert!(matches!(m.key(VK_ESCAPE), Did::Closed));
    }

    #[test]
    fn a_long_menu_scrolls_to_its_last_row() {
        let mut m = menu(30);
        (m.tall, m.up) = (400.0, true);
        let b = m.body();
        assert_eq!(b.h, 400.0);
        m.key(VK_UP);
        let last = *m.places().last().unwrap();
        assert!(last.y + last.h <= b.y + b.h && m.at(last.x + 5.0, last.y + 5.0) == m.hover);
        // A row outside the body cannot be pressed.
        assert_eq!(m.at(last.x + 5.0, b.y - 5.0), None);
        m.key(VK_DOWN);
        assert!(m.places()[m.hover.unwrap()].y >= b.y);
        // A short submenu also sits on the bottom edge.
        m.turn(m.rows.iter().position(|r| r.kind == Kind::More));
        assert!(m.body().h < b.h && m.body().y + m.body().h == b.y + b.h);
    }

    #[test]
    #[ignore = "needs a graphics card"]
    fn screens_let_go_of_a_menu_that_faded() {
        let _queue = crate::window::glass_queue().unwrap();
        let hwnd = window().unwrap();
        let g = Gfx::new(hwnd, 100, 100, 1.0).unwrap();
        g.leave(LEAVE_MS).unwrap();
        fade_away(hwnd, g);
        let (begun, mut msg) = (Instant::now(), MSG::default());
        while begun.elapsed().as_millis() < 1500 && unsafe { IsWindow(Some(hwnd)) }.as_bool() {
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&msg) };
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        assert!(!unsafe { IsWindow(Some(hwnd)) }.as_bool() && LEAVING.with_borrow(|all| all.is_empty()));
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn screens() {
        let mut m = menu(3);
        (m.tall, m.up) = (m.tall.min(440.0), true);
        let mut inner = menu(3);
        (inner.tall, inner.up) = (m.tall, true);
        inner.turn(inner.rows.iter().position(|r| r.kind == Kind::More));
        theme::film("motion-menu", WIDTH.1 + 2.0 * AROUND, 440.0 + 2.0 * AROUND, 5, |g| m.draw(g, &theme::theme(true)), |g| inner.draw(g, &theme::theme(true)));
        for dark in [true, false] {
            for (name, open, files) in [("menu", false, 3), ("menu-folder", true, 3), ("menu-long", false, 20)] {
                let mut m = menu(files);
                m.tall = m.tall.min(440.0);
                m.up = true;
                if open {
                    m.turn(m.rows.iter().position(|r| r.kind == Kind::More));
                }
                m.hover = Some(2);
                theme::snapshot(&format!("{name}{}", if dark { "" } else { "-light" }), WIDTH.1 + 2.0 * AROUND, 440.0 + 2.0 * AROUND, |g| {
                    m.w = m.measure(g);
                    m.draw(g, &theme::theme(dark));
                });
            }
        }
    }
}
