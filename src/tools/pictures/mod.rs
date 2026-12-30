//! Pictures: looks at the pictures of a folder one after another, turns and crops them. The original is never written
//! over without Windows asking first.

mod folder;
mod view;

use super::files;
use super::frame::{self, Frame, WM_MOUSELEAVE};
use super::lens::Lens;
use crate::own::{self, Own};
use crate::window::{self, Program};
use crate::{clips, i18n, image, keys, log, packed};
use folder::{Folder, Raw, Reader, WM_READ};
use std::path::{Path, PathBuf};
use view::{Part, Scene, Shown};
use windows::Win32::Foundation::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::Result;

const T_NOTE: usize = 1;
const NOTE_MS: u32 = 2500;
const SHARE: f32 = 0.8;
/// Smallest side of a crop, in pixels of the picture.
const LEAST_CROP: f32 = 4.0;

struct Picture {
    /// Names it for the graphics card; another one after each change.
    id: u64,
    w: u32,
    h: u32,
    /// The fourth byte says how opaque a pixel is.
    px: Vec<u8>,
    /// Same on white paper, if something is see-through.
    paper: Option<Vec<u8>>,
    /// Quarter turns to the right since it was read or saved, 0 to 3.
    turns: u8,
    cropped: bool,
}

impl Picture {
    fn new((w, h, px): Raw) -> Self {
        let paper = packed::see_through(&px).then(|| {
            let mut px = px.clone();
            packed::on_white(&mut px);
            px
        });
        Self { id: image::new_id(), w, h, px, paper, turns: 0, cropped: false }
    }

    /// The way it is shown and copied.
    fn seen(&self) -> &[u8] {
        self.paper.as_ref().unwrap_or(&self.px)
    }

    /// Turning it all the way around changes nothing.
    fn edited(&self) -> bool {
        self.cropped || self.turns != 0
    }
}

/// What was asked for while there was unsaved work.
#[derive(Clone, PartialEq, Debug)]
enum Then {
    Close,
    Ask,
    Go(PathBuf),
}

/// What the mouse drags.
#[derive(Clone, Copy, PartialEq)]
enum Drag {
    /// Where the picture was held, and what stood in the middle then.
    Pan((f32, f32), (f32, f32)),
    /// First corner of the area to keep, on the picture.
    Corner((f32, f32)),
}

pub struct Pictures {
    frame: Frame,
    reader: Reader,
    shown: Shown,
    /// The file on the table, or being read.
    path: Option<PathBuf>,
    picture: Option<Picture>,
    /// Pictures of the folder, and which one of them is open.
    folder: Folder,
    now: usize,
    /// The next one, read beforehand.
    ahead: Option<(PathBuf, Raw)>,
    /// Last moved towards the end of the folder.
    forward: bool,
    zoom: f32,
    middle: (f32, f32),
    /// The area to keep is being chosen; None inside until something is dragged.
    crop: Option<Option<[f32; 4]>>,
    drag: Option<Drag>,
    hover: Option<Part>,
    down: Option<Part>,
    note: Option<String>,
    asks: Option<Then>,
}

impl Pictures {
    pub fn new(hwnd: HWND, path: Option<PathBuf>) -> Result<Self> {
        let wanted = |screen: (f32, f32)| ((screen.0 * SHARE).clamp(view::LEAST.0, 1400.0), (screen.1 * SHARE).clamp(view::LEAST.1, 950.0));
        let mut p = Self::with(Frame::new(hwnd, Own::Pictures, wanted, Some(view::LEAST))?);
        if let Some(path) = path {
            p.go_to(path);
        }
        p.frame.show();
        Ok(p)
    }

    fn with(frame: Frame) -> Self {
        let reader = Reader::start(frame.hwnd);
        Self { frame, reader, shown: Shown::Nothing, path: None, picture: None, folder: Folder::default(), now: 0, ahead: None, forward: true, zoom: 1.0, middle: (0.0, 0.0), crop: None, drag: None, hover: None, down: None, note: None, asks: None }
    }

    fn lens(&self) -> Lens {
        let side = self.picture.as_ref().map_or((1, 1), |p| (p.w, p.h));
        Lens { zoom: self.zoom, middle: self.middle, scale: self.frame.scale, room: view::table(self.frame.size), side }
    }

    /// Changes how the picture is seen.
    fn see(&mut self, f: impl FnOnce(&mut Lens)) {
        let mut l = self.lens();
        f(&mut l);
        (self.zoom, self.middle, self.frame.dirty) = (l.zoom, l.middle, true);
    }

    fn say(&mut self, text: &str) {
        self.note = Some(text.into());
        self.frame.dirty = true;
        unsafe { SetTimer(Some(self.frame.hwnd), T_NOTE, NOTE_MS, None) };
    }

    fn edited(&self) -> bool {
        self.picture.as_ref().is_some_and(Picture::edited)
    }

    fn name_window(&mut self) {
        let name = self.path.as_ref().and_then(|p| p.file_name()).map(|n| n.to_string_lossy().into_owned());
        let title = name.unwrap_or_else(|| Own::Pictures.name().into());
        self.frame.name(&if self.edited() { format!("{title} •") } else { title });
    }

    /// Opens a file and finds the ones beside it.
    fn go_to(&mut self, path: PathBuf) {
        // Explorer and the command line may give a path relative to where they stand.
        let path = std::path::absolute(&path).unwrap_or(path);
        (self.path, self.crop, self.drag) = (Some(path.clone()), None, None);
        self.look_around();
        // What was done to the one before is saved or given up by now, even while it still stands there.
        if let Some(p) = &mut self.picture {
            (p.turns, p.cropped) = (0, false);
        }
        match self.ahead.take_if(|a| a.0 == path) {
            Some((_, raw)) => self.put(Ok(raw)),
            None => self.shown = Shown::Reading,
        }
        let ahead = self.beside(self.forward).filter(|a| *a != path);
        let wanted = if self.shown == Shown::Reading { Some(path) } else { None };
        self.reader.read(wanted.into_iter().chain(ahead).collect());
        self.frame.dirty = true;
    }

    /// Pictures may have come to the folder or left it.
    fn look_around(&mut self) {
        let Some(path) = &self.path else { return };
        self.folder.look(path);
        self.now = self.folder.place(path);
        self.frame.dirty = true;
    }

    /// The next or previous picture; after the last comes the first.
    fn beside(&self, forward: bool) -> Option<PathBuf> {
        let n = self.folder.all.len();
        self.folder.all.get((self.now + if forward { 1 } else { n.max(1) - 1 }) % n.max(1)).cloned()
    }

    fn step(&mut self, forward: bool) {
        if self.crop.is_some() {
            return;
        }
        self.look_around();
        if self.folder.all.len() < 2 {
            return;
        }
        self.forward = forward;
        if let Some(p) = self.beside(forward) {
            self.leave_for(Then::Go(p));
        }
    }

    /// To the first or the last one.
    fn jump(&mut self, last: bool) {
        if self.crop.is_some() {
            return;
        }
        self.look_around();
        let i = if last { self.folder.all.len().saturating_sub(1) } else { 0 };
        if let Some(p) = self.folder.all.get(i).filter(|_| i != self.now).cloned() {
            self.leave_for(Then::Go(p));
        }
    }

    /// Something the reader finished.
    fn received(&mut self) {
        while let Ok((path, raw)) = self.reader.got.try_recv() {
            if self.path.as_ref() == Some(&path) {
                if self.shown == Shown::Reading {
                    self.put(raw);
                }
            } else if let Ok(raw) = raw {
                self.ahead = Some((path, raw));
            }
        }
    }

    /// A picture that was just read goes on the table.
    fn put(&mut self, raw: Result<Raw>) {
        match raw {
            Ok(raw) => {
                self.replace(Some(Picture::new(raw)));
                self.shown = Shown::Picture;
                self.see(|l| l.fit(false));
            }
            Err(e) => {
                log::line(&format!("pictures could not open one: {e}"));
                self.replace(None);
                self.shown = Shown::Failed;
            }
        }
        self.frame.dirty = true;
    }

    fn replace(&mut self, new: Option<Picture>) {
        let old = std::mem::replace(&mut self.picture, new);
        if let (Some(g), Some(p)) = (&mut self.frame.gfx, old) {
            g.forget(p.id);
        }
    }

    fn turn(&mut self, right: bool) {
        let Some(p) = &self.picture else { return };
        let (w, h, px) = packed::turned((p.w, p.h), &p.px, if right { packed::RIGHT } else { packed::LEFT });
        let turns = (p.turns + if right { 1 } else { 3 }) % 4;
        self.replace(Some(Picture { turns, cropped: p.cropped, ..Picture::new((w, h, px)) }));
        self.crop = self.crop.map(|_| None);
        self.see(|l| l.fit(false));
    }

    fn cut(&mut self) {
        let Some(chosen) = self.crop.take() else { return };
        self.frame.dirty = true;
        let (Some([left, top, right, bottom]), Some(p)) = (chosen, &self.picture) else { return };
        let [l, t, r, b] = [left, top, right, bottom].map(|v| v.round() as usize);
        let wide = p.w as usize;
        let px = (t..b).flat_map(|y| &p.px[(y * wide + l) * 4..(y * wide + r) * 4]).copied().collect();
        self.replace(Some(Picture { cropped: true, turns: p.turns, ..Picture::new(((r - l) as u32, (b - t) as u32, px)) }));
        self.see(|l| l.fit(false));
    }

    /// True if it is on the disk now.
    fn save(&mut self) -> bool {
        let (Some(p), Some(from)) = (&self.picture, &self.path) else { return false };
        let Some(to) = files::ask_save_beside(self.frame.hwnd, from) else { return false };
        match files::write(&to, p.w, p.h, &p.px) {
            Ok(()) => {
                if let Some(p) = &mut self.picture {
                    (p.turns, p.cropped) = (0, false);
                }
                // What was read beforehand may be the old one.
                self.ahead = None;
                self.path = Some(to);
                self.look_around();
                self.say(i18n::t("tools.paint.saved"));
                true
            }
            Err(e) => {
                log::line(&format!("pictures could not save: {e}"));
                self.say(i18n::t("editor.couldnt_save"));
                false
            }
        }
    }

    fn copy(&mut self) {
        let Some(p) = &self.picture else { return };
        let done = clips::give(self.frame.hwnd.0 as isize, &[clips::picture(p.w, p.h, p.seen())]);
        self.say(if done { i18n::t("tools.calculator.copied") } else { i18n::t("tools.paint.couldnt_copy") });
    }

    /// Paint opens the picture as it is seen here.
    fn send_to_paint(&mut self) {
        let (Some(p), Some(path)) = (&self.picture, &self.path) else { return };
        if !p.edited() {
            return own::paint(path);
        }
        match hand_over(&name_for_paint(path), p) {
            Ok(path) => own::paint(&path),
            Err(e) => {
                log::line(&format!("pictures could not hand one to paint: {e}"));
                self.say(i18n::t("tools.couldnt_open"));
            }
        }
    }

    /// Asks first if something would be lost.
    fn leave_for(&mut self, then: Then) {
        self.frame.dirty = true;
        if self.edited() {
            self.asks = Some(then);
            self.frame.come();
        } else {
            self.go(then);
        }
    }

    fn go(&mut self, then: Then) {
        self.asks = None;
        match then {
            Then::Go(p) => self.go_to(p),
            Then::Ask => {
                if let Some(p) = files::ask_open(self.frame.hwnd) {
                    self.go_to(p);
                }
            }
            Then::Close => {
                self.replace(None);
                self.frame.close();
            }
        }
    }

    fn press(&mut self, p: Part) {
        match p {
            Part::Open => self.leave_for(Then::Ask),
            Part::Left => self.turn(false),
            Part::Right => self.turn(true),
            Part::Crop => self.crop = if self.crop.is_some() { None } else { Some(None) },
            Part::Copy => self.copy(),
            Part::Paint => self.send_to_paint(),
            Part::Save if self.edited() => drop(self.save()),
            Part::Save => {}
            Part::Before => self.step(false),
            Part::Next => self.step(true),
            Part::Smaller => self.see(|l| l.step(false, middle(l))),
            Part::Larger => self.see(|l| l.step(true, middle(l))),
            Part::Fit => self.see(|l| l.fit(true)),
            Part::Apply => self.cut(),
            Part::Cancel => self.crop = None,
            Part::Stay => self.asks = None,
            Part::Discard => {
                if let Some(then) = self.asks.take() {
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
        }
        self.frame.dirty = true;
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        let ctrl = keys::ctrl();
        if self.asks.is_some() {
            return match key {
                VK_ESCAPE => self.press(Part::Stay),
                VK_RETURN => self.press(Part::SaveFirst),
                _ => {}
            };
        }
        match key {
            VK_O if ctrl => return self.press(Part::Open),
            VK_ESCAPE if self.crop.is_some() => return self.press(Part::Cancel),
            VK_ESCAPE => return self.leave_for(Then::Close),
            VK_LEFT | VK_PRIOR => return self.step(false),
            VK_RIGHT | VK_NEXT | VK_SPACE => return self.step(true),
            VK_HOME => return self.jump(false),
            VK_END => return self.jump(true),
            _ => {}
        }
        if self.shown != Shown::Picture {
            return;
        }
        match key {
            VK_S if ctrl => self.press(Part::Save),
            VK_C if ctrl => self.press(Part::Copy),
            VK_0 | VK_NUMPAD0 => self.press(Part::Fit),
            VK_RETURN => self.cut(),
            VK_R if !ctrl => self.press(Part::Right),
            VK_L if !ctrl => self.press(Part::Left),
            VK_C => self.press(Part::Crop),
            VK_P if !ctrl => self.press(Part::Paint),
            _ => {
                if let Some(larger) = keys::larger(key) {
                    self.press(if larger { Part::Larger } else { Part::Smaller });
                }
            }
        }
    }

    fn part_at(&self, (x, y): (f32, f32)) -> Option<Part> {
        view::parts(self.frame.size, self.shown, self.folder.all.len() > 1, self.crop.is_some(), self.asks.is_some()).into_iter().find(|(r, _)| r.has(x, y)).map(|(_, p)| p)
    }

    fn pressed_at(&mut self, at: (f32, f32)) {
        self.down = self.part_at(at);
        if self.down.is_none() && self.asks.is_none() && self.shown == Shown::Picture && view::table(self.frame.size).has(at.0, at.1) {
            self.drag = Some(if self.crop.is_some() { Drag::Corner(self.lens().on_picture(at)) } else { Drag::Pan(at, self.middle) });
        }
        self.frame.dirty = true;
    }

    fn moved(&mut self, at: (f32, f32)) {
        match self.drag {
            Some(Drag::Pan(from, middle)) => return self.see(|l| l.pull(from, middle, at)),
            Some(Drag::Corner(a)) => {
                let l = self.lens();
                self.crop = Some(area(a, l.on_picture(at), l.side));
                self.frame.dirty = true;
                return;
            }
            None => {}
        }
        let hover = self.part_at(at);
        self.frame.dirty |= hover != self.hover;
        self.hover = hover;
        if hover.is_none() && self.crop.is_some() && self.asks.is_none() && view::table(self.frame.size).has(at.0, at.1) {
            frame::point(IDC_CROSS);
        }
    }

    fn released(&mut self, at: (f32, f32)) {
        self.drag = None;
        let down = self.down.take();
        if let Some(p) = self.part_at(at).filter(|p| down == Some(*p)) {
            self.press(p);
        }
    }

    fn outline(&self) -> Option<crate::gfx::Rect> {
        let [left, top, right, bottom] = self.crop??;
        let l = self.lens();
        let (a, b) = (l.in_window((left, top)), l.in_window((right, bottom)));
        Some(crate::gfx::Rect::new(a.0, a.1, b.0 - a.0, b.1 - a.1))
    }
}

fn middle(l: &Lens) -> (f32, f32) {
    (l.room.x + l.room.w / 2.0, l.room.y + l.room.h / 2.0)
}

/// Whole pixels between two places on a picture; None if hardly anything is chosen.
fn area(a: (f32, f32), b: (f32, f32), side: (u32, u32)) -> Option<[f32; 4]> {
    let one = |a: f32, b: f32, side: u32| (a.min(b).clamp(0.0, side as f32).round(), a.max(b).clamp(0.0, side as f32).round());
    let ((left, right), (top, bottom)) = (one(a.0, b.0, side.0), one(a.1, b.1, side.1));
    (right - left >= LEAST_CROP && bottom - top >= LEAST_CROP).then_some([left, top, right, bottom])
}

/// Its own name, but a PNG. A dot in the name is part of it: only the ending goes.
fn name_for_paint(path: &Path) -> PathBuf {
    let mut name = path.file_stem().unwrap_or_default().to_owned();
    name.push(".png");
    name.into()
}

/// Writes a changed picture where paint can read it. Only the last one is kept.
fn hand_over(name: &Path, p: &Picture) -> Result<PathBuf> {
    let dir = std::env::temp_dir().join("WinPerch-to-paint");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(name);
    files::write(&path, p.w, p.h, &p.px)?;
    Ok(path)
}

impl Program for Pictures {
    fn moving(&self) -> bool {
        false
    }

    fn frame(&mut self) {
        if !self.frame.dirty || self.frame.gfx.is_none() {
            return;
        }
        let scene = Scene {
            size: self.frame.size,
            shown: self.shown,
            picture: self.picture.as_ref().map(|p| (p.id, (p.w, p.h), p.seen())),
            at: self.lens().place(),
            zoom: self.zoom,
            count: (self.now + 1, self.folder.all.len()),
            hover: self.hover,
            edited: self.edited(),
            cropping: self.crop.is_some(),
            outline: self.outline(),
            note: self.note.as_deref(),
            asks: self.asks.is_some(),
        };
        self.frame.paint(|g, t, _| view::draw(g, t, &scene));
    }

    fn on_message(&mut self, msg: u32, wp: WPARAM, lp: LPARAM) {
        let at = self.frame.at(lp);
        let (room, whole) = ((self.frame.size, self.frame.scale), self.lens().fits());
        let taken = msg == WM_LBUTTONDOWN && self.part_at(at).is_some();
        let own = self.frame.on(msg, wp, lp, taken);
        if (self.frame.size, self.frame.scale) != room {
            // One seen whole stays so as the window or the screen changes.
            self.see(|l| if whole { l.fit(false) } else { l.settle() });
        }
        if msg == WM_ACTIVATE && self.frame.active {
            self.look_around();
        }
        if own {
            return;
        }
        match msg {
            WM_READ => self.received(),
            WM_MOUSEMOVE => self.moved(at),
            WM_MOUSELEAVE => (self.hover, self.frame.dirty) = (None, true),
            WM_LBUTTONDOWN => self.pressed_at(at),
            WM_LBUTTONUP => self.released(at),
            WM_CAPTURECHANGED => (self.down, self.drag) = (None, None),
            WM_MOUSEWHEEL if self.asks.is_none() && self.shown == Shown::Picture => {
                let (n, at) = (keys::notches(wp), self.frame.at_screen(lp));
                self.see(|l| (0..n.abs()).for_each(|_| l.step(n > 0, at)));
            }
            WM_KEYDOWN => self.key(VIRTUAL_KEY(wp.0 as u16)),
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
        window::ask_before_closing(self.edited());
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

    fn mouse(p: &mut Pictures, msg: u32, (x, y): (f32, f32)) {
        let s = p.frame.scale;
        p.on_message(msg, WPARAM(0), LPARAM(((x * s).round() as i32 | ((y * s).round() as i32) << 16) as isize));
        p.frame();
    }

    fn drag(p: &mut Pictures, a: (f32, f32), b: (f32, f32)) {
        mouse(p, WM_LBUTTONDOWN, a);
        mouse(p, WM_MOUSEMOVE, b);
        mouse(p, WM_LBUTTONUP, b);
    }

    fn click(p: &mut Pictures, part: Part) {
        let all = view::parts(p.frame.size, p.shown, p.folder.all.len() > 1, p.crop.is_some(), p.asks.is_some());
        let r = all.into_iter().find(|x| x.1 == part).unwrap().0;
        let at = (r.x + r.w / 2.0, r.y + r.h / 2.0);
        drag(p, at, at);
    }

    /// Waits until the picture asked for is on the table.
    fn wait(p: &mut Pictures) {
        for _ in 0..500 {
            p.on_message(WM_READ, WPARAM(0), LPARAM(0));
            if p.shown != Shown::Reading {
                return p.frame();
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("the picture was not read");
    }

    fn name(p: &Pictures) -> String {
        p.path.as_ref().unwrap().file_name().unwrap().to_string_lossy().into()
    }

    #[test]
    fn a_crop_stays_on_the_picture() {
        assert_eq!(area((90.0, 60.0), (-5.0, 10.4), (80, 50)), Some([0.0, 10.0, 80.0, 50.0]));
        assert_eq!(area((10.0, 10.0), (12.0, 40.0), (80, 50)), None);
    }

    #[test]
    fn a_dot_in_the_name_is_no_ending() {
        assert_eq!(name_for_paint(Path::new("C:\\x\\WinPerch 2026-12-30 14.05.33.jpg")), PathBuf::from("WinPerch 2026-12-30 14.05.33.png"));
    }

    /// The real window on its own hidden desktop, with a folder of its own.
    fn with_pictures(desk: &'static str, f: impl FnOnce(&mut Pictures, &Path) + Send + 'static) {
        let run = move || unsafe {
            let dir = std::env::temp_dir().join(format!("{desk}-{}", std::process::id()));
            let desk = CreateDesktopW(&HSTRING::from(desk), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            RoInitialize(RO_INIT_SINGLETHREADED).unwrap();
            let _queue = glass_queue().unwrap();
            std::fs::create_dir_all(&dir).unwrap();
            let hwnd = CreateWindowExW(WS_EX_NOREDIRECTIONBITMAP, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let mut p = Pictures::with(Frame::new(hwnd, Own::Pictures, |_| (900.0, 640.0), Some(view::LEAST)).unwrap());
            p.frame();
            f(&mut p, &dir);
            drop(p);
            std::fs::remove_dir_all(&dir).unwrap();
        };
        std::thread::spawn(run).join().unwrap();
    }

    #[test]
    #[ignore = "opens a hidden desktop"]
    fn what_is_done_to_a_picture_is_not_lost_or_mixed_up() {
        with_pictures("WinPerchPicturesEditTest", |p, dir| {
            // Large, with a see-through left half.
            let px: Vec<u8> = (0..3000 * 2000).flat_map(|i| [9, 9, 9, if i % 3000 < 1500 { 0 } else { 255 }]).collect();
            files::write(&dir.join("1.png"), 3000, 2000, &px).unwrap();
            files::write(&dir.join("2.png"), 60, 50, &[1, 2, 3, 255].repeat(60 * 50)).unwrap();
            p.go_to(dir.join("1.png"));
            wait(p);
            // Seen on white, and still see-through after a turn: the left side is at the top now.
            p.press(Part::Right);
            let now = p.picture.as_ref().unwrap();
            assert_eq!((now.w, now.px[3], now.px[now.px.len() - 1], &now.seen()[..4]), (2000, 0, 255, &[255; 4][..]));
            // On a screen of another scale the whole of it is still seen whole.
            for dpi in [144, 96] {
                p.on_message(WM_DPICHANGED, WPARAM(dpi | dpi << 16), LPARAM(0));
                assert!(p.lens().fits(), "{dpi} {}", p.zoom);
            }
            // Enter with nothing chosen ends the crop, and that is drawn.
            p.press(Part::Crop);
            p.frame();
            p.on_message(WM_KEYDOWN, WPARAM(VK_RETURN.0 as usize), LPARAM(0));
            assert!(p.crop.is_none() && p.frame.dirty);
            // Closed while minimised: the question is on the screen.
            p.frame.show();
            unsafe {
                let _ = ShowWindow(p.frame.hwnd, SW_MINIMIZE);
            }
            p.on_message(WM_CLOSE, WPARAM(0), LPARAM(0));
            window::settle();
            assert!(p.asks == Some(Then::Close) && !unsafe { IsIconic(p.frame.hwnd) }.as_bool());
            p.press(Part::Stay);
            // Given up: nothing is unsaved any more, even before the next one has been read.
            p.step(true);
            assert!(p.asks.is_some());
            p.ahead = None;
            p.press(Part::Discard);
            assert!(p.shown == Shown::Reading && !p.edited());
            wait(p);
            assert_eq!(name(p), "2.png");
            // One that came to the folder meanwhile is found when the window is used again.
            std::thread::sleep(std::time::Duration::from_millis(30));
            files::write(&dir.join("10.png"), 70, 50, &[1, 2, 3, 255].repeat(70 * 50)).unwrap();
            p.on_message(WM_ACTIVATE, WPARAM(WA_ACTIVE as usize), LPARAM(0));
            assert_eq!((p.folder.all.len(), p.now), (3, 1));
            p.on_message(WM_KEYDOWN, WPARAM(VK_END.0 as usize), LPARAM(0));
            wait(p);
            assert_eq!(name(p), "10.png");
            // Small turns of the wheel add up to a step; "+" is where it lies on this keyboard.
            let turn = |p: &mut Pictures| p.on_message(WM_MOUSEWHEEL, WPARAM(10 << 16), LPARAM(0));
            let zoom = p.zoom;
            (0..11).for_each(|_| turn(p));
            assert_eq!(p.zoom, zoom);
            turn(p);
            assert_eq!(p.zoom, 1.5);
            let plus = unsafe { VkKeyScanW('+' as u16) };
            keys::hold(if plus >> 8 & 1 == 1 { &[VK_SHIFT] } else { &[] });
            p.on_message(WM_KEYDOWN, WPARAM((plus & 0xff) as usize), LPARAM(0));
            keys::hold(&[]);
            assert_eq!(p.zoom, 2.0);
        });
    }

    /// Nothing is copied.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn a_folder_from_first_to_last() {
        with_pictures("WinPerchPicturesTest", |p, dir| {
            for (n, w) in [("1.png", 40u32), ("2.png", 60), ("10.jpg", 80)] {
                files::write(&dir.join(n), w, 50, &(0..w * 50).flat_map(|i| [(i % w) as u8, (i / w) as u8, 9, 255]).collect::<Vec<_>>()).unwrap();
            }
            std::fs::write(dir.join("3.png"), b"broken").unwrap();
            p.go_to(dir.join("1.png"));
            wait(p);
            let side = |p: &Pictures| p.picture.as_ref().map(|p| (p.w, p.h));
            assert_eq!((side(p), p.folder.all.len(), p.zoom), (Some((40, 50)), 4, 1.0));
            // On, back over the first to the last, and past a broken one.
            click(p, Part::Next);
            wait(p);
            assert_eq!((name(p), side(p)), ("2.png".into(), Some((60, 50))));
            p.on_message(WM_KEYDOWN, WPARAM(VK_RIGHT.0 as usize), LPARAM(0));
            wait(p);
            assert_eq!((name(p), p.shown), ("3.png".into(), Shown::Failed));
            p.on_message(WM_KEYDOWN, WPARAM(VK_RIGHT.0 as usize), LPARAM(0));
            wait(p);
            assert_eq!((name(p), side(p)), ("10.jpg".into(), Some((80, 50))));
            p.on_message(WM_KEYDOWN, WPARAM(VK_RIGHT.0 as usize), LPARAM(0));
            wait(p);
            assert_eq!(name(p), "1.png");
            // Quick steps end at the last one asked for.
            (0..3).for_each(|_| p.step(true));
            wait(p);
            assert_eq!((name(p), side(p)), ("10.jpg".into(), Some((80, 50))));
            p.go_to(dir.join("2.png"));
            wait(p);
            // Four turns are none.
            (0..4).for_each(|_| click(p, Part::Right));
            assert!(!p.edited() && side(p) == Some((60, 50)));
            click(p, Part::Left);
            assert!(p.edited() && side(p) == Some((50, 60)));
            click(p, Part::Right);
            // Crop, given up and applied.
            click(p, Part::Crop);
            click(p, Part::Cancel);
            assert!(p.crop.is_none() && !p.edited());
            click(p, Part::Crop);
            let (a, b) = (p.lens().in_window((10.0, 5.0)), p.lens().in_window((30.0, 45.0)));
            drag(p, a, b);
            click(p, Part::Apply);
            assert_eq!(side(p), Some((20, 40)));
            assert_eq!(p.picture.as_ref().unwrap().px[..4], [10, 5, 9, 255]);
            // Leaving asks; staying keeps the crop, not saving moves on and leaves the file as it was.
            click(p, Part::Next);
            assert!(p.asks.is_some() && side(p) == Some((20, 40)));
            click(p, Part::Stay);
            assert!(p.asks.is_none() && p.edited());
            click(p, Part::Before);
            click(p, Part::Discard);
            wait(p);
            assert_eq!((name(p), files::read(&dir.join("2.png")).unwrap().0), ("1.png".into(), 60));
            // Zoom by wheel, drag, and back to the whole.
            for _ in 0..7 {
                p.see(|l| l.step(true, middle(l)));
            }
            let before = p.middle;
            let c = middle(&p.lens());
            drag(p, c, (c.0, c.1 - 60.0));
            assert!(p.zoom == 16.0 && p.middle != before, "{} {before:?}", p.zoom);
            click(p, Part::Fit);
            assert!(p.lens().fits() && p.frame.gfx.is_some());
        });
    }
}
