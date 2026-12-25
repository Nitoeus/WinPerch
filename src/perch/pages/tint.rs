//! Colour picker of the settings: any colour for the accent, the background and the sound bars, by hand or typed.

use super::settings::layout::{BODY, GAP, SIDE, TITLE_H, head_button, view};
use super::*;
use crate::hue::{self, Hsv};
use crate::input::Input;
use crate::options::{self, Opt};
use crate::size::{self, Dye};
use crate::window::{self, WM_SIZES};
use crate::{dock, perch};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, SetForegroundWindow};

/// Letters of "#4CC2FF".
const HEX_MOST: usize = 7;

const X: f32 = BODY.x + SIDE;
const W: f32 = BODY.w - 2.0 * SIDE;
const PILL_W: f32 = 92.0;
const TRAY: Rect = Rect::new(BODY.x + BODY.w - 2.0 * PILL_W - 6.0, BODY.y, 2.0 * PILL_W + 6.0, 28.0);
const SAMPLE_W: f32 = 56.0;

/// Where the parts of the picker stand.
struct Spots {
    back: Rect,
    area: Rect,
    /// Saturation to the right, brightness upwards.
    shade: Rect,
    hue: Rect,
    line: Rect,
    hex: Rect,
    recent: Rect,
}

/// Under the preview of the sound bars there is less room: the way back moves up to the name of the section and the
/// recent colours go without a title.
fn spots(dye: Dye) -> Spots {
    let low = dye == Dye::Bars;
    let back = if low { Rect { x: head_button().x + head_button().w - 84.0, w: 84.0, ..head_button() } } else { Rect::new(BODY.x, BODY.y, 84.0, 28.0) };
    let (top, shade_h, title) = if low { (view(Section::Wave).y, 86.0, 0.0) } else { (back.y + back.h + GAP, 124.0, TITLE_H) };
    let area = Rect::new(BODY.x, top, BODY.w, shade_h + 94.0);
    let shade = Rect::new(X, area.y + 12.0, W, shade_h);
    let hue = Rect::new(X, shade.y + shade.h + 12.0, W, 14.0);
    let line = Rect::new(X, hue.y + hue.h + 12.0, W, 32.0);
    let hex = Rect::new(X + SAMPLE_W + 12.0, line.y, 104.0, line.h);
    let recent = Rect::new(BODY.x, area.y + area.h + GAP + title, BODY.w, 44.0);
    Spots { back, area, shade, hue, line, hex, recent }
}
const SIDES: [Dye; 2] = [Dye::Accent, Dye::Ground];

const WHITE: Color = Color::hex(0xFFFFFF);
const BLACK: Color = Color::hex(0x000000);

/// Clickable places of the picker.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pick {
    Back,
    /// What the colour is for.
    For(Dye),
    Shade,
    Hue,
    Hex,
    Recent(usize),
}

impl Pick {
    pub fn drags(self) -> bool {
        matches!(self, Pick::Shade | Pick::Hue)
    }
}

/// The open picker.
pub struct Tint {
    dye: Dye,
    color: Hsv,
    /// The colour it was opened with.
    from: u32,
    hex: Input,
    /// The keyboard writes into the box.
    pub typing: bool,
    recent: Vec<u32>,
}

impl Tint {
    pub fn new(dye: Dye, light: bool) -> Self {
        let from = now(dye, light);
        let mut color = Hsv::default();
        color.take(from);
        Self { dye, color, from, hex: hue::text(from).into(), typing: false, recent: size::recent() }
    }
}

fn worn(dye: Dye) -> bool {
    match dye {
        Dye::Accent => size::accent() == size::OWN_ACCENT,
        Dye::Ground => size::ground() == size::OWN_GROUND,
        Dye::Bars => options::get(Opt::WaveColor) == options::OWN_BARS,
    }
}

/// The colour as it is seen: made readable where text needs it.
fn shown(dye: Dye, light: bool) -> Color {
    let back = size::surface(size::ground(), light);
    let accent = || size::accent_on(size::accent(), back, light);
    match dye {
        Dye::Accent => accent(),
        Dye::Ground => back,
        Dye::Bars => dye.picked().map_or_else(accent, Color::hex),
    }
}

/// The colour as it was picked; that of the theme if it is not the user's own.
fn now(dye: Dye, light: bool) -> u32 {
    dye.picked().filter(|_| worn(dye)).unwrap_or_else(|| shown(dye, light).rgb())
}

fn pill(i: usize) -> Rect {
    Rect::new(TRAY.x + 3.0 + i as f32 * PILL_W, TRAY.y + 3.0, PILL_W, TRAY.h - 6.0)
}

fn recent_at(card: Rect, i: usize) -> Rect {
    let step = W / size::RECENT_MOST as f32;
    Rect::new(X + i as f32 * step, card.y + 6.0, step, 32.0)
}

fn hex_line(r: Rect) -> Rect {
    Rect::new(r.x + 12.0, r.y, r.w - 20.0, r.h)
}

pub fn zones(p: &Tint, z: &mut Vec<(Rect, Act)>) {
    let at = spots(p.dye);
    // The sound bars have no other side.
    let sides: &[Dye] = if p.dye == Dye::Bars { &[] } else { &SIDES };
    z.extend(sides.iter().copied().enumerate().map(|(i, d)| (pill(i), Act::Pick(Pick::For(d)))));
    z.extend([(at.back, Pick::Back), (at.shade, Pick::Shade), (at.hue.inset(-4.0), Pick::Hue), (at.hex, Pick::Hex)].map(|(r, p)| (r, Act::Pick(p))));
    z.extend((0..p.recent.len()).map(|i| (recent_at(at.recent, i), Act::Pick(Pick::Recent(i)))));
}

impl App {
    pub(in crate::perch) fn open_tint(&mut self, dye: Dye) {
        self.leave_tint();
        self.scene.tint = Some(Tint::new(dye, !self.scene.dark));
        self.scene.hover = None;
        self.dirty = true;
    }

    /// Closes the picker; a colour that was changed is kept among the recent ones.
    pub(in crate::perch) fn leave_tint(&mut self) {
        self.end_hex();
        size::set_dyeing(false);
        if let Some(p) = self.scene.tint.take() {
            self.dirty = true;
            if p.color.rgb() != p.from {
                p.dye.save();
                size::remember(p.color.rgb());
            }
        }
    }

    pub(super) fn pick(&mut self, what: Pick) {
        let Some(p) = &mut self.scene.tint else { return };
        match what {
            Pick::Back => {
                self.leave_tint();
                self.scene.hover = None;
            }
            Pick::For(d) if d != p.dye => self.open_tint(d),
            Pick::Recent(i) => {
                if let Some(rgb) = p.recent.get(i).copied() {
                    p.color.take(rgb);
                    self.dye();
                    self.keep_dye();
                }
            }
            Pick::Hex => {
                let new = !std::mem::replace(&mut p.typing, true);
                if let Some(g) = &mut self.gfx {
                    p.hex.click(g, TYPED, self.cursor.0 - hex_line(spots(p.dye).hex).x);
                }
                if new {
                    self.take_focus();
                }
            }
            _ => {}
        }
        self.dirty = true;
    }

    /// The hand moves over the area or the line of hues.
    pub(super) fn drag_tint(&mut self, what: Pick) {
        let ((x, y), Some(p)) = (self.cursor, &mut self.scene.tint) else { return };
        let Spots { shade, hue, .. } = spots(p.dye);
        match what {
            Pick::Shade => (p.color.s, p.color.v) = (part(shade, x), 1.0 - ((y - shade.y) / shade.h).clamp(0.0, 1.0)),
            Pick::Hue => p.color.h = part(hue, x),
            _ => return,
        }
        size::set_dyeing(true);
        self.dye();
    }

    pub(super) fn drop_tint(&mut self) {
        size::set_dyeing(false);
        self.keep_dye();
    }

    fn keep_dye(&self) {
        if let Some(p) = self.scene.tint.as_ref().filter(|p| worn(p.dye)) {
            p.dye.save();
        }
    }

    /// Puts the picked colour on, here and on the dock.
    fn dye(&mut self) {
        let Some(p) = &mut self.scene.tint else { return };
        let rgb = p.color.rgb();
        if !p.typing {
            p.hex = hue::text(rgb).into();
        }
        let new = p.dye.pick(rgb);
        if !worn(p.dye) {
            p.dye.wear(!self.scene.dark);
        } else if !new {
            return;
        }
        window::tell(perch::CLASS, WM_SIZES, 2);
        window::tell(dock::CLASS, WM_SIZES, 2);
        self.dirty = true;
    }

    /// The box lets go of the keyboard; the window the user came from gets it back.
    pub(in crate::perch) fn end_hex(&mut self) {
        let Some(p) = self.scene.tint.as_mut().filter(|p| p.typing) else { return };
        p.typing = false;
        p.hex = hue::text(p.color.rgb()).into();
        self.dirty = true;
        self.keep_dye();
        unsafe {
            if GetForegroundWindow() == self.hwnd {
                let _ = SetForegroundWindow(self.came_from);
            }
        }
    }

    /// True if the box took the key.
    pub(in crate::perch) fn hex_key(&mut self, key: VIRTUAL_KEY, ctrl: bool) -> bool {
        let Some(p) = self.scene.tint.as_mut().filter(|p| p.typing) else { return false };
        match key {
            VK_ESCAPE | VK_RETURN => self.end_hex(),
            VK_V if ctrl => {
                if let Some(rgb) = crate::clips::take_text(self.hwnd.0 as isize).and_then(|t| hue::parse(&t)) {
                    p.hex = hue::text(rgb).into();
                    self.hex_typed();
                }
            }
            _ => {
                if p.hex.key(key, ctrl) && key == VK_DELETE {
                    self.hex_typed();
                }
            }
        }
        self.dirty = true;
        true
    }

    /// True if the box took the letter.
    pub(in crate::perch) fn hex_char(&mut self, unit: u32) -> bool {
        const CTRL_BACKSPACE: char = '\u{7f}';
        let Some(p) = self.scene.tint.as_mut().filter(|p| p.typing) else { return false };
        match char::from_u32(unit) {
            Some('\u{8}') => drop(p.hex.erase()),
            Some(CTRL_BACKSPACE) => p.hex.clear(),
            Some(c) if c == '#' || c.is_ascii_hexdigit() => drop(p.hex.write([c.to_ascii_uppercase()], HEX_MOST)),
            _ => return true,
        }
        self.hex_typed();
        true
    }

    /// Every whole colour is put on while typing. The short form waits: it is also the start of a long one.
    fn hex_typed(&mut self) {
        self.dirty = true;
        let Some(p) = &mut self.scene.tint else { return };
        if let Some(rgb) = hue::parse(&p.hex).filter(|_| p.hex.trim_start_matches('#').len() == 6) {
            p.color.take(rgb);
            self.dye();
        }
    }
}

pub fn draw(g: &mut Gfx, s: &Scene, p: &Tint) {
    let (t, at) = (&s.theme(), &spots(p.dye));
    let over = |what: Pick| s.hover == Some(Act::Pick(what));
    plate::button(g, t, at.back, "", over(Pick::Back));
    g.icon('\u{E76B}', Rect::new(at.back.x + 10.0, at.back.y, 14.0, at.back.h), 100, t.ink);
    g.text(i18n::t("perch.pages.tint.back"), Rect::new(at.back.x + 30.0, at.back.y, at.back.w - 34.0, at.back.h), SMALL, t.ink);
    if p.dye != Dye::Bars {
        sides(g, t, p, over);
    }
    card(g, t, at.area, R_LARGE);
    area(g, at, p);
    line(g, s, t, at, p);
    recents(g, t, at.recent, p, over);
}

/// What the colour is for.
fn sides(g: &mut Gfx, t: &Theme, p: &Tint, over: impl Fn(Pick) -> bool) {
    g.fill(TRAY, R_MEDIUM, t.veil.a(0.06));
    for (i, d) in SIDES.into_iter().enumerate() {
        let name = i18n::t(if d == Dye::Accent { "perch.pages.settings.accent" } else { "perch.pages.tint.background" });
        plate::choice(g, t, pill(i), name, p.dye == d, over(Pick::For(d)));
    }
}

fn area(g: &mut Gfx, at: &Spots, p: &Tint) {
    let full = Hsv { s: 1.0, v: 1.0, ..p.color }.color();
    g.across(at.shade, R_MEDIUM, &[(0.0, WHITE), (1.0, full)]);
    g.fade(at.shade, R_MEDIUM, BLACK.a(0.0), BLACK);
    let hues: Vec<_> = (0..=6).map(|i| (i as f32 / 6.0, Hsv { h: i as f32 / 6.0, s: 1.0, v: 1.0 }.color())).collect();
    g.across(at.hue, at.hue.h / 2.0, &hues);
    knob(g, at.shade.x + at.shade.w * p.color.s, at.shade.y + at.shade.h * (1.0 - p.color.v), p.color.color());
    // Its middle stays above the line at both ends.
    let half = at.hue.h / 2.0;
    knob(g, (at.hue.x + at.hue.w * p.color.h).clamp(at.hue.x + half, at.hue.x + at.hue.w - half), at.hue.y + half, full);
}

fn knob(g: &Gfx, x: f32, y: f32, c: Color) {
    for (half, c) in [(10.5, BLACK.a(0.10)), (9.5, BLACK.a(0.18)), (8.5, WHITE), (6.0, c)] {
        g.fill(Rect::new(x - half, y - half, 2.0 * half, 2.0 * half), half, c);
    }
}

/// The colour before and now, its box, and a word when it is shown in another shade.
fn line(g: &mut Gfx, s: &Scene, t: &Theme, at: &Spots, p: &Tint) {
    let seen = shown(p.dye, t.light);
    let sample = Rect { w: SAMPLE_W, ..at.line };
    g.push_clip(sample, R_SMALL);
    g.fill(Rect { w: SAMPLE_W / 2.0, ..sample }, 0.0, Color::hex(p.from));
    g.fill(Rect { x: sample.x + SAMPLE_W / 2.0, w: SAMPLE_W / 2.0, ..sample }, 0.0, seen);
    g.pop_clip();
    g.fill(at.hex, R_SMALL, t.veil.a(if t.light { 0.06 } else { 0.08 }));
    if p.typing {
        g.stroke(at.hex, R_SMALL, 1.5, s.accent());
    } else {
        plate::hover(g, t, at.hex, R_SMALL, s.hover == Some(Act::Pick(Pick::Hex)));
    }
    p.hex.draw(g, hex_line(at.hex), TYPED, t.ink, p.typing.then_some(s.accent()));
    if worn(p.dye) && seen.rgb() != p.color.rgb() {
        let x = at.hex.x + at.hex.w + 12.0;
        g.text(i18n::t("perch.pages.tint.adjusted"), Rect::new(x, at.line.y, at.line.x + at.line.w - x, at.line.h), TINY, t.dim);
    }
}

fn recents(g: &mut Gfx, t: &Theme, r: Rect, p: &Tint, over: impl Fn(Pick) -> bool) {
    if p.dye != Dye::Bars {
        g.text(i18n::t("perch.pages.tint.recent"), Rect::new(r.x + 2.0, r.y - TITLE_H, r.w - 4.0, TITLE_H), CAPTION, t.dim);
    }
    card(g, t, r, R_LARGE);
    if p.recent.is_empty() {
        return g.text(i18n::t("perch.pages.tint.no_recent"), Rect::new(X, r.y, W, r.h), SMALL, t.dim);
    }
    for (i, rgb) in p.recent.iter().enumerate() {
        let dot = plate::grown(around(recent_at(r, i), 22.0), over(Pick::Recent(i)));
        g.fill(dot, dot.w / 2.0, Color::hex(*rgb));
    }
}

#[cfg(test)]
pub fn sample(dye: Dye, rgb: u32) -> Tint {
    let mut color = Hsv::default();
    color.take(rgb);
    Tint { dye, color, from: 0x4CC2FF, hex: hue::text(rgb).into(), typing: true, recent: vec![0xE0457B, 0x3CC46A, 0xFFC61A, 0x1D2B4A] }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perch::*;
    use std::sync::mpsc::channel;

    /// The perch itself on a hidden desktop, without its services: a colour is picked with the mouse and typed.
    #[test]
    #[ignore = "opens a hidden desktop"]
    fn a_colour_is_picked_dragged_and_typed() {
        use windows::Win32::System::StationsAndDesktops::{CreateDesktopW, DESKTOP_CONTROL_FLAGS, SetThreadDesktop};
        let run = || unsafe {
            let desk = CreateDesktopW(w!("WinPerchTintTest"), None, None, DESKTOP_CONTROL_FLAGS(0), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
            let hwnd = CreateWindowExW(WS_EX_NOACTIVATE, w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let (tx, news) = channel();
            let wires = Wires { media: channel().0, audio: channel().0, bright: channel().0, radio: channel().0, clip: channel().0, notes: channel().0, badges: channel().0, stats: channel().0 };
            let mut app = App::with(hwnd, None, Outbox { tx, hwnd: hwnd.0 as isize }, news, wires);
            (app.scene.view, app.scene.section, app.scene.dark) = (View::Settings, Section::Look, true);
            size::wear(size::LIKE_WINDOWS, 1);
            let at = |x: f32, y: f32| LPARAM((x as isize) | (y as isize) << 16);
            let place = |app: &App, act: Act| crate::perch::view::zones(&app.scene).into_iter().find(|(_, a)| *a == act).unwrap().0;
            let click = |app: &mut App, act: Act| {
                let r = place(app, act);
                let to = at(r.x + r.w / 2.0, r.y + r.h / 2.0);
                app.on_message(WM_LBUTTONDOWN, WPARAM(0), to);
                app.on_message(WM_LBUTTONUP, WPARAM(0), to);
            };
            // Opening it changes no colour yet.
            let before = size::accent_on(1, size::surface(0, false), false).rgb();
            click(&mut app, Act::Accent(size::OWN_ACCENT));
            assert_eq!((size::accent(), Dye::Accent.picked()), (size::OWN_ACCENT, Some(before)));
            assert!(app.scene.tint.is_some());
            let Spots { shade, hue, .. } = spots(Dye::Accent);
            // Dragged past the corner: full colour, then the hue of green.
            app.on_message(WM_LBUTTONDOWN, WPARAM(0), at(shade.x + 20.0, shade.y + 60.0));
            app.on_message(WM_MOUSEMOVE, WPARAM(0), at(shade.x + shade.w + 90.0, 0.0));
            assert!(size::dyeing());
            app.on_message(WM_LBUTTONUP, WPARAM(0), at(0.0, 0.0));
            assert!(!size::dyeing());
            app.on_message(WM_LBUTTONDOWN, WPARAM(0), at(hue.x + hue.w / 3.0, hue.y + 5.0));
            app.on_message(WM_LBUTTONUP, WPARAM(0), at(0.0, 0.0));
            let c = Color::hex(Dye::Accent.picked().unwrap());
            assert!(c.1 == 1.0 && c.0 < 0.05 && c.2 < 0.05, "{c:?}");
            assert_eq!(sys::text("own-accent"), Dye::Accent.picked().map(hue::text));
            // Typed; the letters that do not belong are left out.
            click(&mut app, Act::Pick(Pick::Hex));
            assert!(app.scene.typing());
            app.on_message(WM_CHAR, WPARAM(0x7f), LPARAM(0));
            for l in "#12z34g".chars() {
                app.on_message(WM_CHAR, WPARAM(l as usize), LPARAM(0));
            }
            assert_eq!(Color::hex(Dye::Accent.picked().unwrap()), c);
            for l in "ab".chars() {
                app.on_message(WM_CHAR, WPARAM(l as usize), LPARAM(0));
            }
            assert_eq!(Dye::Accent.picked(), Some(0x1234AB));
            app.on_message(WM_KEYDOWN, WPARAM(VK_RETURN.0 as usize), LPARAM(0));
            assert!(!app.scene.typing() && app.scene.tint.is_some());
            // Looking at the background does not change it.
            click(&mut app, Act::Pick(Pick::For(Dye::Ground)));
            assert_eq!(size::ground(), size::LIKE_WINDOWS);
            click(&mut app, Act::Pick(Pick::Recent(0)));
            assert_eq!((size::ground(), Dye::Ground.picked(), size::accent()), (size::OWN_GROUND, Some(0x1234AB), size::OWN_ACCENT));
            click(&mut app, Act::Pick(Pick::Back));
            assert!(app.scene.tint.is_none());
            assert_eq!(size::recent()[0], 0x1234AB);
            // The sound bars: a colour of their own, shown as it is, and back to their section.
            (app.scene.section, app.scene.top) = (Section::Wave, 99);
            options::set(Opt::Wave, 1);
            click(&mut app, Act::Set(Opt::WaveColor, options::OWN_BARS));
            assert!(app.scene.tint.is_some() && options::get(Opt::WaveColor) == options::OWN_BARS);
            let Spots { shade, .. } = spots(Dye::Bars);
            app.on_message(WM_LBUTTONDOWN, WPARAM(0), at(shade.x + 20.0, shade.y + 20.0));
            app.on_message(WM_MOUSEMOVE, WPARAM(0), at(shade.x + 40.0, shade.y + shade.h + 50.0));
            app.on_message(WM_LBUTTONUP, WPARAM(0), at(0.0, 0.0));
            let look = crate::dock::wave::look::Look::now();
            assert_eq!((Dye::Bars.picked(), look.color(&app.scene.theme(), 0, 9).rgb()), (Some(0), 0));
            click(&mut app, Act::Pick(Pick::Recent(0)));
            click(&mut app, Act::Pick(Pick::Back));
            assert!(app.scene.tint.is_none() && app.scene.section == Section::Wave);
            assert_eq!((Dye::Bars.picked(), Dye::Accent.picked(), size::accent()), (Some(0x1234AB), Some(0x1234AB), size::OWN_ACCENT));
            // Everything is there after a restart.
            Dye::Accent.pick(0);
            Dye::Ground.pick(0);
            Dye::Bars.pick(0);
            options::load();
            size::wear(0, 0);
            size::load();
            assert_eq!((size::accent(), size::ground()), (size::OWN_ACCENT, size::OWN_GROUND));
            assert_eq!((Dye::Accent.picked(), Dye::Ground.picked()), (Some(0x1234AB), Some(0x1234AB)));
            assert_eq!((Dye::Bars.picked(), options::get(Opt::WaveColor)), (Some(0x1234AB), options::OWN_BARS));
            size::reset();
            std::mem::forget(app);
        };
        std::thread::spawn(run).join().unwrap();
    }
}