//! Paint: a window for drawing. The buttons and keys are handled here, the mouse on the picture in `hand`.

mod brush;
mod hand;
mod letters;
mod sheet;
mod view;

use super::files;
use super::frame::{self, Frame, WM_MOUSELEAVE};
use super::lens::Lens;
use crate::gfx::Rect;
use crate::image::Pixels;
use crate::keys::{self, down};
use crate::own::Own;
use crate::window::{self, Program};
use crate::{clips, i18n, log};
use hand::Action;
use sheet::Sheet;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use view::{COLORS, Part, Scene, TOOLS, Tool};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

const T_NOTE: usize = 1;
const NOTE_MS: u32 = 2500;
/// Share of the screen the window takes.
const SHARE: f32 = 0.82;

/// What was asked for while there was unsaved work.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Then {
    Close,
    New,
    Open,
}

/// What the mouse drags outside the picture's own tools.
#[derive(Clone, Copy, PartialEq)]
enum Slide {
    Size,
    Palette,
    /// The picture itself: where it was held and what stood in the middle then.
    Pan { from: (f32, f32), middle: (f32, f32) },
}

pub struct Paint {
    frame: Frame,
    sheet: Sheet,
    action: Action,
    tool: Tool,
    /// Thickness of each tool, in the order of `TOOLS`.
    sizes: [Option<f32>; TOOLS.len()],
    /// 0xRRGGBB
    color: u32,
    /// Screen pixels per pixel of the picture.
    zoom: f32,
    /// Place in the picture that stands in the middle of the window.
    middle: (f32, f32),
    /// Last place of the mouse; None when it is elsewhere.
    mouse: Option<(f32, f32)>,
    hover: Option<Part>,
    down: Option<Part>,
    slide: Option<Slide>,
    palette: Option<Arc<Pixels>>,
    note: Option<String>,
    asks: Option<Then>,
    /// The file it was saved to; a picture only opened from a file is not written over without asking.
    path: Option<PathBuf>,
    /// Suggested name when saving.
    stem: String,
}

impl Paint {
    /// `path`: a picture to start with.
    pub fn new(hwnd: HWND, path: Option<PathBuf>) -> Result<Self> {
        let wanted = |screen: (f32, f32)| ((screen.0 * SHARE).clamp(view::LEAST.0, 1500.0), (screen.1 * SHARE).clamp(view::LEAST.1, 1000.0));
        let frame = Frame::new(hwnd, Own::Paint, wanted, Some(view::LEAST))?;
        let mut p = Self::with(frame);
        if let Some(path) = path {
            p.read(&path);
        }
        p.frame.show();
        Ok(p)
    }

    fn with(frame: Frame) -> Self {
        let mut p = Self {
            frame,
            sheet: Sheet::blank(1, 1),
            action: Action::None,
            tool: Tool::Pen,
            sizes: TOOLS.map(Tool::first_size),
            color: COLORS[0],
            zoom: 1.0,
            middle: (0.0, 0.0),
            mouse: None,
            hover: None,
            down: None,
            slide: None,
            palette: None,
            note: None,
            asks: None,
            path: None,
            stem: String::new(),
        };
        p.start_new();
        p
    }

    fn table(&self) -> Rect {
        view::table(self.frame.size)
    }

    fn lens(&self) -> Lens {
        Lens { zoom: self.zoom, middle: self.middle, scale: self.frame.scale, room: self.table(), side: self.sheet.size() }
    }

    /// Changes how the picture is seen.
    fn see(&mut self, f: impl FnOnce(&mut Lens)) {
        let mut l = self.lens();
        f(&mut l);
        (self.zoom, self.middle, self.frame.dirty) = (l.zoom, l.middle, true);
    }

    fn place(&self) -> Rect {
        self.lens().place()
    }

    fn on_picture(&self, at: (f32, f32)) -> (f32, f32) {
        self.lens().on_picture(at)
    }

    fn in_window(&self, p: (f32, f32)) -> (f32, f32) {
        self.lens().in_window(p)
    }

    fn thick(&self) -> Option<f32> {
        self.sizes[TOOLS.iter().position(|t| *t == self.tool)?]
    }

    fn settle(&mut self) {
        self.see(Lens::settle);
    }

    fn fit(&mut self, turn: bool) {
        self.see(|l| l.fit(turn));
    }

    fn zoom_by(&mut self, larger: bool, at: (f32, f32)) {
        self.see(|l| l.step(larger, at));
    }

    fn center(&self) -> (f32, f32) {
        let t = self.table();
        (t.x + t.w / 2.0, t.y + t.h / 2.0)
    }

    fn say(&mut self, text: &str) {
        self.note = Some(text.into());
        self.frame.dirty = true;
        unsafe { SetTimer(Some(self.frame.hwnd), T_NOTE, NOTE_MS, None) };
    }

    fn start_new(&mut self) {
        let (t, s) = (self.table(), self.frame.scale);
        let old = self.sheet.id;
        self.sheet = Sheet::blank((((t.w - 48.0) * s) as u32).max(1), (((t.h - 48.0) * s) as u32).max(1));
        self.another(old, None, i18n::t("tools.paint.drawing").into());
    }

    /// A different picture is on the table now.
    fn another(&mut self, old: u64, path: Option<PathBuf>, stem: String) {
        if let Some(g) = &mut self.frame.gfx {
            g.forget(old);
        }
        (self.action, self.path, self.stem) = (Action::None, path, stem);
        self.fit(false);
        self.name_window();
    }

    fn name_window(&mut self) {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        let title = name.unwrap_or_else(|| Own::Paint.name().into());
        self.frame.name(&if self.sheet.edited { format!("{title} •") } else { title });
    }

    fn open(&mut self) {
        if let Some(path) = files::ask_open(self.frame.hwnd) {
            self.read(&path);
        }
    }

    fn read(&mut self, path: &Path) {
        match files::read_opaque(path) {
            Ok((w, h, px)) => {
                let old = self.sheet.id;
                self.sheet = Sheet::new(w, h, px);
                self.another(old, None, path.file_stem().unwrap_or_default().to_string_lossy().into());
            }
            Err(e) => {
                log::line(&format!("paint could not open a picture: {e}"));
                self.say(i18n::t("files.ocr.couldnt_open_the_picture"));
            }
        }
    }

    /// True if it is on the disk now.
    fn save(&mut self) -> bool {
        self.apply();
        let Some(path) = self.path.clone().or_else(|| files::ask_save(self.frame.hwnd, &self.stem)) else { return false };
        match files::write(&path, self.sheet.w, self.sheet.h, &self.sheet.px) {
            Ok(()) => {
                (self.path, self.sheet.edited) = (Some(path), false);
                self.say(i18n::t("tools.paint.saved"));
                true
            }
            Err(e) => {
                log::line(&format!("paint could not save: {e}"));
                self.say(i18n::t("editor.couldnt_save"));
                false
            }
        }
    }

    fn copy(&mut self) {
        self.apply();
        let all = [clips::picture(self.sheet.w, self.sheet.h, &self.sheet.px)];
        let done = clips::give(self.frame.hwnd.0 as isize, &all);
        self.say(if done { i18n::t("tools.calculator.copied") } else { i18n::t("tools.paint.couldnt_copy") });
    }

    fn paste_clipboard(&mut self) {
        let owner = self.frame.hwnd.0 as isize;
        if matches!(self.action, Action::Text { .. }) {
            if let Some(t) = clips::take_line(owner) {
                t.chars().filter(|c| !c.is_control()).for_each(|c| _ = self.write(Some(c)));
            }
            return;
        }
        match clips::take_picture(owner) {
            Some((w, h, px)) => self.paste(w, h, px),
            None => self.say(i18n::t("tools.paint.no_picture")),
        }
    }

    /// Asks first if something would be lost.
    fn leave_for(&mut self, then: Then) {
        self.apply();
        if self.sheet.edited {
            self.asks = Some(then);
            self.palette = None;
            self.frame.dirty = true;
            self.frame.come();
        } else {
            self.go(then);
        }
    }

    fn go(&mut self, then: Then) {
        self.asks = None;
        match then {
            Then::New => self.start_new(),
            Then::Open => self.open(),
            Then::Close => {
                self.sheet.edited = false;
                self.frame.close();
            }
        }
        self.frame.dirty = true;
    }

    fn undo(&mut self, back: bool) {
        // What is still being drawn or placed is undone first; until it is done there is nothing to bring back.
        if !matches!(self.action, Action::None) {
            if back {
                self.cancel();
            }
            return;
        }
        let size = self.sheet.size();
        if back { self.sheet.undo() } else { self.sheet.redo() }
        if self.sheet.size() != size {
            self.fit(false);
        }
        self.frame.dirty = true;
    }

    fn set_color(&mut self, color: u32) {
        self.color = color;
        self.show_text();
        self.frame.dirty = true;
    }

    fn press(&mut self, p: Part) {
        if !matches!(p, Part::More | Part::Palette | Part::PaletteEdge) {
            self.palette = None;
        }
        match p {
            Part::Tool(t) => {
                if matches!(self.action, Action::Crop { .. }) { self.cancel() } else { self.apply() }
                self.tool = t;
            }
            Part::New => self.leave_for(Then::New),
            Part::Open => self.leave_for(Then::Open),
            Part::Paste => self.paste_clipboard(),
            Part::Undo => self.undo(true),
            Part::Redo => self.undo(false),
            Part::Copy => self.copy(),
            Part::Save => drop(self.save()),
            Part::Color(i) => self.set_color(COLORS[i]),
            Part::More => self.palette = if self.palette.is_some() { None } else { Some(view::palette_picture()) },
            Part::Smaller => self.zoom_by(false, self.center()),
            Part::Larger => self.zoom_by(true, self.center()),
            Part::Fit => self.fit(true),
            Part::Apply => self.apply(),
            Part::Cancel => self.cancel(),
            Part::Stay => self.asks = None,
            Part::Discard => {
                if let Some(then) = self.asks {
                    self.go(then);
                }
            }
            Part::SaveFirst => {
                if let Some(then) = self.asks.take()
                    && self.save()
                {
                    self.go(then);
                }
            }
            Part::Size | Part::Palette | Part::PaletteEdge => {}
        }
        self.frame.dirty = true;
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        let ctrl = keys::ctrl();
        if self.asks.is_some() {
            match key {
                VK_ESCAPE => self.press(Part::Stay),
                VK_RETURN => self.press(Part::SaveFirst),
                _ => {}
            }
            return;
        }
        match key {
            VK_Z if ctrl && down(VK_SHIFT) => self.undo(false),
            VK_Z if ctrl => self.undo(true),
            VK_Y if ctrl => self.undo(false),
            VK_S if ctrl => drop(self.save()),
            VK_O if ctrl => self.leave_for(Then::Open),
            VK_N if ctrl => self.leave_for(Then::New),
            VK_C if ctrl => self.copy(),
            VK_V if ctrl => self.paste_clipboard(),
            VK_0 | VK_NUMPAD0 if ctrl => self.fit(true),
            VK_RETURN => self.apply(),
            VK_BACK => drop(self.write(None)),
            VK_ESCAPE if self.palette.take().is_some() => self.frame.dirty = true,
            VK_ESCAPE => self.cancel(),
            _ if ctrl => {
                if let Some(larger) = keys::larger(key) {
                    self.zoom_by(larger, self.center());
                }
            }
            _ => {}
        }
    }

    fn part_at(&self, (x, y): (f32, f32)) -> Option<Part> {
        view::parts(self.frame.size, self.placing(), self.palette.is_some(), self.asks.is_some()).into_iter().find(|(r, _)| r.has(x, y)).map(|(_, p)| p)
    }

    fn pressed_at(&mut self, at: (f32, f32)) {
        self.down = self.part_at(at);
        match self.down {
            Some(Part::Size) if self.thick().is_some() => self.slide = Some(Slide::Size),
            Some(Part::Palette) => self.slide = Some(Slide::Palette),
            Some(_) => {}
            None if self.asks.is_some() => {}
            // The first click outside only closes the palette.
            None if self.palette.take().is_some() => {}
            None if self.table().has(at.0, at.1) => {
                if down(VK_SPACE) && !matches!(self.action, Action::Text { .. }) {
                    self.slide = Some(Slide::Pan { from: at, middle: self.middle });
                } else {
                    self.hand_down(self.on_picture(at));
                }
            }
            None => {}
        }
        self.slid(at);
        self.frame.dirty = true;
    }

    /// Follows the mouse with what it drags. False if it drags none of these.
    fn slid(&mut self, at: (f32, f32)) -> bool {
        match self.slide {
            Some(Slide::Size) => {
                if let Some(i) = TOOLS.iter().position(|t| *t == self.tool) {
                    self.sizes[i] = Some(view::size_at(view::along(at.0)));
                    self.show_text();
                }
            }
            Some(Slide::Palette) => {
                let r = view::palette_field();
                self.set_color(view::palette_color((at.0 - r.x) / r.w, (at.1 - r.y) / r.h));
            }
            Some(Slide::Pan { from, middle }) => {
                self.see(|l| l.pull(from, middle, at));
            }
            None => return false,
        }
        self.frame.dirty = true;
        true
    }

    fn moved(&mut self, at: (f32, f32)) {
        // The circle of the brush follows the mouse.
        self.frame.dirty |= self.tool.brush();
        self.mouse = Some(at);
        if self.slid(at) {
            return;
        }
        self.hand_moved(self.on_picture(at), down(VK_SHIFT));
        let hover = self.part_at(at);
        self.frame.dirty |= hover != self.hover;
        self.hover = hover;
        if hover.is_none() && self.asks.is_none() && self.table().has(at.0, at.1) {
            frame::point(match (&self.action, self.tool) {
                (Action::Float { .. }, _) => IDC_SIZEALL,
                (_, Tool::Text) => IDC_IBEAM,
                _ => IDC_CROSS,
            });
        }
    }

    fn released(&mut self, at: (f32, f32)) {
        let down = self.down.take();
        if self.slide.take().is_some() {
            return;
        }
        self.hand_up();
        if let Some(p) = self.part_at(at).filter(|p| down == Some(*p)) {
            self.press(p);
        }
    }

    fn wheel(&mut self, wp: WPARAM, at: (f32, f32)) {
        if self.asks.is_some() {
            return;
        }
        if down(VK_CONTROL) {
            let n = keys::notches(wp);
            return (0..n.abs()).for_each(|_| self.zoom_by(n > 0, at));
        }
        let up = (wp.0 >> 16) as i16 as f32 / 120.0;
        let by = up * 90.0 * self.frame.scale / self.zoom;
        if down(VK_SHIFT) { self.middle.0 -= by } else { self.middle.1 -= by }
        self.settle();
    }

    /// Circle showing how thick the brush is.
    fn ring(&self) -> Option<(f32, f32, f32)> {
        let at = self.mouse.filter(|m| self.tool.brush() && self.hover.is_none() && self.table().has(m.0, m.1))?;
        Some((at.0, at.1, self.thick()? / 2.0 * self.zoom / self.frame.scale))
    }
}

impl Program for Paint {
    fn moving(&self) -> bool {
        false
    }

    fn frame(&mut self) {
        if !self.frame.dirty || self.frame.gfx.is_none() {
            return;
        }
        let (stale, changed) = self.sheet.take_changes();
        if let (Some(g), Some(id)) = (&mut self.frame.gfx, stale) {
            g.forget(id);
        }
        let scene = Scene {
            size: self.frame.size,
            sheet: &self.sheet,
            changed,
            at: self.place(),
            sharp: self.zoom >= 2.0,
            zoom: self.zoom,
            tool: self.tool,
            thick: self.thick(),
            color: self.color,
            hover: self.hover,
            note: self.note.as_deref(),
            placing: self.placing(),
            outline: self.outline(),
            caret: self.caret(),
            ring: self.ring(),
            palette: self.palette.as_deref(),
            asks: self.asks.is_some(),
        };
        self.frame.paint(|g, t, _| view::draw(g, t, &scene));
    }

    fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) {
        let at = self.frame.at(lp);
        let room = (self.frame.size, self.frame.scale);
        let taken = msg == WM_LBUTTONDOWN && self.part_at(at).is_some();
        let own = self.frame.on(msg, wp, lp, taken);
        if (self.frame.size, self.frame.scale) != room {
            self.settle();
        }
        if own {
            return;
        }
        match msg {
            WM_MOUSEMOVE => self.moved(at),
            WM_MOUSELEAVE => (self.hover, self.mouse, self.frame.dirty) = (None, None, true),
            WM_LBUTTONDOWN => self.pressed_at(at),
            WM_LBUTTONUP => self.released(at),
            WM_CAPTURECHANGED => {
                (self.down, self.slide) = (None, None);
                self.hand_lost();
            }
            WM_MOUSEWHEEL => self.wheel(wp, self.frame.at_screen(lp)),
            WM_KEYDOWN => self.key(VIRTUAL_KEY(wp.0 as u16)),
            WM_CHAR => {
                if let Some(c) = char::from_u32(wp.0 as u32).filter(|c| !c.is_control()) {
                    self.write(Some(c));
                }
            }
            // Only comes while there is something unsaved.
            WM_CLOSE => self.leave_for(Then::Close),
            WM_TIMER if wp.0 == T_NOTE => {
                (self.note, self.frame.dirty) = (None, true);
                unsafe {
                    let _ = KillTimer(Some(self.frame.hwnd), T_NOTE);
                }
            }
            _ => {}
        }
        self.name_window();
        // Text or a pasted picture not yet put down counts too.
        window::ask_before_closing(self.sheet.edited || self.placing());
        window::asking(self.asks.is_some());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::window::glass_queue;
    use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
    use windows::Win32::System::WinRT::{RO_INIT_SINGLETHREADED, RoInitialize};
    use windows::core::{HSTRING, w};

    fn mouse(p: &mut Paint, msg: u32, (x, y): (f32, f32)) {
        let s = p.frame.scale;
        p.on_message(msg, WPARAM(0), LPARAM(((x * s).round() as i32 | ((y * s).round() as i32) << 16) as isize));
        p.frame();
    }

    fn drag(p: &mut Paint, a: (f32, f32), b: (f32, f32)) {
        mouse(p, WM_LBUTTONDOWN, a);
        mouse(p, WM_MOUSEMOVE, b);
        mouse(p, WM_LBUTTONUP, b);
    }

    /// Between two places given in the picture's own pixels.
    fn draw(p: &mut Paint, a: (f32, f32), b: (f32, f32)) {
        let (a, b) = (p.in_window(a), p.in_window(b));
        drag(p, a, b);
    }

    fn click(p: &mut Paint, part: Part) {
        let all = view::parts(p.frame.size, p.placing(), p.palette.is_some(), p.asks.is_some());
        let r = all.into_iter().find(|x| x.1 == part).unwrap().0;
        let at = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        drag(p, at, at);
    }

    fn at(p: &Paint, x: u32, y: u32) -> [u8; 3] {
        let i = ((y * p.sheet.w + x) * 4) as usize;
        p.sheet.px[i..i + 3].try_into().unwrap()
    }

    /// The real window on its own hidden desktop.
    fn with_paint(desk: &'static str, f: impl FnOnce(&mut Paint) + Send + 'static) {
        let run = move || unsafe {
            let desk = CreateDesktopW(&HSTRING::from(desk), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = glass_queue().unwrap();
            let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let frame = Frame::new(hwnd, Own::Paint, |_| (1000.0, 700.0), Some(view::LEAST)).unwrap();
            let mut p = Paint::with(frame);
            p.frame();
            f(&mut p);
        };
        std::thread::spawn(run).join().unwrap();
    }

    fn key(p: &mut Paint, held: &[VIRTUAL_KEY], key: VIRTUAL_KEY) {
        keys::hold(held);
        p.on_message(WM_KEYDOWN, WPARAM(key.0 as usize), LPARAM(0));
        keys::hold(&[]);
        p.frame();
    }

    fn write(p: &mut Paint, text: &str) {
        text.chars().for_each(|c| p.on_message(WM_CHAR, WPARAM(c as usize), LPARAM(0)));
    }

    #[test]
    #[ignore = "opens a hidden desktop"]
    fn what_is_unfinished_is_undone_first() {
        with_paint("WinPerchPaintUndoTest", |p| {
            draw(p, (50.0, 50.0), (200.0, 50.0));
            let one = p.sheet.px.clone();
            // In the middle of the next stroke Ctrl+Z drops only that; there is nothing to do again meanwhile.
            let (a, b) = (p.in_window((50.0, 90.0)), p.in_window((200.0, 90.0)));
            for tool in [Tool::Pen, Tool::Box] {
                click(p, Part::Tool(tool));
                mouse(p, WM_LBUTTONDOWN, a);
                mouse(p, WM_MOUSEMOVE, b);
                key(p, &[VK_CONTROL], VK_Y);
                assert!(p.sheet.shown != one && p.sheet.px == one, "{tool:?}");
                key(p, &[VK_CONTROL], VK_Z);
                mouse(p, WM_MOUSEMOVE, a);
                mouse(p, WM_LBUTTONUP, a);
                assert!(p.sheet.shown == one && p.sheet.px == one && p.sheet.can_undo(), "{tool:?}");
            }
            // The step before made the paper larger: the stroke going on does not fall off the smaller one.
            let size = p.sheet.size();
            click(p, Part::Tool(Tool::Pen));
            p.paste(size.0 + 400, 60, [9, 8, 7, 255].repeat((size.0 as usize + 400) * 60));
            click(p, Part::Apply);
            let (a, b) = (p.in_window((size.0 as f32 + 300.0, 100.0)), p.in_window((size.0 as f32 + 350.0, 140.0)));
            mouse(p, WM_LBUTTONDOWN, a);
            key(p, &[VK_CONTROL], VK_Z);
            mouse(p, WM_MOUSEMOVE, b);
            mouse(p, WM_LBUTTONUP, b);
            assert_eq!(p.sheet.size(), (size.0 + 400, size.1));
            key(p, &[VK_CONTROL], VK_Z);
            assert!(p.sheet.size() == size && p.sheet.px == one);
            // Pasted and given up: the paper is as large as before, and what was undone can still be done again.
            p.paste(size.0 + 400, 60, [9, 8, 7, 255].repeat((size.0 as usize + 400) * 60));
            assert_eq!(p.sheet.size().0, size.0 + 400);
            click(p, Part::Cancel);
            assert!(p.sheet.size() == size && p.sheet.can_redo());
            // One larger than can be shown is not taken.
            p.paste(20_000, 1, vec![0; 80_000]);
            assert!(p.sheet.size() == size && !p.placing() && p.note.as_deref() == Some(i18n::t("tools.paint.too_large")));
            // Text being typed: Ctrl+Y leaves it alone, an emoji goes as one letter, Ctrl+Z drops it.
            click(p, Part::Tool(Tool::Text));
            draw(p, (100.0, 200.0), (100.0, 200.0));
            write(p, "ab👩‍🚀");
            key(p, &[VK_CONTROL], VK_Y);
            key(p, &[], VK_BACK);
            assert!(matches!(&p.action, Action::Text { text, .. } if text == "ab"));
            key(p, &[VK_CONTROL], VK_Z);
            assert!(!p.placing() && p.sheet.px == one);
        });
    }

    #[test]
    #[ignore = "opens a hidden desktop"]
    fn an_opened_picture_is_not_empty_paper() {
        with_paint("WinPerchPaintOpenTest", |p| {
            let path = std::env::temp_dir().join(format!("winperch-paint-open-{}.png", std::process::id()));
            files::write(&path, 640, 480, &[1, 2, 3, 255].repeat(640 * 480)).unwrap();
            p.read(&path);
            std::fs::remove_file(&path).unwrap();
            p.paste(60, 40, [9, 8, 7, 255].repeat(60 * 40));
            assert!(p.sheet.size() == (640, 480) && p.placing());
            click(p, Part::Apply);
            assert_eq!((at(p, 639, 479), p.sheet.can_undo()), ([1, 2, 3], true));
            // Keys: where "+" lies on this keyboard; AltGr is no shortcut; small turns of the wheel add up.
            let plus = unsafe { VkKeyScanW('+' as u16) };
            let (held, k): (&[_], _) = (if plus >> 8 & 1 == 1 { &[VK_CONTROL, VK_SHIFT] } else { &[VK_CONTROL] }, VIRTUAL_KEY(plus as u16 & 0xff));
            let zoom = p.zoom;
            key(p, held, k);
            let larger = p.zoom;
            key(p, &[VK_CONTROL], VK_SUBTRACT);
            assert!(larger > zoom && p.zoom < larger, "{zoom} {larger} {}", p.zoom);
            let zoom = p.zoom;
            key(p, &[VK_CONTROL, VK_MENU], VK_0);
            assert_eq!(p.zoom, zoom);
            let c = p.center();
            keys::hold(&[VK_CONTROL]);
            (0..11).for_each(|_| p.wheel(WPARAM(10 << 16), c));
            assert_eq!(p.zoom, zoom);
            p.wheel(WPARAM(10 << 16), c);
            keys::hold(&[]);
            assert!(p.zoom > zoom && p.zoom <= larger, "{zoom} {}", p.zoom);
            // Closed while minimised: the question is on the screen.
            p.frame.show();
            unsafe {
                let _ = ShowWindow(p.frame.hwnd, SW_MINIMIZE);
                assert!(IsIconic(p.frame.hwnd).as_bool());
            }
            p.on_message(WM_CLOSE, WPARAM(0), LPARAM(0));
            window::settle();
            assert!(p.asks == Some(Then::Close) && !unsafe { IsIconic(p.frame.hwnd) }.as_bool());
        });
    }

    /// Every tool, undo, crop, a pasted picture, zoom, and the question before unsaved work is lost. Nothing is saved
    /// or copied.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn a_drawing_from_start_to_finish() {
        with_paint("WinPerchPaintTest", |p| {
            let (red, white) = ([0x2B, 0x35, 0xE5], [255; 3]);
            click(p, Part::Color(3));
            draw(p, (50.0, 50.0), (200.0, 50.0));
            assert_eq!((at(p, 120, 50), at(p, 120, 70)), (red, white));
            assert!(p.sheet.edited && p.sheet.can_undo());
            // Every shape leaves one step to undo.
            for t in [Tool::Marker, Tool::Eraser, Tool::Line, Tool::Arrow, Tool::Box, Tool::Ellipse] {
                click(p, Part::Tool(t));
                let before = p.sheet.px.clone();
                draw(p, (100.0, 40.0), (300.0, 200.0));
                assert!(p.sheet.px != before, "{t:?}");
                click(p, Part::Undo);
                assert!(p.sheet.px == before, "{t:?}");
                click(p, Part::Redo);
            }
            // Text: typed, corrected, finished with Enter.
            click(p, Part::Tool(Tool::Text));
            let before = p.sheet.px.clone();
            draw(p, (400.0, 300.0), (400.0, 300.0));
            "Ağaçx".chars().for_each(|c| p.on_message(WM_CHAR, WPARAM(c as usize), LPARAM(0)));
            p.on_message(WM_KEYDOWN, WPARAM(VK_BACK.0 as usize), LPARAM(0));
            assert!(p.placing() && p.sheet.px == before && p.sheet.shown != before && p.caret().is_some());
            assert!(matches!(&p.action, Action::Text { text, .. } if text == "Ağaç"));
            p.on_message(WM_KEYDOWN, WPARAM(VK_RETURN.0 as usize), LPARAM(0));
            assert!(!p.placing() && p.sheet.px != before);
            // Eyedropper and fill.
            click(p, Part::Tool(Tool::Fill));
            click(p, Part::Color(8));
            draw(p, (5.0, 5.0), (5.0, 5.0));
            assert_eq!(at(p, 1, 1), [0xE5, 0x88, 0x1E]);
            click(p, Part::Color(0));
            click(p, Part::Tool(Tool::Picker));
            draw(p, (5.0, 5.0), (5.0, 5.0));
            assert_eq!(p.color, COLORS[8]);
            // Any colour from the palette; the first click outside only closes it.
            click(p, Part::More);
            click(p, Part::Palette);
            assert!(p.palette.is_some() && p.color != COLORS[8]);
            let (px, spot) = (p.sheet.px.clone(), p.in_window((500.0, 400.0)));
            click_outside(p, spot);
            assert!(p.palette.is_none() && p.sheet.px == px);
            // Crop, given up and applied.
            click(p, Part::Tool(Tool::Crop));
            let size = p.sheet.size();
            draw(p, (10.0, 20.0), (210.0, 120.0));
            assert!(p.placing());
            click(p, Part::Cancel);
            assert!(!p.placing() && p.sheet.size() == size);
            draw(p, (10.0, 20.0), (210.0, 120.0));
            click(p, Part::Apply);
            assert_eq!(p.sheet.size(), (200, 100));
            // A larger pasted picture makes room; it can be moved until it is put down.
            p.paste(300, 60, [9, 8, 7, 255].repeat(300 * 60));
            assert_eq!(p.sheet.size(), (300, 100));
            draw(p, (150.0, 30.0), (150.0, 60.0));
            click(p, Part::Apply);
            assert_eq!((at(p, 150, 60), at(p, 0, 5)), ([9, 8, 7], [0xE5, 0x88, 0x1E]));
            // The place under the mouse stays there while zooming, once the picture is larger than the window.
            let spot = p.center();
            (0..6).for_each(|_| p.zoom_by(true, spot));
            let spot = (spot.0 + 90.0, spot.1 - 60.0);
            let before = p.on_picture(spot);
            p.zoom_by(true, spot);
            p.frame();
            let now = p.on_picture(spot);
            assert!(p.zoom == 16.0 && (now.0 - before.0).abs() < 0.2 && (now.1 - before.1).abs() < 0.2, "{before:?} {now:?}");
            click(p, Part::Fit);
            // Unsaved: closing asks, and drawing waits for the answer.
            p.on_message(WM_CLOSE, WPARAM(0), LPARAM(0));
            assert_eq!(p.asks, Some(Then::Close));
            let px = p.sheet.px.clone();
            click(p, Part::Stay);
            assert!(p.asks.is_none() && p.sheet.px == px && p.sheet.edited);
            click(p, Part::New);
            assert_eq!(p.asks, Some(Then::New));
            click(p, Part::Discard);
            assert!(p.sheet.untouched() && p.asks.is_none() && p.sheet.w > 400);
            // Losing the mouse in the middle of a stroke drops it.
            click(p, Part::Tool(Tool::Pen));
            let (a, b) = (p.in_window((50.0, 50.0)), p.in_window((90.0, 90.0)));
            mouse(p, WM_LBUTTONDOWN, a);
            mouse(p, WM_MOUSEMOVE, b);
            assert!(p.sheet.shown != p.sheet.px);
            p.on_message(WM_CAPTURECHANGED, WPARAM(0), LPARAM(0));
            assert!(p.sheet.shown == p.sheet.px && p.sheet.untouched() && p.frame.gfx.is_some());
        });
    }

    fn click_outside(p: &mut Paint, at: (f32, f32)) {
        drag(p, at, at);
    }
}
