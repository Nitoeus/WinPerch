//! Live thumbnails of an app's windows. Windows itself draws them (DWM), so keeping them open costs us
//! nothing.

use crate::gfx::Color;
use std::cell::RefCell;
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const W: f32 = 200.0;
const H: f32 = 118.0;
const TITLE: f32 = 28.0;
const PAD: f32 = 8.0;
/// Room left at the edges of the screen.
const EDGE: f32 = 8.0;
const MAX: usize = 6;

#[derive(Default)]
struct State {
    hwnd: HWND,
    scale: f32,
    /// Background and text colour.
    colors: (COLORREF, COLORREF),
    cards: Vec<Card>,
    shown: Vec<isize>,
}

struct Card {
    window: isize,
    thumb: isize,
    title: Vec<u16>,
}

impl Drop for Card {
    fn drop(&mut self) {
        unsafe {
            let _ = DwmUnregisterThumbnail(self.thumb);
        }
    }
}

thread_local!(static STATE: RefCell<State> = RefCell::new(State::default()));

fn card(i: usize) -> (f32, f32) {
    (PAD + i as f32 * (W + PAD), PAD)
}

/// How many fit side by side on a screen this wide.
fn fitting(screen: f32) -> usize {
    (((screen - 2.0 * EDGE - PAD) / (W + PAD)) as usize).clamp(1, MAX)
}

/// Fits the source in the box keeping its aspect ratio: (x, y, width, height).
fn fit(w: f32, h: f32) -> (f32, f32, f32, f32) {
    let k = (W / w.max(1.0)).min(H / h.max(1.0));
    let (w, h) = (w * k, h * k);
    ((W - w) / 2.0, (H - h) / 2.0, w, h)
}

/// `x`: where to centre, `bottom`: bottom edge, `screen`: left and right edges of the screen; all in screen
/// pixels.
pub fn show(windows: &[isize], x: i32, bottom: i32, screen: (i32, i32), scale: f32, ink: Color, back: Color) {
    if STATE.with_borrow(|s| s.shown == windows) {
        return;
    }
    hide();
    let rgb = |c: Color| COLORREF((c.0 * 255.0) as u32 | ((c.1 * 255.0) as u32) << 8 | ((c.2 * 255.0) as u32) << 16);
    let px = |v: f32| (v * scale).round() as i32;
    let Some(hwnd) = window() else { return };
    let mut cards = Vec::new();
    unsafe {
        for w in windows.iter().take(fitting((screen.1 - screen.0) as f32 / scale)) {
            let source = HWND(*w as _);
            let Ok(thumb) = DwmRegisterThumbnail(hwnd, source) else { continue };
            let size = DwmQueryThumbnailSourceSize(thumb).unwrap_or(SIZE { cx: 16, cy: 9 });
            let (cx, cy) = card(cards.len());
            let (x, y, w2, h2) = fit(size.cx as f32, size.cy as f32);
            let (l, t) = (px(cx + x), px(cy + TITLE + y));
            let props = DWM_THUMBNAIL_PROPERTIES {
                dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_OPACITY,
                rcDestination: RECT { left: l, top: t, right: l + px(w2), bottom: t + px(h2) },
                opacity: 255,
                fVisible: true.into(),
                ..Default::default()
            };
            let _ = DwmUpdateThumbnailProperties(thumb, &props);
            let mut title = [0u16; 80];
            let n = GetWindowTextW(source, &mut title) as usize;
            cards.push(Card { window: *w, thumb, title: title[..n].to_vec() });
        }
        if cards.is_empty() {
            return;
        }
        let size = (px(card(cards.len()).0), px(2.0 * PAD + TITLE + H));
        STATE.with_borrow_mut(|s| *s = State { hwnd, scale, colors: (rgb(back), rgb(ink)), cards, shown: windows.to_vec() });
        let left = (x - size.0 / 2).min(screen.1 - size.0 - px(EDGE)).max(screen.0 + px(EDGE));
        let _ = SetWindowPos(hwnd, Some(HWND_TOPMOST), left, bottom - size.1, size.0, size.1, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        let _ = InvalidateRect(Some(hwnd), None, true);
    }
}

pub fn hide() {
    let (hwnd, cards) = STATE.with_borrow_mut(|s| {
        s.shown.clear();
        (s.hwnd, std::mem::take(&mut s.cards))
    });
    if !cards.is_empty() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_HIDE);
        }
    }
}

pub fn is_open() -> bool {
    STATE.with_borrow(|s| !s.cards.is_empty())
}

pub fn has(p: POINT) -> bool {
    let mut r = RECT::default();
    is_open() && unsafe { GetWindowRect(STATE.with_borrow(|s| s.hwnd), &mut r) }.is_ok() && p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

fn window() -> Option<HWND> {
    let old = STATE.with_borrow(|s| s.hwnd);
    if !old.is_invalid() {
        return Some(old);
    }
    unsafe {
        let module: HINSTANCE = GetModuleHandleW(None).ok()?.into();
        let class = w!("WinPerch.Preview");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: module, lpszClassName: class, hCursor: LoadCursorW(None, IDC_ARROW).ok()?, ..Default::default() });
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class, None, WS_POPUP, 0, 0, 10, 10, None, None, Some(module), None).ok()?;
        let round = DWMWCP_ROUND;
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, &round as *const _ as _, 4);
        // Windows would draw a grey line around it.
        let _ = DwmSetWindowAttribute(hwnd, DWMWA_BORDER_COLOR, &DWMWA_COLOR_NONE as *const _ as _, 4);
        STATE.with_borrow_mut(|s| s.hwnd = hwnd);
        Some(hwnd)
    }
}

/// Window at the point and whether it is over the close button.
fn at(s: &State, lp: LPARAM) -> Option<(isize, bool)> {
    let (x, y) = (lp.0 as i16 as f32 / s.scale, (lp.0 >> 16) as i16 as f32 / s.scale);
    let i = (0..s.cards.len()).find(|i| x >= card(*i).0 && x < card(*i).0 + W)?;
    Some((s.cards[i].window, x >= card(i).0 + W - TITLE && y < PAD + TITLE))
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
            WM_PAINT => {
                STATE.with_borrow(|s| draw(hwnd, s));
                LRESULT(0)
            }
            WM_LBUTTONUP | WM_MBUTTONUP => {
                let Some((window, close)) = STATE.with_borrow(|s| at(s, lp)) else { return LRESULT(0) };
                hide();
                if close || msg == WM_MBUTTONUP {
                    let _ = PostMessageW(Some(HWND(window as _)), WM_CLOSE, WPARAM(0), LPARAM(0));
                } else {
                    crate::dock::activate(window);
                }
                LRESULT(0)
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

unsafe fn draw(hwnd: HWND, s: &State) {
    unsafe {
        let px = |v: f32| (v * s.scale).round() as i32;
        let mut paint = PAINTSTRUCT::default();
        let dc = BeginPaint(hwnd, &mut paint);
        let mut all = RECT::default();
        let _ = GetClientRect(hwnd, &mut all);
        let back = CreateSolidBrush(s.colors.0);
        FillRect(dc, &all, back);
        let _ = DeleteObject(back.into());
        SetBkMode(dc, TRANSPARENT);
        SetTextColor(dc, s.colors.1);
        let font = |face, size: f32| CreateFontW(-px(size), 0, 0, 0, 400, 0, 0, 0, DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, CLEARTYPE_QUALITY, 0, face);
        let (text, icons) = (font(w!("Segoe UI Variable Text"), 12.0), font(w!("Segoe Fluent Icons"), 9.0));
        let first = SelectObject(dc, text.into());
        for (i, c) in s.cards.iter().enumerate() {
            let (x, y) = card(i);
            let mut r = RECT { left: px(x + 4.0), top: px(y), right: px(x + W - TITLE), bottom: px(y + TITLE - 4.0) };
            SelectObject(dc, text.into());
            DrawTextW(dc, &mut c.title.clone(), &mut r, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX);
            (r.left, r.right) = (r.right, px(x + W));
            SelectObject(dc, icons.into());
            DrawTextW(dc, &mut [0xE8BB], &mut r, DT_SINGLELINE | DT_VCENTER | DT_CENTER);
        }
        SelectObject(dc, first);
        let _ = DeleteObject(text.into());
        let _ = DeleteObject(icons.into());
        let _ = EndPaint(hwnd, &paint);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picture_keeps_its_shape_inside_the_card() {
        for (w, h) in [(2560.0, 1440.0), (400.0, 1400.0), (3000.0, 200.0), (0.0, 0.0)] {
            let (x, y, fw, fh) = fit(w, h);
            assert!(x >= -0.01 && y >= -0.01 && x + fw <= W + 0.01 && y + fh <= H + 0.01);
            assert!((fw * h - fh * w).abs() < 1.0);
        }
    }

    #[test]
    fn a_narrow_screen_shows_fewer() {
        for (screen, n) in [(2560.0, MAX), (1080.0, 5), (720.0, 3), (100.0, 1)] {
            assert_eq!(fitting(screen), n);
            assert!(n == 1 || card(n).0 + 2.0 * EDGE <= screen);
        }
    }
}
