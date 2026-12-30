//! Start menu: search, pins and folders, recently added, recent files, all programs, shortcuts and power.
//! Drawn in the dock window above the bar.

mod drag;
mod draw;
mod host;
mod layout;
mod look;
pub mod power;
mod stack;
#[cfg(test)]
pub mod tests;

use crate::gfx::{Gfx, Rect};
use crate::i18n;
use crate::input::Input;
use crate::measure::{TITLE, TYPED};
use crate::pins::{Pin, Pins};
use crate::search::{Catalog, Hit, Kind, fold};
use drag::Drag;
pub use layout::{HEIGHT, MOST};
use layout::{field_line, name_line};
use look::Look;
use stack::What;
use std::collections::HashMap;
use windows::Win32::UI::Input::KeyboardAndMouse::{VIRTUAL_KEY, VK_DELETE, VK_LEFT, VK_RIGHT};

const NAME_MAX: usize = 30;
const TEXT_MAX: usize = 60;

/// (icon, text key, target)
const PLACES: [(char, &str, &str); 6] = [
    ('\u{EC50}', "dock.start.place.this_pc", "shell:MyComputerFolder"),
    ('\u{E8A5}', "dock.start.place.documents", "shell:Personal"),
    ('\u{E896}', "dock.start.place.downloads", "shell:Downloads"),
    ('\u{E91B}', "dock.start.place.pictures", "shell:My Pictures"),
    ('\u{E74D}', "dock.start.place.recycle_bin", "shell:RecycleBinFolder"),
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
    /// Leads to all programs.
    Everything,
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
    /// Lock, sleep, restart and shut down.
    Power,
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
    /// Asks what to do: lock, sleep, restart or shut down.
    Power,
    /// Closes the menu and opens. `app`: counted towards frequently used.
    Open { target: String, app: bool },
    /// Puts the text on the clipboard and closes the menu.
    Copy(String),
}

#[derive(Default)]
pub struct Menu {
    pub text: Input,
    pub hits: Vec<Hit>,
    /// Number of the latest query; old answers are dropped.
    query: u64,
    /// The query those hits answer, and whether the right ones may still follow.
    answered: u64,
    more: bool,
    /// Enter was pressed before its answer came; as administrator?
    enter: Option<bool>,
    /// Item navigated with the arrow keys.
    pub picked: Option<Part>,
    /// Hidden top part of the scrolling area.
    pub top: f32,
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
    /// `room`: height there is for it, `screen`: width of the screen.
    pub fn new(room: f32, screen: f32) -> Self {
        let (pins, look) = (Pins::load(), Look::load(screen));
        let view = if look.opens_all() { View::All } else { View::Home };
        Self { view, look, room, kept: pins.is_some(), pins: pins.unwrap_or_default(), more: true, ..Self::default() }
    }

    /// Asks anew: what was found before no longer counts.
    pub fn asked(&mut self, query: u64) {
        (self.query, self.enter) = (query, None);
    }

    /// Results have come; `more`: the right ones may still follow. True if Enter was pressed for them already.
    pub fn found(&mut self, query: u64, hits: Vec<Hit>, more: bool) -> bool {
        if query != self.query {
            return false;
        }
        // A fuller answer to the same question: the selection stays on what it was on.
        if let (true, Some(Part::Hit(i))) = (std::mem::replace(&mut self.answered, query) == query, self.picked.or(self.chosen())) {
            self.picked = self.hits.get(i).and_then(|w| hits.iter().position(|h| h.target == w.target)).map(Part::Hit);
        }
        (self.hits, self.more) = (hits, more);
        self.enter.is_some() && !more
    }

    /// Enter. What it opens; None if there is nothing, or if the answer to what was typed is still on its way.
    pub fn enter(&mut self, admin: bool) -> Option<Part> {
        let there = !self.searching() || self.answered == self.query && !(self.hits.is_empty() && self.more);
        let part = self.chosen().filter(|_| there);
        self.enter = (part.is_some() || !there).then_some(admin);
        part
    }

    /// Was the last Enter one that runs as administrator? None if it was a click.
    pub fn entered(&mut self) -> Option<bool> {
        self.enter.take()
    }

    pub fn fill(&mut self, query: u64, all: Catalog) {
        if query != self.query {
            return;
        }
        self.at = all.apps.iter().enumerate().map(|(i, h)| (h.target.clone(), i)).collect();
        self.letters = all.apps.iter().map(|h| letter(&h.name)).collect();
        if !self.kept {
            self.pins = Pins::seed(&all.apps, &all.used);
        }
        self.all = all;
    }

    /// Those whose icons should come first.
    pub fn wanted(&self) -> Vec<String> {
        self.pins.targets()
    }

    /// Wanted size of icons.
    pub fn pixels(&self, scale: f32) -> i32 {
        self.look.pixels(scale)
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
        self.end_naming();
        let view = match (self.view, view) {
            // Programs were added to a folder: their twins outside go, and what is behind those moves up.
            (View::Pick(f), View::Folder(to)) => View::Folder(self.tidy(f, to)),
            (View::Pick(f), to) => {
                self.tidy(f, f);
                to
            }
            (_, to) => to,
        };
        (self.view, self.top, self.picked) = (view, 0.0, None);
        self.text.clear();
    }

    fn tidy(&mut self, folder: usize, at: usize) -> usize {
        let at = self.pins.tidy(folder, at);
        self.change();
        at
    }

    /// Folder that is open or that programs are being picked for: its place in the pins.
    fn open_folder(&mut self) -> Option<&mut usize> {
        match &mut self.view {
            View::Folder(f) | View::Pick(f) => Some(f),
            _ => None,
        }
    }

    /// Puts a program into the folder at `to` or takes it out. An open folder may move up with that.
    pub fn put_into(&mut self, to: usize, target: &str) {
        self.pins.toggle(to, target);
        let open = self.open_folder().map_or(to, |f| *f);
        let at = self.tidy(to, open);
        if let Some(f) = self.open_folder() {
            *f = at;
        }
        self.scroll(0.0);
    }

    pub fn unpin(&mut self, target: &str) {
        let pins = &self.pins.0;
        let alone = |n: usize| pins.iter().take(n).filter(|p| matches!(p, Pin::App(t) if t == target)).count();
        let open = match self.view {
            View::Folder(f) | View::Pick(f) => alone(f),
            _ => 0,
        };
        self.edit(|p| p.remove(target));
        if let Some(f) = self.open_folder() {
            *f -= open;
        }
    }

    /// One step back; false if already at the start.
    pub fn back(&mut self) -> bool {
        match self.view {
            _ if self.naming => self.end_naming(),
            _ if !self.text.is_empty() => self.text.clear(),
            View::Pick(f) => self.show(View::Folder(f)),
            // The page it opens with.
            View::All if self.look.opens_all() => return false,
            View::Folder(_) | View::Options | View::All => self.show(View::Home),
            View::Home => return false,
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

    /// Copied text, written as if it was typed. True if the search changed.
    pub fn paste(&mut self, text: &str) -> bool {
        let mut asks = false;
        for c in text.chars() {
            asks |= self.write(Some(c));
        }
        asks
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

    /// Scrolls by `by`, stops at the ends.
    pub fn scroll(&mut self, by: f32) {
        self.top = (self.top + by).clamp(0.0, (self.blocks().1 - self.body_h()).max(0.0));
    }

    /// Moves the selection to the nearest item and keeps it visible.
    pub fn go(&mut self, x: i32, y: i32) {
        let items: Vec<(Rect, Part)> = self.blocks().0.into_iter().filter_map(|b| if let What::Part(p) = b.what { Some((b.r, p)) } else { None }).collect();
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

    pub fn press(&mut self, part: Part) -> After {
        if part != Part::Name {
            self.end_naming();
        }
        match part {
            Part::Everything => self.show(View::All),
            Part::Options => self.show(if self.view == View::Options { View::Home } else { View::Options }),
            Part::Reset => self.set_look(Look { most: self.look.most, ..Look::default() }),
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
            Part::Back => {
                if !self.back() {
                    self.show(View::Home);
                }
            }
            Part::Name if self.naming => {}
            Part::Name => self.start_naming(),
            Part::Field => {}
            Part::AddApps => match self.view {
                View::Folder(f) => self.show(View::Pick(f)),
                View::Pick(f) => self.show(View::Folder(f)),
                _ => {}
            },
            Part::Letter(i) => {
                let y = self.start_of(i);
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
            Part::Power => return After::Power,
            Part::Hit(_) | Part::Pin(_) | Part::Fresh(_) | Part::File(_) | Part::All(_) | Part::Inside(_) => {
                if let Some(h) = self.hit(part) {
                    if h.kind == Kind::Answer {
                        return After::Copy(h.target.clone());
                    }
                    return After::Open { target: h.target.clone(), app: !matches!(part, Part::File(_)) && h.kind != Kind::Command };
                }
            }
        }
        After::Stay
    }

    /// Names only of those whose icons are visible.
    pub fn tip(&self, part: Part) -> Option<String> {
        match part {
            Part::Power => Some(i18n::t("dock.start.power.power").into()),
            Part::NewFolder => Some(i18n::t("dock.start.draw.new_folder").into()),
            Part::Place(i) => Some(i18n::t(PLACES[i].1).into()),
            Part::Options => Some(i18n::t("dock.start.customise_the_menu").into()),
            Part::Pin(i) if !self.look.names() && self.hit(part).is_none() => Some(self.pins.name(i).into()),
            Part::Pin(_) | Part::Inside(_) if !self.look.names() => self.hit(part).map(|h| h.name.clone()),
            _ => None,
        }
    }
}

/// Letter the program is listed under.
fn letter(name: &str) -> char {
    fold(name).chars().next().filter(|c| c.is_alphabetic()).and_then(|c| c.to_uppercase().next()).unwrap_or('#')
}
