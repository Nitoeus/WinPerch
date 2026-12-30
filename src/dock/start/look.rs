//! User-specific look of the start menu; kept in `settings.txt`. New option: a row in the `ROWS` or `SWITCHES`
//! table and a method where it is used.

use super::layout::PAD;
use super::stack::HEADING;
use crate::{i18n, sys};

pub struct Row {
    /// Name in the settings file.
    key: &'static str,
    /// Text keys of the name and the choices.
    name: &'static str,
    choices: &'static [&'static str],
    first: usize,
}

pub const ROWS: [Row; 4] = [
    Row { key: "start-icon-size", name: "dock.start.look.icon_size", choices: &["dock.start.look.small", "dock.start.look.medium", "dock.start.look.large"], first: 1 },
    Row { key: "start-width", name: "dock.start.look.menu_width", choices: &["dock.start.look.narrow", "dock.start.look.medium", "dock.start.look.wide"], first: 1 },
    Row { key: "start-height", name: "dock.start.look.menu_height", choices: &["dock.start.look.short", "dock.start.look.medium", "dock.start.look.tall"], first: 1 },
    Row { key: "start-page", name: "dock.start.look.opens_on", choices: &["dock.start.look.home", "dock.start.look.all_programs"], first: 0 },
];

/// Name in the settings file and text key. All start on.
const SWITCHES: [(&str, &str); 4] = [
    ("start-names", "dock.start.look.icon_names"),
    ("start-recent-apps", "dock.start.look.recently_added"),
    ("start-recent-files", "dock.start.look.recent_files"),
    ("start-places", "dock.start.look.folder_shortcuts"),
];

impl Row {
    pub fn name(&self) -> &'static str {
        i18n::t(self.name)
    }

    pub fn choices(&self) -> impl ExactSizeIterator<Item = &'static str> {
        self.choices.iter().map(|c| i18n::t(c))
    }
}

pub fn switch_name(i: usize) -> &'static str {
    i18n::t(SWITCHES[i].1)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look {
    pub picks: [usize; ROWS.len()],
    pub on: [bool; SWITCHES.len()],
    /// Widest inside that fits the screen; not a choice.
    pub most: f32,
}

impl Default for Look {
    fn default() -> Self {
        Self { picks: ROWS.map(|r| r.first), on: [true; SWITCHES.len()], most: f32::MAX }
    }
}

impl Look {
    /// `screen`: width of the screen it opens on.
    pub fn load(screen: f32) -> Self {
        let first = Self::default();
        Self {
            most: (screen - 2.0 * PAD - 16.0).max(NARROWEST),
            picks: std::array::from_fn(|i| sys::number(ROWS[i].key).map(|v| v as usize).filter(|v| *v < ROWS[i].choices.len()).unwrap_or(first.picks[i])),
            on: std::array::from_fn(|i| sys::number(SWITCHES[i].0) != Some(0)),
        }
    }

    /// Writes only what differs from `old`. Tests do not touch the user's settings.
    pub fn save(&self, old: &Self) {
        if cfg!(test) {
            return;
        }
        for (i, r) in ROWS.iter().enumerate().filter(|(i, _)| self.picks[*i] != old.picks[*i]) {
            sys::set_number(r.key, self.picks[i] as u32);
        }
        for (i, s) in SWITCHES.iter().enumerate().filter(|(i, _)| self.on[*i] != old.on[*i]) {
            sys::set_number(s.0, self.on[i] as u32);
        }
    }

    /// Icon in the grid.
    pub fn side(&self) -> f32 {
        [24.0, 36.0, 48.0][self.picks[0]]
    }

    /// Icon in a list.
    pub fn small_side(&self) -> f32 {
        [20.0, 24.0, 32.0][self.picks[0]]
    }

    /// Size icons are asked for: never smaller than on screen, or they look blurry. Below 48 old programs have
    /// only rough ones. `scale`: screen pixels per unit.
    pub fn pixels(&self, scale: f32) -> i32 {
        let need = (self.side() * scale).ceil() as i32;
        [48, 64, 96, 128].into_iter().find(|p| *p >= need).unwrap_or(256)
    }

    /// Item with two lines of text.
    pub fn line(&self) -> f32 {
        [38.0, 44.0, 52.0][self.picks[0]]
    }

    /// Item with a single line of text.
    pub fn row(&self) -> f32 {
        [34.0, 38.0, 46.0][self.picks[0]]
    }

    pub fn inner(&self) -> f32 {
        self.most.min([460.0, 552.0, 736.0][self.picks[1]])
    }

    pub fn width(&self) -> f32 {
        self.inner() + 2.0 * PAD
    }

    pub fn columns(&self) -> usize {
        (self.inner() / [78.0, 92.0, 110.0][self.picks[0]]) as usize
    }

    /// Column of the lists.
    pub fn lists(&self) -> usize {
        (self.inner() / 184.0) as usize
    }

    pub fn cell_w(&self) -> f32 {
        self.inner() / self.columns() as f32
    }

    pub fn cell_h(&self) -> f32 {
        self.side() + if self.names() { 52.0 } else { 28.0 }
    }

    pub fn body(&self) -> f32 {
        BODIES[self.picks[2]]
    }

    pub fn opens_all(&self) -> bool {
        self.picks[3] == 1
    }

    pub fn names(&self) -> bool {
        self.on[0]
    }

    pub fn fresh(&self) -> bool {
        self.on[1]
    }

    pub fn files(&self) -> bool {
        self.on[2]
    }

    pub fn places(&self) -> bool {
        self.on[3]
    }
}

const BODIES: [f32; 3] = [258.0, USUAL, TALLEST];
pub const USUAL: f32 = 394.0;
pub const TALLEST: f32 = 442.0;
/// The buttons at the bottom need this much.
const NARROWEST: f32 = 380.0;
/// However short the screen, one row of large icons fits.
pub const LEAST: f32 = 2.0 * HEADING + 100.0;
