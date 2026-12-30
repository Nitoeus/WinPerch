//! Colour picker: a magnifier over a frozen image of the screen. The chosen pixel's code goes to the clipboard.

use super::shot::{self, Canvas, both, fill, shift, write};
use crate::service::{News, Outbox};
use crate::{clips, focus, i18n, sides};
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::GetDpiForSystem;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

pub const CLASS: PCWSTR = w!("WinPerch.Eyedropper");

/// Pixels across the magnifier; odd, so one stands in the middle.
const ACROSS: i32 = 11;

struct Look {
    screen: Canvas,
    screens: Vec<RECT>,
    /// Side of one magnified pixel.
    cell: i32,
    now: POINT,
    /// The mouse button went down here, not before this was opened.
    pressed: bool,
    active: bool,
    /// 0xRRGGBB
    done: Option<u32>,
}

/// A colour the user picked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Picked {
    /// 0xRRGGBB
    pub color: u32,
    /// Its code is on the clipboard.
    pub copied: bool,
}

impl Picked {
    /// What the user is told.
    pub fn words(self) -> String {
        i18n::tf(if self.copied { "perch.news.colour_copied" } else { "perch.news.colour_not_copied" }, &[("colour", &code(self.color))])
    }
}

thread_local!(static LOOK: RefCell<Option<Look>> = const { RefCell::new(None) });

/// Lets the user pick; always sends a `News::Color` at the end. False if a screenshot is being taken.
pub fn start(out: Outbox) -> bool {
    shot::on_own_thread("colour picker", out, |owner| {
        Ok(choose()?.map(|color| Picked { color, copied: clips::give_text(owner, &code(color)) }))
    }, News::Color)
}

fn code(c: u32) -> String {
    format!("#{c:06X}")
}

impl Look {
    fn color_at(&self, x: i32, y: i32) -> Option<u32> {
        let at = self.screen.at;
        if x < at.left || y < at.top || x >= at.right || y >= at.bottom {
            return None;
        }
        let i = ((y - at.top) as usize * (at.right - at.left) as usize + (x - at.left) as usize) * 4;
        let p = &self.screen.pixels()[i..i + 3];
        Some((p[2] as u32) << 16 | (p[1] as u32) << 8 | p[0] as u32)
    }

    /// Magnifier and the code below it, beside the cursor and on the same screen.
    fn card(&self) -> RECT {
        let (p, w, h) = (self.now, self.cell * ACROSS + 4, self.cell * ACROSS + 4 + self.cell * 3);
        let on = self.screens.iter().find(|r| unsafe { PtInRect(*r, p) }.as_bool()).copied().unwrap_or(self.screen.at);
        let gap = self.cell * 2;
        let left = if p.x + gap + w <= on.right { p.x + gap } else { p.x - gap - w };
        let top = if p.y + gap + h <= on.bottom { p.y + gap } else { p.y - gap - h };
        RECT { left, top, right: left + w, bottom: top + h }
    }
}

/// None if cancelled.
fn choose() -> Result<Option<u32>> {
    let screen = Canvas::grab(shot::whole())?;
    let at = screen.at;
    unsafe {
        let mut now = POINT::default();
        let _ = GetCursorPos(&mut now);
        let cell = (12 * GetDpiForSystem() as i32 / 96).max(8);
        LOOK.set(Some(Look { screen, screens: sides::screens().into_iter().map(|s| s.rect).collect(), cell, now, pressed: false, active: false, done: None }));
        let module: HINSTANCE = GetModuleHandleW(None)?.into();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: CLASS, hCursor: LoadCursorW(None, IDC_CROSS)?, ..Default::default() });
        let made = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, CLASS, w!("WinPerch"), WS_POPUP, at.left, at.top, at.right - at.left, at.bottom - at.top, None, None, Some(module), None);
        let hwnd = made.inspect_err(|_| LOOK.set(None))?;
        let _ = ShowWindow(hwnd, SW_SHOW);
        focus::bring(hwnd);
        let _ = SetFocus(Some(hwnd));
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).as_bool() {
            let _ = TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
    Ok(LOOK.take().and_then(|l| l.done))
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let nudge = |x: i32, y: i32| {
            let mut p = POINT::default();
            let _ = GetCursorPos(&mut p);
            let _ = SetCursorPos(p.x + x, p.y + y);
        };
        match msg {
            WM_ERASEBKGND => return LRESULT(1),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                LOOK.with_borrow(|l| l.iter().for_each(|l| paint(dc, l, ps.rcPaint)));
                let _ = EndPaint(hwnd, &ps);
            }
            WM_MOUSEMOVE | WM_LBUTTONDOWN => LOOK.with_borrow_mut(|l| {
                let Some(l) = l else { return };
                let at = l.screen.at;
                let before = l.card();
                l.pressed |= msg == WM_LBUTTONDOWN;
                l.now = POINT { x: lp.0 as i16 as i32 + at.left, y: (lp.0 >> 16) as i16 as i32 + at.top };
                for r in [before, l.card()] {
                    let _ = InvalidateRect(Some(hwnd), Some(&shift(r, at)), false);
                }
            }),
            // On release: the click must not reach what is behind. The click that opened this may only end now.
            WM_LBUTTONUP if !LOOK.with_borrow(|l| l.as_ref().is_some_and(|l| l.pressed)) => {}
            WM_LBUTTONUP => finish(hwnd, true),
            WM_RBUTTONUP => finish(hwnd, false),
            WM_KEYDOWN => match VIRTUAL_KEY(wp.0 as u16) {
                VK_ESCAPE => finish(hwnd, false),
                // Nor does a key that is still held from before.
                VK_RETURN | VK_SPACE if lp.0 & 1 << 30 != 0 => {}
                VK_RETURN | VK_SPACE => finish(hwnd, true),
                VK_LEFT => nudge(-1, 0),
                VK_RIGHT => nudge(1, 0),
                VK_UP => nudge(0, -1),
                VK_DOWN => nudge(0, 1),
                _ => {}
            },
            WM_ACTIVATE => {
                // Switching to another program does not leave it stuck over the screen.
                let on = wp.0 & 0xffff != WA_INACTIVE as usize;
                let was = LOOK.with_borrow_mut(|l| l.as_mut().is_some_and(|l| std::mem::replace(&mut l.active, on)));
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

fn finish(hwnd: HWND, chosen: bool) {
    LOOK.with_borrow_mut(|l| {
        if let Some(l) = l {
            l.done = l.color_at(l.now.x, l.now.y).filter(|_| chosen);
        }
    });
    unsafe {
        let _ = DestroyWindow(hwnd);
    }
}

/// Composed in memory first so it does not flicker.
fn paint(dc: HDC, l: &Look, clip: RECT) {
    let (w, h) = (clip.right - clip.left, clip.bottom - clip.top);
    if w <= 0 || h <= 0 {
        return;
    }
    let Ok(back) = Canvas::new(RECT { left: 0, top: 0, right: w, bottom: h }) else { return };
    unsafe {
        let _ = BitBlt(back.dc, 0, 0, w, h, Some(l.screen.dc), clip.left, clip.top, SRCCOPY);
    }
    let card = shift(l.card(), l.screen.at);
    let seen = both(card, clip);
    if seen.right > seen.left && seen.bottom > seen.top {
        magnifier(back.dc, l, shift(card, clip));
    }
    unsafe {
        let _ = BitBlt(dc, clip.left, clip.top, w, h, Some(back.dc), 0, 0, SRCCOPY);
    }
}

fn magnifier(dc: HDC, l: &Look, card: RECT) {
    const DARK: u32 = 0x001E_1C1C;
    // Windows writes colours as blue, green, red.
    let turned = |c: u32| (c & 0xFF) << 16 | c & 0xFF00 | c >> 16;
    fill(dc, card, 0x00FF_FFFF);
    fill(dc, RECT { left: card.left + 1, top: card.top + 1, right: card.right - 1, bottom: card.bottom - 1 }, DARK);
    let cell = |x: i32, y: i32| {
        let (left, top) = (card.left + 2 + x * l.cell, card.top + 2 + y * l.cell);
        RECT { left, top, right: left + l.cell, bottom: top + l.cell }
    };
    let half = ACROSS / 2;
    for (x, y) in (0..ACROSS).flat_map(|y| (0..ACROSS).map(move |x| (x, y))) {
        if let Some(c) = l.color_at(l.now.x + x - half, l.now.y + y - half) {
            fill(dc, cell(x, y), turned(c));
        }
    }
    // Two frames around the middle one, one of which shows on any colour.
    let middle = cell(half, half);
    for (d, color) in [(2, 0x0000_0000), (1, 0x00FF_FFFF)] {
        let r = RECT { left: middle.left - d, top: middle.top - d, right: middle.right + d, bottom: middle.bottom + d };
        for side in [RECT { bottom: r.top + 1, ..r }, RECT { top: r.bottom - 1, ..r }, RECT { right: r.left + 1, ..r }, RECT { left: r.right - 1, ..r }] {
            fill(dc, side, color);
        }
    }
    if let Some(c) = l.color_at(l.now.x, l.now.y) {
        let foot = RECT { left: card.left + 2, top: cell(0, ACROSS).top, right: card.right - 2, bottom: card.bottom - 2 };
        let side = foot.bottom - foot.top;
        write(dc, RECT { left: foot.left + side, ..foot }, &code(c));
        let gap = side / 5;
        fill(dc, RECT { left: foot.left + gap, top: foot.top + gap, right: foot.left + side - gap, bottom: foot.bottom - gap }, turned(c));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn look(now: POINT) -> Look {
        let at = RECT { left: -100, top: 0, right: 500, bottom: 400 };
        Look { screen: shot::tests::canvas(at), screens: vec![RECT { right: 0, ..at }, RECT { left: 0, ..at }], cell: 12, now, pressed: false, active: false, done: None }
    }

    #[test]
    fn the_pixel_under_the_cursor_is_named() {
        let l = look(POINT { x: 0, y: 0 });
        // `canvas` writes the place into blue and green.
        assert_eq!((l.color_at(-100, 0), l.color_at(-90, 7)), (Some(0xC80000), Some(0xC8070A)));
        assert_eq!((l.color_at(-101, 0), l.color_at(500, 0)), (None, None));
        assert_eq!((code(0xC8070A), code(0)), ("#C8070A".into(), "#000000".into()));
    }

    #[test]
    fn the_magnifier_stays_on_its_screen_and_off_the_cursor() {
        for (x, y) in [(5, 5), (495, 395), (495, 5), (250, 395)] {
            let l = look(POINT { x, y });
            let c = l.card();
            assert!(c.left >= 0 && c.right <= 500 && c.top >= 0 && c.bottom <= 400, "{x} {y}");
            assert!(!unsafe { PtInRect(&c, l.now) }.as_bool());
        }
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn picker_screens() {
        unsafe {
            let _ = windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_MULTITHREADED);
        }
        let l = look(POINT { x: 120, y: 90 });
        let to = Canvas::new(l.screen.at).unwrap();
        paint(to.dc, &l, RECT { left: 0, top: 0, right: 600, bottom: 400 });
        unsafe {
            let _ = GdiFlush();
        }
        let (w, h, px) = to.cut(to.at);
        std::fs::create_dir_all("target/screens").unwrap();
        std::fs::write("target/screens/picker.png", crate::packed::encode_png(w, h, &px).unwrap()).unwrap();
    }
}
