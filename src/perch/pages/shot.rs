//! Taking screenshots and the latest one.

use super::*;
use crate::options::{self, Opt};
use crate::shot::{self, What};
use crate::window::{self, WM_PICTURES};
use crate::{editor, ocr, picker, sides};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, GetForegroundWindow, SetWindowDisplayAffinity, WDA_EXCLUDEFROMCAPTURE, WDA_NONE};

pub struct Shot;

impl Page for Shot {
    fn view(&self) -> View {
        View::Shot
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.shot.screenshot")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{E722}')
    }

    fn height(&self, _: &Scene) -> f32 {
        BOARD.y + BOARD.h + 16.0
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        z.extend(shoots(s).into_iter().map(|b| (b.at, b.act)));
        if s.shot.is_some() {
            z.extend(SHOT_ACTS.iter().enumerate().map(|(i, a)| (shot_button(i), a.0)));
        }
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        shot_page(g, s);
    }

    fn opened(&self, app: &mut App) {
        app.scene.screen_list = sides::list();
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        match act {
            Act::Shoot(what) => app.shoot(what),
            Act::PickColor => app.pick_color(),
            Act::OpenShot => app.open_shot(false),
            Act::RevealShot => app.open_shot(true),
            Act::EditShot | Act::ReadShot => {
                let Some(path) = app.scene.shot.as_ref().map(|s| s.path.clone()) else { return true };
                // The bubble telling the result needs the page closed.
                app.close(false);
                let start = if act == Act::EditShot { editor::open } else { ocr::start };
                start(path, app.out.clone());
            }
            Act::ConvertShot => {
                let all = app.scene.shot.iter().map(|s| s.path.clone()).collect();
                app.put_on_desk(all);
            }
            _ => return false,
        }
        true
    }
}

impl App {
    pub(in crate::perch) fn shoot(&mut self, what: shot::What) {
        self.close(false);
        // The perch and its shadow make way for what is behind them in the shot.
        self.in_pictures(false);
        if !shot::start(what, self.out.clone()) {
            self.in_pictures(true);
        }
    }

    /// A screenshot key was pressed. `whole`: it asks for the screen in use, not for an area.
    pub(in crate::perch) fn shoot_by_key(&mut self, whole: bool) {
        let (front, screen) = unsafe {
            let front = GetForegroundWindow();
            (front, MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST))
        };
        let i = sides::sorted().iter().position(|s| s.handle == screen).unwrap_or(0);
        self.shoot(match crate::perch::rest_for(front, screen) {
            // The window for choosing an area would take the focus and minimise a game.
            View::Hidden => What::Game(i),
            _ if whole => What::Screen(i),
            _ => What::Area,
        });
    }

    pub(in crate::perch) fn pick_color(&mut self) {
        self.close(false);
        self.in_pictures(false);
        if !picker::start(self.out.clone()) {
            self.in_pictures(true);
        }
    }

    /// No perch on any screen makes way for a picture alone.
    pub(in crate::perch) fn in_pictures(&self, on: bool) {
        self.stay_in_pictures(on);
        // The main one passes it on to those of the other screens.
        match self.side {
            Some(_) => window::tell(crate::perch::CLASS, WM_PICTURES, on as usize),
            None => others::tell(WM_PICTURES, on as usize),
        }
    }

    pub(in crate::perch) fn stay_in_pictures(&self, on: bool) {
        for h in [self.hwnd, self.shadow.window()] {
            unsafe {
                let _ = SetWindowDisplayAffinity(h, if on { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE });
            }
        }
    }

    pub(in crate::perch) fn open_shot(&mut self, reveal: bool) {
        let Some(s) = &self.scene.shot else { return };
        unsafe {
            let _ = AllowSetForegroundWindow(ASFW_ANY);
        }
        sys::open(s.path.to_string_lossy().into_owned(), reveal);
        self.close(false);
    }
}

const BOARD: Rect = Rect::new(LEFT, DESK.y, INNER, 204.0);
const SHOT: Rect = Rect::new(LEFT + KEYS_W + 8.0, BOARD.y, INNER - KEYS_W - 8.0, BOARD.h);
/// The buttons on the left are as wide as their keys need.
const KEYS_W: f32 = 196.0;
/// What can be done with the latest shot: (icon, text key).
const SHOT_ACTS: [(Act, char, &str); 5] = [
    (Act::OpenShot, '\u{E8A7}', "perch.pages.shot.open"),
    (Act::EditShot, '\u{E70F}', "perch.pages.shot.edit"),
    (Act::ReadShot, '\u{E8D2}', "perch.pages.shot.copy_text"),
    (Act::RevealShot, '\u{E838}', "perch.pages.shot.folder"),
    (Act::ConvertShot, '\u{E8AB}', "perch.pages.shot.convert"),
];

/// Screenshot page: buttons on the left, latest shot on the right.
fn shoot_button(i: usize, n: usize) -> Rect {
    let h = (BOARD.h - 8.0 * (n as f32 - 1.0)) / n as f32;
    Rect::new(LEFT, BOARD.y + i as f32 * (h + 8.0), KEYS_W, h)
}

fn shot_button(i: usize) -> Rect {
    let w = (SHOT.w - 12.0) / SHOT_ACTS.len() as f32;
    Rect::new(SHOT.x + 8.0 + i as f32 * w, SHOT.y + SHOT.h - 50.0, w - 4.0, 42.0)
}

struct Button {
    at: Rect,
    icon: char,
    name: String,
    /// Small text under the name.
    note: &'static str,
    act: Act,
}

/// The key that takes an area.
fn area_key(s: &Scene) -> &'static str {
    match s.shot_key {
        _ if options::on(Opt::ShotKeys) => "Print Screen",
        true => "Ctrl+Print Screen",
        false => "",
    }
}

/// With several screens each gets its own button in the middle row.
fn shoots(s: &Scene) -> Vec<Button> {
    let n = s.screen_list.len();
    let rows = if n > 1 { 4 } else { 3 };
    let button = |at, icon, name: &str, note, act| Button { at, icon, name: name.into(), note, act };
    let mut all = vec![button(shoot_button(0, rows), '\u{E7A8}', i18n::t("perch.pages.shot.area_or_window"), area_key(s), Act::Shoot(What::Area))];
    let key = if s.color_key { "Ctrl+Shift+Print Screen" } else { "" };
    all.push(button(shoot_button(rows - 1, rows), '\u{EF3C}', i18n::t("perch.pages.shot.pick_colour"), key, Act::PickColor));
    let row = shoot_button(1, rows);
    if n < 2 {
        all.push(button(row, '\u{E7F4}', i18n::t("perch.pages.shot.full_screen"), "", Act::Shoot(What::Screen(0))));
        return all;
    }
    let main = s.screen_list.iter().find(|x| x.main);
    let w = (row.w - 6.0 * (n as f32 - 1.0)) / n as f32;
    for (i, sc) in s.screen_list.iter().enumerate() {
        let name = if n > 3 { format!("{}", i + 1) } else { i18n::tf("perch.pages.shot.screen_n", &[("n", &(i + 1))]) };
        all.push(Button { at: Rect::new(row.x + i as f32 * (w + 6.0), row.y, w, row.h), icon: ' ', name, note: if n > 3 { "" } else { settings::side_of(sc, main) }, act: Act::Shoot(What::Screen(i)) });
    }
    all.push(button(shoot_button(2, rows), '\u{E7C4}', i18n::t("perch.pages.shot.all_screens"), "", Act::Shoot(What::All)));
    all
}

fn shot_page(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    for Button { at: r, icon, name, note, act } in shoots(s) {
        card(g, t, r, R_LARGE);
        plate::hover(g, t, r, R_LARGE, s.hover == Some(act));
        // Screen buttons side by side have no room for icons; the text is centred.
        let slim = icon == ' ';
        let (line, side) = if slim { (r, Align::Center) } else { (Rect::new(r.x + 46.0, r.y, r.w - 50.0, r.h), Align::Left) };
        if !slim {
            g.icon(icon, Rect::new(r.x + 12.0, r.y, 24.0, r.h), 170, s.accent());
        }
        if !note.is_empty() {
            let mid = r.y + r.h / 2.0;
            g.text(&name, Rect::new(line.x, mid - 17.0, line.w, 18.0), NAME.align(side), t.ink);
            g.text(note, Rect::new(line.x, mid + 1.0, line.w, 16.0), SMALL.align(side), t.dim);
        } else {
            g.text(&name, line, NAME.align(side), t.ink);
        }
    }
    card(g, t, SHOT, R_LARGE);
    let Some(shot) = &s.shot else {
        let line = |y: f32| Rect::new(SHOT.x + 12.0, y, SHOT.w - 24.0, 20.0);
        g.icon('\u{E722}', Rect::new(SHOT.x, 100.0, SHOT.w, 32.0), 260, t.dim);
        g.text(i18n::t("perch.pages.shot.your_last_picture_shows"), line(140.0), STRONG.align(Align::Center), t.ink);
        return g.text(i18n::t("perch.pages.shot.it_goes_to_the"), line(162.0), SMALL.align(Align::Center), t.dim);
    };
    // The image fits the box without distortion.
    let room = Rect::new(SHOT.x + 8.0, SHOT.y + 8.0, SHOT.w - 16.0, SHOT.h - 66.0);
    let (w, h) = (shot.look.w as f32, shot.look.h as f32);
    let k = (room.w / w).min(room.h / h).min(1.0);
    let r = Rect::new(room.x + (room.w - w * k) / 2.0, room.y + (room.h - h * k) / 2.0, w * k, h * k);
    g.image(&shot.look, r, 6.0);
    for (i, (act, icon, name)) in SHOT_ACTS.into_iter().enumerate() {
        let r = shot_button(i);
        g.fill(r, R_MEDIUM, t.veil.a(0.08));
        plate::hover(g, t, r, R_MEDIUM, s.hover == Some(act));
        g.icon(icon, Rect::new(r.x, r.y + 5.0, r.w, 18.0), 130, t.ink);
        g.text(i18n::t(name), Rect::new(r.x, r.y + 23.0, r.w, 16.0), SMALL.align(Align::Center), t.ink);
    }
}
