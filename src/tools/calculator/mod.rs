//! The calculator's window: turns clicks and keys into changes of the sum.

mod convert;
mod convert_view;
mod sum;
mod view;

use super::frame::{Frame, WM_MOUSELEAVE};
use crate::own::Own;
use crate::popup::{self, Row, Spot};
use crate::rates::{self, Rates};
use crate::window::Program;
use crate::{calc, clips, i18n, keys, options, sys};
use convert::Convert;
use std::sync::Arc;
use sum::Sum;
use view::{Part, Scene};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

const T_COPIED: usize = 1;
const COPIED_MS: u32 = 1500;
/// The exchange rates have been asked for: with or without them.
const WM_RATES: u32 = WM_APP + 15;

pub struct Calculator {
    frame: Frame,
    sum: Sum,
    convert: Convert,
    /// The page of conversions is open.
    converting: bool,
    rates: Option<Arc<Rates>>,
    hover: Option<Part>,
    down: Option<Part>,
    top: usize,
    /// "Copied" is being shown.
    copied: bool,
}

impl Calculator {
    pub fn new(hwnd: HWND) -> Result<Self> {
        let frame = Frame::new(hwnd, Own::Calculator, |_| view::SIZE, None)?;
        frame.show();
        Ok(Self::with(frame, sys::number_marks()))
    }

    fn with(frame: Frame, marks: calc::Marks) -> Self {
        Self { frame, sum: Sum::new(marks), convert: Convert::new(marks), converting: false, rates: None, hover: None, down: None, top: 0, copied: false }
    }

    fn parts(&self) -> Vec<(crate::gfx::Rect, Part)> {
        let mut all = if self.converting { convert_view::parts().into_iter().map(|(r, p)| (r, Part::Convert(p))).collect() } else { view::parts(self.sum.past.len(), self.top) };
        all.extend([false, true].map(|to| (view::tab(to), Part::Tab(to))));
        all
    }

    fn part_at(&self, (x, y): (f32, f32)) -> Option<Part> {
        self.parts().into_iter().find(|(r, _)| r.has(x, y)).map(|(_, p)| p)
    }

    fn press(&mut self, part: Part, at: (f32, f32)) {
        match part {
            Part::Key(c) => drop(self.sum.write(c)),
            Part::Square => {
                self.sum.write('^');
                self.sum.write('2');
            }
            Part::Clear => self.sum.clear(),
            Part::Erase => self.sum.erase(),
            Part::Equals => self.finish(),
            Part::Copy => self.copy(),
            Part::Line => self.click_line(at.0),
            Part::Past(i) => self.sum.bring_back(i),
            Part::Forget => {
                self.sum.past.clear();
                self.top = 0;
            }
            Part::Tab(to) => self.open(to),
            Part::Convert(p) => self.press_convert(p),
        }
        self.frame.dirty = true;
    }

    fn open(&mut self, converting: bool) {
        (self.converting, self.hover, self.copied) = (converting, None, false);
        self.want_rates();
        self.frame.dirty = true;
    }

    /// Only when they are needed: on the page of conversions, for currencies.
    fn want_rates(&mut self) {
        if self.converting && self.convert.money() {
            self.rates = rates::now();
            let hwnd = self.frame.hwnd.0 as isize;
            rates::refresh(move || unsafe {
                let _ = PostMessageW(Some(HWND(hwnd as _)), WM_RATES, WPARAM(0), LPARAM(0));
            });
        }
    }

    fn press_convert(&mut self, part: convert_view::Part) {
        use convert_view::Part::*;
        match part {
            Key(c) => _ = self.convert.write(c),
            Negate => self.convert.negate(),
            Clear => self.convert.clear(),
            Erase => self.convert.erase(),
            Turn => self.convert.turn(),
            Copy => self.copy(),
            Unit(side) => self.pick_unit(side),
            Kind(i) => {
                self.convert.kind = i;
                self.want_rates();
            }
        }
    }

    fn pick_unit(&mut self, side: usize) {
        let all = self.convert.offered(self.rates.as_deref());
        let now = self.convert.unit(side);
        let rows = all.iter().enumerate().map(|(i, u)| Row::new(i + 1, ' ', u.name()).note(u.sign).on(*u == now)).collect();
        if let Some(unit) = popup::ask(self.frame.hwnd, rows, Spot::cursor()).checked_sub(1).and_then(|i| all.get(i)) {
            self.convert.set_unit(side, unit);
        }
    }

    fn finish(&mut self) {
        self.sum.finish();
        self.top = 0;
    }

    fn click_line(&mut self, x: f32) {
        self.sum.fresh = false;
        if let Some(g) = &mut self.frame.gfx {
            let left = view::start(g, &self.sum.input).x;
            self.sum.input.click(g, view::LINE, x - left);
        }
    }

    fn copy(&mut self) {
        let text = if self.converting { self.convert.result(self.rates.as_deref()).map_or(String::new(), |r| r.1) } else { self.sum.copied() };
        if !text.is_empty() && clips::give_text(self.frame.hwnd.0 as isize, &text) {
            self.copied = true;
            unsafe { SetTimer(Some(self.frame.hwnd), T_COPIED, COPIED_MS, None) };
        }
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        let ctrl = keys::ctrl();
        if key == VK_TAB && ctrl {
            return self.open(!self.converting);
        }
        if self.converting {
            return self.key_convert(key, ctrl);
        }
        match key {
            VK_RETURN => self.finish(),
            VK_ESCAPE if self.sum.input.is_empty() => self.frame.close(),
            VK_ESCAPE => self.sum.clear(),
            VK_BACK => self.sum.erase(),
            VK_C if ctrl => self.copy(),
            VK_V if ctrl => {
                if let Some(t) = clips::take_text(self.frame.hwnd.0 as isize) {
                    self.sum.paste(&t);
                }
            }
            _ => {
                if !self.sum.input.key(key, ctrl) {
                    return;
                }
                (self.sum.fresh, self.sum.failed) = (false, false);
            }
        }
        self.frame.dirty = true;
    }

    fn key_convert(&mut self, key: VIRTUAL_KEY, ctrl: bool) {
        match key {
            VK_ESCAPE if self.convert.amount.is_empty() => self.frame.close(),
            VK_ESCAPE => self.convert.clear(),
            VK_BACK => self.convert.erase(),
            VK_TAB => self.convert.turn(),
            VK_C if ctrl => self.copy(),
            VK_V if ctrl => {
                if let Some(t) = clips::take_text(self.frame.hwnd.0 as isize) {
                    self.convert.paste(&t);
                }
            }
            _ => {
                if !self.convert.amount.key(key, ctrl) {
                    return;
                }
                self.convert.fresh = false;
            }
        }
        self.frame.dirty = true;
    }

    fn typed(&mut self, c: char) {
        if self.converting {
            self.frame.dirty |= self.convert.write(c);
            return;
        }
        if c == '=' {
            self.finish();
        } else if !self.sum.write(c) {
            return;
        }
        self.frame.dirty = true;
    }

    /// `up`: rows towards the newest.
    fn scroll(&mut self, up: i32) {
        let last = self.sum.past.len().saturating_sub(view::PAST_SHOWN);
        self.top = (self.top as i32 - up).clamp(0, last as i32) as usize;
        self.frame.dirty |= up != 0;
    }
}

impl Program for Calculator {
    fn moving(&self) -> bool {
        false
    }

    fn frame(&mut self) {
        if self.converting {
            let part = |p: Option<Part>| if let Some(Part::Convert(p)) = p { Some(p) } else { None };
            let missing = if rates::coming() {
                i18n::t("tools.calculator.rates_coming")
            } else if options::on(options::Opt::Rates) {
                i18n::t("tools.calculator.rates_none")
            } else {
                i18n::t("tools.calculator.rates_off")
            };
            let scene = convert_view::Scene { convert: &self.convert, rates: self.rates.as_deref(), missing, hover: part(self.hover), down: part(self.down), copied: self.copied };
            return self.frame.paint(|g, t, _| {
                view::tabs(g, t, true, self.hover);
                convert_view::draw(g, t, &scene);
            });
        }
        let scene = Scene { sum: &self.sum, hover: self.hover, down: self.down, top: self.top, copied: self.copied };
        self.frame.paint(|g, t, _| {
            view::tabs(g, t, false, self.hover);
            view::draw(g, t, &scene);
        });
    }

    fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) {
        let at = self.frame.at(lp);
        // The pages are changed in the title row, which otherwise moves the window.
        let taken = msg == WM_LBUTTONDOWN && self.part_at(at).is_some();
        if self.frame.on(msg, wp, lp, taken) {
            return;
        }
        match msg {
            WM_MOUSEMOVE => {
                let hover = self.part_at(at);
                self.frame.dirty |= hover != self.hover;
                self.hover = hover;
            }
            WM_MOUSELEAVE => (self.hover, self.frame.dirty) = (None, true),
            WM_LBUTTONDOWN => (self.down, self.frame.dirty) = (self.part_at(at), true),
            WM_LBUTTONUP => {
                let down = self.down.take();
                self.frame.dirty = true;
                if let Some(p) = self.part_at(at).filter(|p| down == Some(*p)) {
                    self.press(p, at);
                }
            }
            WM_CAPTURECHANGED => (self.down, self.frame.dirty) = (None, true),
            WM_RATES => (self.rates, self.frame.dirty) = (rates::now(), true),
            WM_MOUSEWHEEL if !self.converting => self.scroll(keys::notches(wp)),
            WM_KEYDOWN => self.key(VIRTUAL_KEY(wp.0 as u16)),
            WM_CHAR => {
                if let Some(c) = char::from_u32(wp.0 as u32) {
                    self.typed(c);
                }
            }
            WM_TIMER if wp.0 == T_COPIED => {
                (self.copied, self.frame.dirty) = (false, true);
                unsafe {
                    let _ = KillTimer(Some(self.frame.hwnd), T_COPIED);
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::glass_queue;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
    use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize};
    use windows::core::w;

    /// The real window on its own hidden desktop. Nothing is copied, so the user's clipboard stays as it is.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn keys_and_clicks_make_sums() {
        let run = || unsafe {
            let desk = CreateDesktopW(w!("WinPerchCalculatorTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = glass_queue().unwrap();
            let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let frame = Frame::new(hwnd, Own::Calculator, |_| view::SIZE, None).unwrap();
            let mut c = Calculator::with(frame, calc::COMMA);
            let click = |c: &mut Calculator, part: Part| {
                let r = c.parts().into_iter().find(|p| p.1 == part).unwrap().0;
                let (x, y) = ((r.x + r.w / 2.0) * c.frame.scale, (r.y + r.h / 2.0) * c.frame.scale);
                for m in [WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_LBUTTONUP] {
                    c.on_message(m, WPARAM(0), LPARAM((x as i32 | (y as i32) << 16) as isize));
                    c.frame();
                }
            };
            let typed = |c: &mut Calculator, text: &str| text.chars().for_each(|k| c.on_message(WM_CHAR, WPARAM(k as usize), LPARAM(0)));
            for p in [Part::Key('1'), Part::Key('2'), Part::Key(','), Part::Key('5'), Part::Key('×'), Part::Key('4'), Part::Equals] {
                click(&mut c, p);
            }
            assert_eq!((&*c.sum.input, c.sum.past.len()), ("50", 1));
            typed(&mut c, "/8");
            // Enter sends a character too; it must not count twice.
            c.on_message(WM_KEYDOWN, WPARAM(VK_RETURN.0 as usize), LPARAM(0));
            typed(&mut c, "\r");
            assert_eq!((&*c.sum.input, c.sum.past.len()), ("6,25", 2));
            click(&mut c, Part::Past(1));
            click(&mut c, Part::Square);
            assert_eq!(&*c.sum.input, "50^2");
            // Clicking in the line moves the caret: at its far left the next digit goes first.
            c.click_line(0.0);
            typed(&mut c, "1");
            assert_eq!(c.sum.result().unwrap().shown, "22.500");
            c.on_message(WM_KEYDOWN, WPARAM(VK_ESCAPE.0 as usize), LPARAM(0));
            assert!(c.sum.input.is_empty());
            for _ in 0..30 {
                typed(&mut c, "1+1=");
            }
            // Small turns, as of a touchpad, add up to a row.
            let turn = |c: &mut Calculator, by: i16| c.on_message(WM_MOUSEWHEEL, WPARAM((by as u16 as usize) << 16), LPARAM(0));
            (0..11).for_each(|_| turn(&mut c, -10));
            assert_eq!(c.top, 0);
            turn(&mut c, -10);
            assert_eq!(c.top, 1);
            (0..60).for_each(|_| turn(&mut c, -120));
            assert_eq!(c.top, 32 - view::PAST_SHOWN);
            click(&mut c, Part::Forget);
            assert!(c.sum.past.is_empty() && c.top == 0 && c.frame.gfx.is_some());
            // AltGr is not Ctrl: AltGr+Tab leaves the page as it is.
            crate::keys::hold(&[VK_CONTROL, VK_MENU]);
            c.on_message(WM_KEYDOWN, WPARAM(VK_TAB.0 as usize), LPARAM(0));
            crate::keys::hold(&[]);
            assert!(!c.converting);
            // The page of conversions has its own line; the sum stays as it was.
            use convert_view::Part as To;
            typed(&mut c, "7+1");
            click(&mut c, Part::Tab(true));
            assert!(c.converting && c.rates.is_some());
            for p in [To::Key('2'), To::Key('0'), To::Key(','), To::Key('5')] {
                click(&mut c, Part::Convert(p));
            }
            let shown = |c: &Calculator| c.convert.result(c.rates.as_deref()).unwrap().0;
            assert_eq!(shown(&c), "1.025,00");
            click(&mut c, Part::Convert(To::Turn));
            assert_eq!(shown(&c), "0,41");
            click(&mut c, Part::Convert(To::Kind(3)));
            c.on_message(WM_KEYDOWN, WPARAM(VK_BACK.0 as usize), LPARAM(0));
            c.on_message(WM_KEYDOWN, WPARAM(VK_BACK.0 as usize), LPARAM(0));
            typed(&mut c, "\t-");
            assert_eq!((&*c.convert.amount, shown(&c)), ("-20", "-28,888889".into()));
            click(&mut c, Part::Tab(false));
            assert_eq!(&*c.sum.input, "7+1");
        };
        std::thread::spawn(run).join().unwrap();
    }
}
