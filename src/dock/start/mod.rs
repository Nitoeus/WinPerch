//! Start menu: search, pins and folders, recently added, recent files, all programs, shortcuts and power
//! buttons. Drawn in the dock window above the bar.

mod draw;
mod host;
mod look;

use crate::gfx::{Font, Gfx, Rect};
use crate::input::Input;
use crate::measure::{TITLE, TYPED};
use crate::pins::{Pin, Pins};
use crate::search::{Catalog, Hit, Kind, fold};
use crate::i18n;
use look::Look;
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::LockWorkStation;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DELETE, VK_LEFT, VK_RIGHT};

const PAD: f32 = 16.0;
const FIELD: f32 = 40.0;
const TABS: f32 = 38.0;
const FOOT: f32 = 48.0;
const HEADING: f32 = 32.0;
/// What stays outside the scrolling area.
const AROUND: f32 = PAD + FIELD + TABS + FOOT;
/// Normal and tallest menu.
pub const HEIGHT: f32 = AROUND + look::USUAL;
pub const MOST: f32 = AROUND + look::TALLEST;
const ROW: f32 = 40.0;
/// Space between the edge of a card and what is in it.
const SIDE: f32 = 14.0;
/// Options side by side in a row, all together.
const CHOICES: f32 = 252.0;
/// Letters to the right of all programs.
const LETTERS: f32 = 22.0;
const NAME_MAX: usize = 30;
const TEXT_MAX: usize = 60;
/// Text in the search box and the folder's name.

/// (icon, text key)
const POWER: [(char, &str); 4] = [
    ('\u{E72E}', "dock.start.power.lock"),
    ('\u{E708}', "dock.start.power.sleep"),
    ('\u{E777}', "dock.start.power.restart"),
    ('\u{E7E8}', "dock.start.power.shut_down"),
];

/// (icon, text key, target)
const PLACES: [(char, &str, &str); 5] = [
    ('\u{EC50}', "dock.start.place.this_pc", "shell:MyComputerFolder"),
    ('\u{E8A5}', "dock.start.place.documents", "shell:Personal"),
    ('\u{E896}', "dock.start.place.downloads", "shell:Downloads"),
    ('\u{E91B}', "dock.start.place.pictures", "shell:My Pictures"),
    ('\u{E713}', "dock.start.place.windows_settings", "ms-settings:"),
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Part {
    /// The search box.
    Field,
    /// Search result.
    Hit(usize),
    /// Index in `Pins`.
    Pin(usize),
    /// Recently added program, recent file, all programs: index in their own list.
    Fresh(usize),
    File(usize),
    All(usize),
    /// Program in the open folder.
    Inside(usize),
    /// Program to add to the folder: index in all programs.
    Pick(usize),
    Tab(usize),
    NewFolder,
    Back,
    Name,
    AddApps,
    Letter(usize),
    /// Customise page, reset to defaults, a row's option, on/off.
    Options,
    Reset,
    Choice(usize, usize),
    Switch(usize),
    User,
    Place(usize),
    Power(usize),
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub enum View {
    #[default]
    Home,
    All,
    /// Open folder: its index in `Pins`.
    Folder(usize),
    /// Picking programs for that folder.
    Pick(usize),
    Options,
}

/// What the dock does when somewhere in the menu is pressed.
#[derive(PartialEq, Debug)]
pub enum After {
    Stay,
    Close,
    /// Closes the menu and opens. `app`: counted towards frequently used.
    Open { target: String, app: bool },
    /// Puts the text on the clipboard and closes the menu.
    Copy(String),
}

enum What {
    /// Ground of a group of rows, the line between two of them and the ground of options side by side.
    Card,
    Split,
    Tray,
    Heading(String),
    Note(&'static str),
    Label(&'static str),
    /// Sample that cannot be clicked.
    Sample(Part),
    Part(Part),
}

/// A part of the scrolling area; its place is relative to the area's top left.
struct Block {
    r: Rect,
    what: What,
}

/// Where the dragged one will be dropped.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Aim {
    Nothing,
    Before(usize),
    Into(usize),
    /// Out of the folder.
    Out,
}

struct Drag {
    part: Part,
    x: f32,
    y: f32,
    aim: Aim,
}

#[derive(Default)]
pub struct Menu {
    pub text: Input,
    pub hits: Vec<Hit>,
    /// Number of the latest query; old answers are dropped.
    pub query: u64,
    pub loaded: bool,
    /// Item navigated with the arrow keys.
    pub picked: Option<Part>,
    /// Hidden top part of the scrolling area.
    pub top: f32,
    /// Power button clicked once, waiting for confirmation.
    pub armed: Option<usize>,
    pub view: View,
    look: Look,
    /// Height left on screen for the menu; 0: unlimited.
    room: f32,
    pub pins: Pins,
    /// Pins came from the file or the user changed them; otherwise they are suggested.
    kept: bool,
    all: Catalog,
    /// From target to index in all programs.
    at: HashMap<String, usize>,
    letters: Vec<char>,
    /// The folder's name is being typed, and the text so far.
    naming: bool,
    name: Input,
    /// Name selected: the first typed letter replaces it.
    whole: bool,
    drag: Option<Drag>,
}

impl Menu {
    pub fn new(room: f32) -> Self {
        let (pins, look) = (Pins::load(), Look::load());
        let view = if look.opens_all() { View::All } else { View::Home };
        Self { view, look, room, kept: pins.is_some(), pins: pins.unwrap_or_default(), ..Self::default() }
    }

    pub fn fill(&mut self, all: Catalog) {
        self.at = all.apps.iter().enumerate().map(|(i, h)| (h.target.clone(), i)).collect();
        self.letters = all.apps.iter().map(|h| letter(&h.name)).collect();
        if !self.kept {
            self.pins = Pins::seed(&all.apps, &all.used);
        }
        (self.all, self.loaded) = (all, true);
    }

    /// Those whose icons should come first.
    pub fn wanted(&self) -> Vec<String> {
        self.pins.targets()
    }

    /// Wanted size of icons.
    pub fn pixels(&self, scale: f32) -> i32 {
        self.look.pixels(scale)
    }

    /// Height of the scrolling area.
    fn body_h(&self) -> f32 {
        let room = if self.room > 0.0 { self.room - AROUND } else { f32::MAX };
        self.look.body().min(room).max(look::LEAST)
    }

    fn set_look(&mut self, new: Look) {
        new.save(&self.look);
        self.look = new;
        self.scroll(0.0);
    }

    /// Programs have not arrived yet.
    pub fn empty(&self) -> bool {
        self.all.apps.is_empty()
    }

    /// Is the typed text a search? While picking programs it only filters the list.
    pub fn searching(&self) -> bool {
        !self.text.trim().is_empty() && !matches!(self.view, View::Pick(_))
    }

    fn app(&self, target: &str) -> Option<&Hit> {
        self.at.get(target).map(|i| &self.all.apps[*i])
    }

    /// Program, file or result the part shows.
    pub fn hit(&self, part: Part) -> Option<&Hit> {
        match part {
            Part::Hit(i) => self.hits.get(i),
            Part::Pin(i) => match self.pins.0.get(i)? {
                Pin::App(t) => self.app(t),
                Pin::Folder { .. } => None,
            },
            Part::Fresh(i) => self.all.apps.get(self.all.fresh.get(i)?.0),
            Part::File(i) => self.all.files.get(i),
            Part::All(i) | Part::Pick(i) => self.all.apps.get(i),
            Part::Inside(i) => match self.view {
                View::Folder(f) => self.app(self.pins.apps(f).get(i)?),
                _ => None,
            },
            _ => None,
        }
    }

    fn change(&mut self) {
        self.kept = true;
        // Tests do not touch the user's file.
        if !cfg!(test) {
            self.pins.save();
        }
    }

    pub fn edit(&mut self, f: impl FnOnce(&mut Pins)) {
        f(&mut self.pins);
        self.change();
        self.scroll(0.0);
    }

    pub fn show(&mut self, view: View) {
        // The index of the folder programs are added to may shift when its siblings outside are deleted.
        let view = match (self.view, view) {
            (View::Pick(f), View::Folder(_)) => {
                let f = self.pins.tidy(f);
                self.change();
                View::Folder(f)
            }
            _ => view,
        };
        self.end_naming();
        (self.view, self.top, self.picked) = (view, 0.0, None);
        self.text.clear();
    }

    /// One step back; false if already at the start.
    pub fn back(&mut self) -> bool {
        match self.view {
            _ if self.naming => self.end_naming(),
            _ if !self.text.is_empty() => self.text.clear(),
            View::Pick(f) => self.show(View::Folder(f)),
            View::Folder(_) | View::Options => self.show(View::Home),
            _ => return false,
        }
        self.top = 0.0;
        self.picked = None;
        true
    }

    pub fn naming(&self) -> bool {
        self.naming
    }

    pub fn start_naming(&mut self) {
        let View::Folder(f) = self.view else { return };
        self.name = self.pins.name(f).into();
        (self.naming, self.whole) = (true, true);
    }

    pub fn end_naming(&mut self) {
        if std::mem::take(&mut self.naming) {
            if let View::Folder(f) = self.view
                && self.pins.name(f).trim().is_empty()
            {
                self.pins.rename(f, i18n::t("dock.start.folder").into());
            }
            self.change();
        }
    }

    pub fn make_folder(&mut self) -> usize {
        let f = self.pins.new_folder();
        self.change();
        f
    }

    /// Typed letter: into the folder name or the search box. `None`: delete. True if the search changed.
    pub fn write(&mut self, c: Option<char>) -> bool {
        if let (true, View::Folder(f)) = (self.naming, self.view) {
            if std::mem::take(&mut self.whole) {
                self.name.clear();
            }
            match c {
                Some(c) => drop(self.name.write([c], NAME_MAX)),
                None => drop(self.name.erase()),
            }
            self.pins.rename(f, self.name.to_string());
            return false;
        }
        let changed = match c {
            Some(c) => self.text.write([c], TEXT_MAX),
            None => self.text.erase(),
        };
        changed && self.text_changed()
    }

    /// True if there is something new to search.
    fn text_changed(&mut self) -> bool {
        (self.top, self.picked) = (0.0, None);
        !matches!(self.view, View::Pick(_))
    }

    /// Key that moves the caret in the text being typed. None if it is not for the text; otherwise whether the
    /// search changed.
    pub fn caret_key(&mut self, key: VIRTUAL_KEY, ctrl: bool) -> Option<bool> {
        if let (true, View::Folder(f)) = (self.naming, self.view) {
            self.whole = false;
            let ours = self.name.key(key, ctrl);
            if ours && key == VK_DELETE {
                self.pins.rename(f, self.name.to_string());
            }
            return ours.then_some(false);
        }
        // Without text, or on a list side by side, the arrows walk among the items.
        let walks = matches!(key, VK_LEFT | VK_RIGHT) && self.picked.is_some() && !self.searching();
        if self.text.is_empty() || walks || !self.text.key(key, ctrl) {
            return None;
        }
        Some(key == VK_DELETE && self.text_changed())
    }

    /// Puts the caret where the text was clicked; `r`: place of the clicked part.
    pub fn click_text(&mut self, g: &mut Gfx, part: Part, r: Rect, x: f32) {
        match part {
            Part::Field => self.text.click(g, TYPED, x - field_line(r).x),
            Part::Name if self.naming => {
                self.whole = false;
                self.name.click(g, TITLE, x - name_line(r).x);
            }
            _ => {}
        }
    }

    /// Contents and height of the scrolling area.
    fn blocks(&self) -> (Vec<Block>, f32) {
        let (inner, lists) = (self.look.inner(), self.look.lists());
        let mut l = Flow { all: Vec::new(), y: 0.0, look: self.look };
        if self.searching() {
            l.lines(1, inner, (0..self.hits.len()).map(Part::Hit));
            if self.hits.is_empty() {
                l.note(if self.loaded { i18n::t("dock.start.no_results") } else { i18n::t("dock.start.searching") });
            }
            return (l.all, l.y);
        }
        if self.all.apps.is_empty() && self.view != View::Options {
            l.note(i18n::t("dock.start.reading_programs"));
            return (l.all, l.y);
        }
        let shown = |p: &Pin| if let Pin::App(t) = p { self.at.contains_key(t) } else { true };
        match self.view {
            View::Home => {
                l.button(inner - 108.0, 108.0, Part::NewFolder);
                l.heading(i18n::t("dock.start.pinned").into());
                let pins: Vec<Part> = self.pins.0.iter().enumerate().filter(|(_, p)| shown(p)).map(|(i, _)| Part::Pin(i)).collect();
                if pins.is_empty() {
                    l.note(i18n::t("dock.start.right_click_a_program"));
                }
                l.grid(pins);
                if self.look.fresh() && !self.all.fresh.is_empty() {
                    l.heading(i18n::t("dock.start.recently_added").into());
                    l.lines(lists, inner, (0..self.all.fresh.len()).map(Part::Fresh));
                }
                if self.look.files() && !self.all.files.is_empty() {
                    l.heading(i18n::t("dock.start.recent_files").into());
                    l.lines(lists, inner, (0..self.all.files.len()).map(Part::File));
                }
            }
            View::All => {
                let mut from = 0;
                while from < self.letters.len() {
                    let c = self.letters[from];
                    let n = self.letters[from..].iter().take_while(|x| **x == c).count();
                    l.heading(c.to_string());
                    l.lines(lists, inner - LETTERS, (from..from + n).map(Part::All));
                    from += n;
                }
            }
            View::Folder(f) => {
                l.bar(Part::AddApps);
                let inside: Vec<Part> = self.pins.apps(f).iter().enumerate().filter(|(_, t)| self.at.contains_key(*t)).map(|(i, _)| Part::Inside(i)).collect();
                if inside.is_empty() {
                    l.note(i18n::t("dock.start.this_folder_is_empty"));
                }
                l.grid(inside);
            }
            View::Pick(_) => {
                l.bar(Part::AddApps);
                let find = fold(self.text.trim());
                let found: Vec<Part> = (0..self.all.apps.len()).filter(|i| find.is_empty() || fold(&self.all.apps[*i].name).contains(&find)).map(Part::Pick).collect();
                if found.is_empty() {
                    l.note(i18n::t("dock.start.no_results"));
                }
                l.lines(lists, inner, found.into_iter());
            }
            View::Options => {
                l.put(0.0, 34.0, 34.0, What::Part(Part::Back));
                l.put(44.0, inner - 190.0, 34.0, What::Label(i18n::t("dock.start.customise_the_menu")));
                l.y += 4.0;
                l.put(inner - 136.0, 136.0, 26.0, What::Part(Part::Reset));
                l.y -= 4.0;
                l.y += 40.0;
                let pins = self.pins.0.iter().enumerate().filter(|(_, p)| shown(p)).take(self.look.columns());
                for (n, (i, _)) in pins.enumerate() {
                    l.put(n as f32 * self.look.cell_w(), self.look.cell_w(), self.look.cell_h(), What::Sample(Part::Pin(i)));
                }
                l.y += self.look.cell_h() + 4.0;
                l.card(look::ROWS.len());
                for (i, row) in look::ROWS.iter().enumerate() {
                    let tray = inner - SIDE - CHOICES - 6.0;
                    l.put(SIDE, tray - SIDE - 8.0, ROW, What::Label(row.name()));
                    l.put(tray, CHOICES + 6.0, ROW, What::Tray);
                    let n = row.choices().len();
                    let w = CHOICES / n as f32;
                    for c in 0..n {
                        l.put(tray + 3.0 + c as f32 * w, w, ROW, What::Part(Part::Choice(i, c)));
                    }
                    l.y += ROW;
                }
                l.y += 10.0;
                l.card(self.look.on.len());
                for i in 0..self.look.on.len() {
                    l.put(0.0, inner, ROW, What::Part(Part::Switch(i)));
                    l.y += ROW;
                }
                // The shadow of the card is not cut.
                l.y += 4.0;
            }
        }
        (l.all, l.y)
    }

    /// Scrolls by `by`, stops at the ends.
    pub fn scroll(&mut self, by: f32) {
        self.top = (self.top + by).clamp(0.0, (self.blocks().1 - self.body_h()).max(0.0));
    }

    /// Moves the selection to the nearest item and keeps it visible.
    pub fn go(&mut self, x: i32, y: i32) {
        let items: Vec<(Rect, Part)> = self.blocks().0.into_iter().filter_map(|b| if let What::Part(p) = b.what { Some((b.r, p)) } else { None }).filter(|(_, p)| !matches!(p, Part::NewFolder | Part::Back | Part::Name | Part::AddApps | Part::Reset)).collect();
        let Some(at) = self.picked.and_then(|p| items.iter().position(|i| i.1 == p)) else {
            self.picked = items.first().map(|i| i.1);
            self.top = 0.0;
            // In search the first result is already selected: the down key goes to the second.
            if self.searching() && y > 0 && items.len() > 1 {
                self.picked = Some(items[1].1);
            }
            return;
        };
        let to = if y == 0 {
            at.saturating_add_signed(x as isize).min(items.len() - 1)
        } else {
            let here = items[at].0;
            let beyond = |r: &Rect| if y > 0 { r.y - here.y } else { here.y - r.y };
            let far = |i: &usize| {
                let r = items[*i].0;
                (beyond(&r) * 1000.0 + (r.x + r.w / 2.0 - here.x - here.w / 2.0).abs()) as i64
            };
            (0..items.len()).filter(|i| beyond(&items[*i].0) > 1.0).min_by_key(far).unwrap_or(at)
        };
        let (r, part) = items[to];
        self.picked = Some(part);
        self.top = self.top.clamp((r.y + r.h - self.body_h()).max(0.0), r.y);
        self.scroll(0.0);
    }

    /// What Enter will open.
    pub fn chosen(&self) -> Option<Part> {
        self.picked.or((self.searching() && !self.hits.is_empty()).then_some(Part::Hit(0)))
    }

    fn body(&self, p: Rect) -> Rect {
        Rect::new(p.x + PAD, p.y + PAD + FIELD + TABS, self.look.inner(), self.body_h())
    }

    /// Buttons outside the scrolling area.
    fn fixed(&self, p: Rect) -> Vec<(Rect, Part)> {
        let y = p.y + PAD + FIELD + 5.0;
        let field = (Rect::new(p.x + PAD, p.y + PAD, self.look.inner(), FIELD), Part::Field);
        let mut all = vec![(Rect::new(p.x + PAD, y, 100.0, 28.0), Part::Tab(0)), (Rect::new(p.x + PAD + 104.0, y, 132.0, 28.0), Part::Tab(1)), (Rect::new(p.x + p.w - PAD - 34.0, y - 2.0, 34.0, 32.0), Part::Options)];
        if self.searching() {
            all.clear();
        }
        if self.view == View::All && !self.searching() {
            let body = self.body(p);
            let firsts = self.firsts();
            let h = (body.h / firsts.len().max(1) as f32).min(18.0);
            all.extend(firsts.into_iter().enumerate().map(|(at, i)| (Rect::new(body.x + body.w - LETTERS + 6.0, body.y + at as f32 * h, LETTERS, h), Part::Letter(i))));
        }
        all.push(field);
        let y = p.y + p.h - FOOT + 6.0;
        let right = p.x + p.w - PAD;
        let power = right - POWER.len() as f32 * 36.0;
        all.extend((0..POWER.len()).map(|i| (Rect::new(power + i as f32 * 36.0, y, 36.0, 36.0), Part::Power(i))));
        if self.armed.is_none() {
            let count = if self.look.places() { PLACES.len() } else { 0 };
            let places = power - 14.0 - count as f32 * 36.0;
            all.extend((0..count).map(|i| (Rect::new(places + i as f32 * 36.0, y, 36.0, 36.0), Part::Place(i))));
            all.push((Rect::new(p.x + PAD, y, places - p.x - PAD - 8.0, 36.0), Part::User));
        }
        all
    }

    /// First program of each letter.
    fn firsts(&self) -> Vec<usize> {
        (0..self.letters.len()).filter(|i| *i == 0 || self.letters[*i] != self.letters[*i - 1]).collect()
    }

    /// Layout: background and clickable places. `bottom`: bottom edge of the menu.
    pub fn place(&self, middle: f32, bottom: f32) -> (Rect, Vec<(Rect, Part)>) {
        let (w, h) = (self.look.width(), AROUND + self.body_h());
        let p = Rect::new((middle - w / 2.0).round(), bottom - h, w, h);
        let body = self.body(p);
        let mut parts = self.fixed(p);
        for b in self.blocks().0 {
            let What::Part(part) = b.what else { continue };
            // For one cut off at the edge, only the visible part is clickable.
            let (top, low) = ((body.y + b.r.y - self.top).max(body.y), (body.y + b.r.y + b.r.h - self.top).min(body.y + body.h));
            if low - top > 2.0 {
                parts.push((Rect::new(body.x + b.r.x, top, b.r.w, low - top), part));
            }
        }
        (p, parts)
    }

    pub fn press(&mut self, part: Part) -> After {
        if part != Part::Name {
            self.end_naming();
        }
        if !matches!(part, Part::Power(_)) {
            self.armed = None;
        }
        match part {
            Part::Tab(0) => self.show(View::Home),
            Part::Tab(_) => self.show(View::All),
            Part::Options => self.show(if self.view == View::Options { View::Home } else { View::Options }),
            Part::Reset => self.set_look(Look::default()),
            Part::Choice(row, to) => {
                let mut new = self.look;
                new.picks[row] = to;
                self.set_look(new);
            }
            Part::Switch(i) => {
                let mut new = self.look;
                new.on[i] = !new.on[i];
                self.set_look(new);
            }
            Part::NewFolder => {
                let f = self.make_folder();
                self.show(View::Folder(f));
                self.start_naming();
            }
            Part::Back => drop(self.back()),
            Part::Name if self.naming => {}
            Part::Name => self.start_naming(),
            Part::Field => {}
            Part::AddApps => match self.view {
                View::Folder(f) => self.show(View::Pick(f)),
                View::Pick(f) => self.show(View::Folder(f)),
                _ => {}
            },
            Part::Letter(i) => {
                let y = self.blocks().0.iter().find(|b| matches!(b.what, What::Part(Part::All(n)) if n == i)).map_or(0.0, |b| b.r.y - HEADING);
                self.top = 0.0;
                self.scroll(y);
            }
            Part::Pick(i) => {
                if let (View::Pick(f), Some(h)) = (self.view, self.all.apps.get(i)) {
                    self.pins.toggle(f, &h.target);
                    self.change();
                }
            }
            Part::Pin(i) if matches!(self.pins.0.get(i), Some(Pin::Folder { .. })) => self.show(View::Folder(i)),
            Part::User => return After::Open { target: "ms-settings:yourinfo".into(), app: false },
            Part::Place(i) => return After::Open { target: PLACES[i].2.into(), app: false },
            Part::Power(i) => return if self.power(i) { After::Close } else { After::Stay },
            Part::Hit(_) | Part::Pin(_) | Part::Fresh(_) | Part::File(_) | Part::All(_) | Part::Inside(_) => {
                if let Some(h) = self.hit(part) {
                    if h.kind == Kind::Answer {
                        return After::Copy(h.target.clone());
                    }
                    return After::Open { target: h.target.clone(), app: !matches!(part, Part::File(_)) };
                }
            }
        }
        After::Stay
    }

    pub fn can_drag(&self, part: Part) -> bool {
        matches!(part, Part::Pin(_) | Part::Inside(_)) && !self.searching()
    }

    pub fn dragging(&self) -> bool {
        self.drag.is_some()
    }

    /// `p`: position of the menu.
    pub fn drag_to(&mut self, part: Part, x: f32, y: f32, p: Rect) {
        // The list scrolls when nearing the edge.
        let body = self.body(p);
        if y < body.y + 14.0 {
            self.scroll(-10.0);
        } else if y > body.y + body.h - 14.0 {
            self.scroll(10.0);
        }
        self.drag = Some(Drag { part, x, y, aim: self.aim(part, x - body.x, y - body.y + self.top) });
    }

    fn aim(&self, part: Part, x: f32, y: f32) -> Aim {
        let folder = matches!(part, Part::Pin(i) if matches!(self.pins.0.get(i), Some(Pin::Folder { .. })));
        let mut end = 0.0;
        for b in self.blocks().0 {
            if matches!(b.what, What::Part(Part::Pin(_) | Part::Inside(_))) {
                end = b.r.y + b.r.h;
            }
            if !b.r.has(x, y) {
                continue;
            }
            let side = (x - b.r.x) / b.r.w;
            return match (part, b.what) {
                (Part::Pin(from), What::Part(Part::Pin(to))) if from == to => Aim::Nothing,
                (Part::Pin(_), What::Part(Part::Pin(to))) if !folder && (0.25..0.75).contains(&side) => Aim::Into(to),
                (Part::Pin(_), What::Part(Part::Pin(to))) | (Part::Inside(_), What::Part(Part::Inside(to))) => Aim::Before(to + (side >= 0.5) as usize),
                (Part::Inside(_), What::Part(Part::Back)) => Aim::Out,
                _ => Aim::Nothing,
            };
        }
        // Empty room of the last row: moves to the end.
        if y < end && y > end - self.look.cell_h() { Aim::Before(usize::MAX) } else { Aim::Nothing }
    }

    pub fn cancel_drag(&mut self) -> bool {
        self.drag.take().is_some()
    }

    pub fn drop_drag(&mut self) {
        let Some(d) = self.drag.take() else { return };
        match (d.part, d.aim, self.view) {
            (Part::Pin(from), Aim::Into(to), _) => self.edit(|p| p.join(from, to)),
            (Part::Pin(from), Aim::Before(to), _) => self.edit(|p| p.shift(from, to)),
            (Part::Inside(from), Aim::Before(to), View::Folder(f)) => self.edit(|p| p.shift_inside(f, from, to)),
            (Part::Inside(from), Aim::Out, View::Folder(f)) => self.edit(|p| p.take_out(f, from)),
            _ => {}
        }
    }

    /// Restart and shut down work on the second click. True if the menu should close.
    pub fn power(&mut self, i: usize) -> bool {
        if i >= 2 && self.armed != Some(i) {
            self.armed = Some(i);
            return false;
        }
        match i {
            0 => unsafe {
                let _ = LockWorkStation();
            },
            // The sleep call does not return until the computer wakes.
            1 => drop(std::thread::spawn(|| unsafe { SetSuspendState(0, 0, 0) })),
            _ => {
                const NO_WINDOW: u32 = 0x0800_0000;
                let exe = format!("{}\\System32\\shutdown.exe", std::env::var("SystemRoot").unwrap_or("C:\\Windows".into()));
                let how: &[&str] = if i == 2 { &["/r", "/t", "0"] } else { &["/s", "/hybrid", "/t", "0"] };
                if let Err(e) = std::process::Command::new(exe).args(how).creation_flags(NO_WINDOW).spawn() {
                    crate::log::line(&format!("could not start shutdown: {e}"));
                }
            }
        }
        true
    }

    /// Names only of those whose icons are visible.
    pub fn tip(&self, part: Part) -> Option<String> {
        match part {
            Part::Power(i) => Some(i18n::t(POWER[i].1).into()),
            Part::Place(i) => Some(i18n::t(PLACES[i].1).into()),
            Part::Options => Some(i18n::t("dock.start.customise_the_menu").into()),
            Part::Pin(i) if !self.look.names() && self.hit(part).is_none() => Some(self.pins.name(i).into()),
            Part::Pin(_) | Part::Inside(_) if !self.look.names() => self.hit(part).map(|h| h.name.clone()),
            _ => None,
        }
    }
}

fn field_line(r: Rect) -> Rect {
    Rect::new(r.x + 42.0, r.y, r.w - 58.0, r.h)
}

fn name_line(r: Rect) -> Rect {
    Rect::new(r.x + 8.0, r.y, r.w - 16.0, r.h)
}

/// Letter the program is listed under.
fn letter(name: &str) -> char {
    fold(name).chars().next().filter(|c| c.is_alphabetic()).and_then(|c| c.to_uppercase().next()).unwrap_or('#')
}

/// Lays out parts from top to bottom.
struct Flow {
    all: Vec<Block>,
    y: f32,
    look: Look,
}

impl Flow {
    fn put(&mut self, x: f32, w: f32, h: f32, what: What) {
        self.all.push(Block { r: Rect::new(x, self.y, w, h), what });
    }

    fn heading(&mut self, text: String) {
        self.put(4.0, self.look.inner() - 120.0, HEADING, What::Heading(text));
        self.y += HEADING;
    }

    /// Ground of the next `rows` rows, with lines between them.
    fn card(&mut self, rows: usize) {
        let from = self.y;
        self.put(0.0, self.look.inner(), rows as f32 * ROW, What::Card);
        for i in 1..rows {
            self.y = from + i as f32 * ROW;
            self.put(SIDE, self.look.inner() - 2.0 * SIDE, 1.0, What::Split);
        }
        self.y = from;
    }

    /// Button to the right of the heading; placed before the heading.
    fn button(&mut self, x: f32, w: f32, part: Part) {
        self.put(x, w, 26.0, What::Part(part));
    }

    /// The folder's back button, its name and the `last` button.
    fn bar(&mut self, last: Part) {
        self.put(0.0, 34.0, 34.0, What::Part(Part::Back));
        self.put(40.0, self.look.inner() - 170.0, 34.0, What::Part(Part::Name));
        self.y += 4.0;
        self.put(self.look.inner() - 122.0, 122.0, 26.0, What::Part(last));
        self.y -= 4.0;
        self.y += 44.0;
    }

    fn note(&mut self, text: &'static str) {
        self.y += 24.0;
        self.put(0.0, self.look.inner(), 24.0, What::Note(text));
        self.y += 48.0;
    }

    fn grid(&mut self, parts: Vec<Part>) {
        self.tiles(self.look.columns(), self.look.cell_w(), self.look.cell_h(), parts.into_iter());
    }

    fn lines(&mut self, columns: usize, width: f32, parts: impl Iterator<Item = Part>) {
        self.tiles(columns, width / columns as f32, self.look.line(), parts);
    }

    fn tiles(&mut self, columns: usize, w: f32, h: f32, parts: impl Iterator<Item = Part>) {
        let mut n = 0;
        for part in parts {
            if n > 0 && n % columns == 0 {
                self.y += h;
            }
            self.put((n % columns) as f32 * w, w, h, What::Part(part));
            n += 1;
        }
        if n > 0 {
            self.y += h + 4.0;
        }
    }
}

#[cfg(test)]
pub mod tests {
    use super::*;

    const NAMES: [(&str, &str); 8] = [
        ("Dosya Gezgini", "explorer.exe"),
        ("Not Defteri", "notepad.exe"),
        ("Kayıt Defteri", "regedit.exe"),
        ("Komut İstemi", "System32\\cmd.exe"),
        ("Karakter Eşlem", "System32\\charmap.exe"),
        ("Büyüteç", "System32\\magnify.exe"),
        ("Ekran Klavyesi", "System32\\osk.exe"),
        ("Disk Temizleme", "System32\\cleanmgr.exe"),
    ];

    fn hit(i: usize, kind: Kind) -> Hit {
        Hit { name: NAMES[i % 8].0.into(), detail: "Uygulama".into(), target: format!("{i}"), kind, icon: crate::search::shell_icon(&format!("C:\\Windows\\{}", NAMES[i % 8].1)) }
    }

    /// Menu with sample programs that does not touch files on disk.
    pub fn menu(n: usize, text: &str) -> Menu {
        let mut apps: Vec<Hit> = (0..n).map(|i| hit(i, Kind::App)).collect();
        apps.sort_by_key(|h| fold(&h.name));
        let file = |i: usize, name: &str, at: &str| Hit { name: name.into(), detail: at.into(), ..hit(i, Kind::File) };
        let all = Catalog {
            fresh: (0..n.min(5)).map(|i| (i * 3 % n, crate::sys::now() - i as i64 * 90_000)).collect(),
            used: Vec::new(),
            files: if n > 0 { vec![file(1, "Yıl sonu raporu.docx", "14:20"), file(2, "Bütçe.xlsx", "dün"), file(3, "Tatil fotoğrafı.jpg", "12.12.2026")] } else { Vec::new() },
            apps,
        };
        let pins = (0..n.min(9)).map(|i| if i == 2 { Pin::Folder { name: "Oyunlar".into(), apps: (10..13.min(n)).map(|i| i.to_string()).collect() } } else { Pin::App(i.to_string()) }).collect();
        let mut m = Menu { text: text.into(), hits: (0..5.min(n)).map(|i| hit(i, Kind::App)).collect(), ..Default::default() };
        (m.kept, m.pins) = (true, Pins(pins));
        m.fill(all);
        m
    }

    #[test]
    fn everything_stays_inside_and_nothing_overlaps() {
        for n in [0, 1, 40, 200] {
            for (view, text) in [(View::Home, ""), (View::All, ""), (View::Folder(2), ""), (View::Pick(2), ""), (View::Pick(2), "not"), (View::Home, "not"), (View::Options, "")] {
                let mut m = menu(n, text);
                m.view = view;
                // Every view on every screen: normal first, then all sizes.
                for by in 0..28 {
                    m.look.picks = [by % 3, by / 3 % 3, by / 9 % 3, 0];
                    m.look.on[0] = by % 2 == 0;
                    m.room = if by > 20 { 300.0 } else { 0.0 };
                    m.scroll([0.0, 137.0, 99_999.0][by % 3]);
                    let (p, parts) = m.place(500.0, 700.0);
                    for (i, (r, part)) in parts.iter().enumerate() {
                        assert!(r.x >= p.x && r.x + r.w <= p.x + p.w && r.y >= p.y && r.y + r.h <= p.y + p.h, "{view:?} {part:?}");
                        let over = |q: &Rect| r.x + 0.5 < q.x + q.w && q.x + 0.5 < r.x + r.w && r.y + 0.5 < q.y + q.h && q.y + 0.5 < r.y + r.h;
                        assert!(parts[i + 1..].iter().all(|q| !over(&q.0)), "{view:?} {part:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn selection_stays_visible() {
        let mut m = menu(40, "");
        m.view = View::All;
        for _ in 0..30 {
            m.go(0, 1);
            assert!(m.place(500.0, 700.0).1.iter().any(|(r, x)| Some(*x) == m.picked && r.h > m.look.line() - 1.0));
        }
        let last = m.picked;
        m.go(0, 1);
        assert_eq!(m.picked, last);
        (0..99).for_each(|_| m.go(-1, 0));
        assert_eq!(m.picked, Some(Part::All(0)));
        Menu::default().go(1, 1);
    }

    #[test]
    fn pages_lead_back_home() {
        let mut m = menu(20, "");
        assert_eq!(m.press(Part::Tab(1)), After::Stay);
        assert_eq!(m.view, View::All);
        m.show(View::Folder(2));
        assert!(m.hit(Part::Inside(0)).is_some());
        assert!(m.back() && m.view == View::Home && !m.back());
        assert_eq!(m.press(Part::Pin(0)), After::Open { target: "0".into(), app: true });
        assert_eq!(m.press(Part::File(0)), After::Open { target: "1".into(), app: false });
        m.hits = vec![Hit { target: "36".into(), ..hit(0, Kind::Answer) }];
        assert_eq!(m.press(Part::Hit(0)), After::Copy("36".into()));
    }

    #[test]
    fn typing_replaces_the_old_name_first() {
        let mut m = menu(20, "");
        m.show(View::Folder(2));
        m.start_naming();
        for c in "Ofis!".chars() {
            m.write(Some(c));
        }
        m.write(None);
        assert_eq!((m.pins.name(2), &*m.text), ("Ofis", ""));
        m.naming = false;
        assert!(m.write(Some('a')) && &*m.text == "a");
    }

    #[test]
    fn arrows_move_in_the_text_and_otherwise_among_items() {
        let mut m = menu(20, "");
        assert_eq!(m.caret_key(VK_LEFT, false), None);
        for c in "nt".chars() {
            m.write(Some(c));
        }
        assert_eq!(m.caret_key(VK_LEFT, false), Some(false));
        assert!(m.write(Some('o')) && &*m.text == "not");
        assert_eq!((m.caret_key(VK_DELETE, false), &*m.text), (Some(true), "no"));
        // The first key on a selected name keeps it and only moves the caret.
        m.show(View::Folder(2));
        m.start_naming();
        assert_eq!(m.caret_key(VK_LEFT, false), Some(false));
        m.write(Some('!'));
        assert_eq!(m.pins.name(2), "Oyunla!r");
    }

    #[test]
    fn where_a_program_is_dropped_decides_what_happens() {
        let m = menu(20, "");
        let r = m.blocks().0.into_iter().find(|b| matches!(b.what, What::Part(Part::Pin(4)))).unwrap().r;
        let at = |part, k: f32| m.aim(part, r.x + r.w * k, r.y + 20.0);
        assert_eq!((at(Part::Pin(0), 0.1), at(Part::Pin(0), 0.5), at(Part::Pin(0), 0.9)), (Aim::Before(4), Aim::Into(4), Aim::Before(5)));
        assert_eq!(m.aim(Part::Pin(0), m.look.inner() - 10.0, HEADING + m.look.cell_h() + 20.0), Aim::Before(usize::MAX));
        // A folder does not go into another.
        assert_eq!((at(Part::Pin(2), 0.5), at(Part::Pin(4), 0.5)), (Aim::Before(5), Aim::Nothing));
    }

    #[test]
    fn choices_change_the_menu_at_once() {
        let mut m = menu(40, "");
        let size = |m: &Menu| m.place(500.0, 700.0).0;
        let usual = size(&m);
        assert_eq!((usual.w, usual.h, usual.y), (584.0, HEIGHT, 700.0 - HEIGHT));
        m.press(Part::Options);
        for (row, to) in [(0, 2), (1, 2), (2, 2)] {
            m.press(Part::Choice(row, to));
        }
        assert_eq!((m.pixels(1.0), m.pixels(1.3), m.pixels(3.0), Menu::default().pixels(1.3)), (48, 64, 256, 48));
        assert!(size(&m).w > usual.w && size(&m).h == MOST && m.look.columns() == 6);
        m.room = 500.0;
        assert_eq!(size(&m).h, 500.0);
        let has = |m: &Menu, p: Part| m.place(500.0, 700.0).1.iter().any(|x| x.1 == p);
        assert!(has(&m, Part::Place(0)));
        m.press(Part::Switch(3));
        m.press(Part::Switch(1));
        assert!(!has(&m, Part::Place(0)));
        m.press(Part::Tab(0));
        assert!(m.blocks().0.iter().all(|b| !matches!(b.what, What::Part(Part::Fresh(_)))));
        m.press(Part::Reset);
        assert_eq!(m.look, Look::default());
    }

    #[test]
    fn restart_and_shutdown_ask_first() {
        let mut m = Menu::default();
        assert!(!m.power(3) && m.armed == Some(3));
        assert!(!m.power(2) && m.armed == Some(2));
        m.press(Part::Tab(0));
        assert_eq!(m.armed, None);
    }
}
