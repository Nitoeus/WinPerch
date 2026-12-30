//! Look of the bar: sizes, layout and drawing. The buttons at the right end are drawn by modules.

use super::modules::{self, desktop, folder, Facts, Hit, Module, RED, red_label};
use super::motion::{Motion, rest};
use super::start::{self, Menu, Part};
use crate::apps::App;
use crate::badges;
use crate::gfx::{Align, Font, Gfx, Rect};
use crate::measure::{R_LARGE, R_SMALL};
use crate::options::{self, Opt};
use crate::shadow::{self, Cast};
use crate::size;
use crate::{glide, i18n};
use crate::theme::{self, Theme};
use std::collections::HashMap;

// Sizes match PixelPerch's dock.
pub const CANVAS_H: f32 = USUAL_H + start::MOST - start::HEIGHT;
pub const USUAL_H: f32 = BAR_H + 2.0 * GAP + start::HEIGHT + 34.0;
pub const BAR_H: f32 = 48.0;
pub const RADIUS: f32 = R_LARGE;
/// Corner of the start menu and of the panels.
pub const MENU_RADIUS: f32 = 20.0;
pub const GAP: f32 = 8.0;
#[cfg(test)]
pub const BAR_Y: f32 = CANVAS_H - GAP - BAR_H;
pub const RESERVED: f32 = BAR_H + GAP + 4.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockStyle {
    /// Floating pill bar at the bottom (default).
    Floating = 0,
    /// Pill bar touching the bottom edge.
    Docked = 1,
    /// Full width covering the whole bottom edge of the screen.
    Full = 2,
}

impl DockStyle {
    pub fn current() -> Self {
        match crate::sys::number("dock-style") {
            Some(1) => Self::Docked,
            Some(2) => Self::Full,
            _ => Self::Floating,
        }
    }

    pub fn set(self) {
        crate::sys::set_number("dock-style", self as u32);
    }

    pub fn gap(self) -> f32 {
        match self {
            Self::Floating => GAP,
            Self::Docked | Self::Full => 0.0,
        }
    }

    pub fn radius(self) -> f32 {
        match self {
            Self::Floating => RADIUS,
            Self::Docked => 12.0,
            Self::Full => 0.0,
        }
    }

    pub fn bar_y(self) -> f32 {
        CANVAS_H - self.gap() - BAR_H
    }

    pub fn reserved(self) -> f32 {
        match self {
            Self::Floating => RESERVED,
            Self::Docked => BAR_H + 2.0,
            Self::Full => BAR_H,
        }
    }
}

/// Height of the dock's window in pixels. Everything that needs its bottom edge takes it from here: rounding it
/// another way leaves a line open under the bar.
pub fn canvas_px(scale: f32) -> i32 {
    (CANVAS_H * scale).round() as i32
}

/// Height of the shadow's window in pixels.
pub fn shadow_px(scale: f32) -> i32 {
    (SHADOW_H * scale).round() as i32
}

/// First row of pixels of a bar touching the bottom edge. The room for windows ends right above it.
pub fn top_px(scale: f32) -> i32 {
    canvas_px(scale) - (BAR_H * scale).round() as i32
}

/// A bar touching the bottom edge goes this far beyond it: the last pixel must not stay half covered.
const BEYOND: f32 = 1.0;
const PAD: f32 = 6.0;
/// The bar's shadow window takes this much room at the bottom of the screen.
pub const SHADOW_H: f32 = GAP + BAR_H + SWELL + shadow::REACH;
/// Room opened around the menu and panel for their shadows.
pub const AROUND: f32 = shadow::REACH;
pub const CELL: f32 = 36.0;
const SPLIT: f32 = 13.0;
/// The bar gets this much thicker under the cursor.
pub const SWELL: f32 = 2.0;

/// The icon under the cursor grows this much.
pub fn growth() -> f32 {
    [0.0, 0.08, 0.22][options::get(Opt::Growth).min(2) as usize]
}

fn icon_size() -> f32 {
    20.0 * size::factor(size::ICON)
}

/// Background of the foreground app and of the one under the cursor.
pub fn plate_size() -> f32 {
    (icon_size() + 8.0).max(28.0)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Item {
    Start,
    Search,
    App(usize),
    /// Button at the right end: its index in `Scene::modules`.
    Module(usize),
    /// A part of the start menu.
    Menu(Part),
    /// A part of the open panel.
    Panel(Hit),
}

impl Item {
    /// Not on the bar but on a panel above it.
    pub fn floats(self) -> bool {
        matches!(self, Item::Menu(_) | Item::Panel(_))
    }
}

pub struct Layout {
    pub bar: Rect,
    pub items: Vec<(Rect, Item)>,
    split: f32,
    pub panel: Option<Rect>,
    pub menu: Option<Rect>,
}

impl Layout {
    fn place(&self, item: Item) -> Rect {
        self.items.iter().find(|(_, i)| *i == item).map_or(self.bar, |(r, _)| *r)
    }

    /// The opened panel stands above this button.
    pub fn middle(&self, button: Item) -> f32 {
        let r = self.place(button);
        r.x + r.w / 2.0
    }

    /// Where on this button `x` is, from its left edge.
    pub fn on(&self, button: Item, x: f32) -> f32 {
        x - self.place(button).x
    }
}

/// Centred or full-width bar. With many apps the cells narrow so the bar does not overflow the screen. `end`:
/// widths of the buttons at the right end.
fn lay(screen: f32, apps: usize, end: &[(f32, Item)], style: DockStyle) -> Layout {
    let bar_y = style.bar_y();
    let end_w: f32 = end.iter().map(|e| e.0).sum();
    if style == DockStyle::Full {
        let bar = Rect::new(0.0, bar_y, screen, BAR_H);
        let right_x = screen - PAD - end_w;
        let split = right_x - SPLIT / 2.0;
        let front_max_right = split - SPLIT / 2.0;
        let avail = (front_max_right - PAD).max(2.0 * CELL);
        let cell = if apps == 0 { CELL } else { CELL.min((avail - 2.0 * CELL) / apps as f32).max(10.0) };
        let front_w = 2.0 * CELL + cell * apps as f32;
        let mut x = ((screen - front_w) / 2.0).round().min(front_max_right - front_w).max(PAD);
        let mut items = Vec::new();
        let front = [(CELL, Item::Start), (CELL, Item::Search)].into_iter().chain((0..apps).map(|i| (cell, Item::App(i))));
        for (w, item) in front {
            items.push((Rect::new(x, bar_y, w, BAR_H), item));
            x += w;
        }
        x = right_x;
        for (w, item) in end {
            items.push((Rect::new(x, bar_y, *w, BAR_H), *item));
            x += w;
        }
        return Layout { bar, items, split, panel: None, menu: None };
    }
    let fixed = 2.0 * PAD + 2.0 * CELL + SPLIT + end_w;
    let cell = if apps == 0 { CELL } else { CELL.min((screen - 40.0 - fixed) / apps as f32) };
    let w = fixed + cell * apps as f32;
    // Snaps to whole pixels so icons and text are not blurry.
    let bar = Rect::new(((screen - w) / 2.0).round(), bar_y, w, BAR_H);
    let mut x = bar.x + PAD;
    let mut items = Vec::new();
    let front = [(CELL, Item::Start), (CELL, Item::Search)].into_iter().chain((0..apps).map(|i| (cell, Item::App(i))));
    for (w, item) in front {
        items.push((Rect::new(x, bar_y, w, BAR_H), item));
        x += w;
    }
    let split = x + SPLIT / 2.0;
    x += SPLIT;
    for (w, item) in end {
        items.push((Rect::new(x, bar_y, *w, BAR_H), *item));
        x += w;
    }
    Layout { bar, items, split, panel: None, menu: None }
}

/// The bar and the panel or menu open above it.
pub fn layout(s: &Scene, screen: f32) -> Layout {
    let end: Vec<_> = s.modules.iter().enumerate().filter_map(|(i, m)| Some((m.width(&s.facts)?, Item::Module(i)))).collect();
    let mut l = lay(screen, s.apps.len(), &end, s.style);
    // The desktop button reaches the end of the bar: throwing the cursor into the corner is enough.
    if let Some((r, Item::Module(i))) = l.items.last_mut() && s.modules[*i].name() == desktop::NAME {
        r.w = l.bar.x + l.bar.w - r.x;
    }
    let top = s.style.bar_y() - GAP;
    if let Some(i) = s.sheet {
        let m = &s.modules[i];
        let p = modules::place(m.size(&s.facts), l.middle(s.button(i)), top, screen);
        l.panel = Some(p);
        l.items.extend(m.parts(&s.facts, p).into_iter().map(|(r, h)| (r, Item::Panel(h))));
    }
    if let Some(m) = &s.menu {
        let (p, parts) = m.place(l.bar.x + l.bar.w / 2.0, top);
        l.menu = Some(p);
        l.items.extend(parts.into_iter().map(|(r, p)| (r, Item::Menu(p))));
    }
    l
}

pub struct Scene {
    pub apps: Vec<App>,
    pub front: isize,
    pub hover: Option<Item>,
    /// The mouse button is down on it.
    pub pressed: Option<Item>,
    /// The cursor's last position on the bar; icons near it grow.
    pub cursor: f32,
    pub facts: Facts,
    pub modules: Vec<Box<dyn Module>>,
    /// Module whose panel is open.
    pub sheet: Option<usize>,
    pub menu: Option<Menu>,
    /// No name label is drawn while the preview is open.
    pub preview: bool,
    /// Windows asking for attention (flashing).
    pub calling: Vec<isize>,
    /// Windows with a number in their title: "(3) Discord".
    pub titled: HashMap<isize, u32>,
    /// The app being dragged.
    pub drag: Option<usize>,
    /// When the dragged one is dropped, it forms a folder with this.
    pub join: Option<usize>,
    /// When something dragged from outside is dropped, it goes before this app.
    pub insert: Option<usize>,
    pub style: DockStyle,
}

impl Scene {
    pub fn new(modules: Vec<Box<dyn Module>>, facts: Facts) -> Self {
        Self { apps: Vec::new(), front: 0, hover: None, pressed: None, cursor: 0.0, facts, modules, sheet: None, menu: None, preview: false, calling: Vec::new(), titled: HashMap::new(), drag: None, join: None, insert: None, style: DockStyle::current() }
    }

    pub fn module(&self, name: &str) -> Option<usize> {
        self.modules.iter().position(|m| m.name() == name)
    }

    /// The item that opens this module's panel: for a folder, its icon on the dock.
    pub fn button(&self, i: usize) -> Item {
        let icon = self.facts.folder.as_ref().filter(|_| self.modules[i].name() == folder::NAME).and_then(|f| self.apps.iter().position(|a| a.target == f.target));
        icon.map_or(Item::Module(i), Item::App)
    }

    /// Is this folder's panel open?
    pub fn shows(&self, folder: &str) -> bool {
        self.sheet.is_some_and(|i| self.modules[i].name() == folder::NAME) && self.facts.folder.as_ref().is_some_and(|f| f.target == folder)
    }

    /// Name of the part in the panel.
    pub fn tip(&self, hit: Hit) -> Option<String> {
        self.modules[self.sheet?].tip(hit)
    }
}

/// If dropped with the cursor here, before which pin does it go?
pub fn insert_at(s: &Scene, l: &Layout, x: f32) -> usize {
    l.items.iter().filter(|(r, i)| matches!(i, Item::App(n) if s.apps[*n].pinned) && r.x + r.w / 2.0 < x).count()
}

/// Is the cursor over the button that shows the desktop?
pub fn on_desktop(s: &Scene, l: &Layout, x: f32) -> bool {
    l.items.iter().any(|(r, i)| matches!(i, Item::Module(n) if s.modules[*n].name() == desktop::NAME) && x >= r.x && x < r.x + r.w)
}

/// Current position of the bar.
fn bar_now(s: &Scene, l: &Layout, m: &Motion) -> Rect {
    let swell = if s.style == DockStyle::Full || growth() == 0.0 { 0.0 } else { SWELL * m.lens.value };
    let w = if s.style == DockStyle::Full { l.bar.w } else { m.width.value };
    Rect::new(l.bar.x + (l.bar.w - w) / 2.0, s.style.bar_y() - swell + (BAR_H + s.style.gap() + SWELL) * m.tuck.value, w, BAR_H + swell)
}

/// What the bar covers: its position. If it touches the bottom edge, from a whole pixel to beyond the screen:
/// a half covered row would show the desktop between the bar and the window above it.
fn ground(style: DockStyle, bar: Rect, scale: f32) -> Rect {
    if style.gap() != 0.0 {
        return bar;
    }
    let up = style.bar_y() - top_px(scale) as f32 / scale;
    Rect { y: bar.y - up, h: bar.h + up + BEYOND, ..bar }
}

/// Shadow of the bar, with its place on the canvas; fades while hiding.
pub fn cast(s: &Scene, l: &Layout, m: &Motion, scale: f32) -> Cast {
    Cast { body: ground(s.style, bar_now(s, l, m), scale), radius: s.style.radius(), shoulder: 0.0, strength: 1.0 - m.tuck.value.clamp(0.0, 1.0) }
}

pub fn draw(g: &mut Gfx, s: &Scene, l: &Layout, m: &Motion) {
    let t = &theme::theme(s.facts.dark);
    let bar = bar_now(s, l, m);
    let radius = s.style.radius();
    // The panel is drawn before the bar so it comes out from behind it.
    if let Some(p) = l.panel.or(l.menu) {
        let (body, r, fade) = if m.pop.on { (m.pop.body(), m.pop.radius.value, m.pop.fade.value.clamp(0.0, 1.0)) } else { (p, MENU_RADIUS, 1.0) };
        g.shadow(&Cast { body, radius: r, shoulder: 0.0, strength: ((body.h - 20.0) / 60.0).clamp(0.0, 1.0) });
        g.body(body, r, 0.0, theme::glass(t));
        g.push_clip(body, r);
        g.alpha = fade;
        // The contents rise into place as they appear.
        g.shifted(0.0, 12.0 * (1.0 - fade), |g| inside(g, s, t, l, p));
        g.alpha = 1.0;
        g.pop_clip();
        g.edge(body, r, 0.0, t.edge());
    }
    let all = ground(s.style, bar, g.scale());
    g.body(all, radius, 0.0, theme::glass(t));
    g.push_clip(all, radius);
    let mut split = None;
    for (i, (r, item)) in l.items.iter().filter(|(_, i)| !i.floats()).enumerate() {
        let look = m.looks.get(i);
        let dx = look.map_or(0.0, |k| k.dx.value);
        if matches!(item, Item::Module(_)) {
            split.get_or_insert(l.split + dx);
        }
        let cell = Rect::new(r.x + dx, bar.y, r.w, bar.h);
        paint(g, s, t, cell, *item, m.zoom(s, cell.x + r.w / 2.0), look.map_or(rest(s, *item), |k| (k.size.value, k.lit.value, k.mark.value)));
    }
    g.fill(Rect::new(split.unwrap_or(l.split).floor(), bar.y + bar.h * 0.3, 1.0, bar.h * 0.4), 0.0, t.veil.a(0.2));
    // Where something dragged from outside will go: right edge of the previous item.
    let before = s.insert.map(|i| if i == 0 { Item::Search } else { Item::App(i - 1) });
    if let Some((r, _)) = l.items.iter().find(|(_, i)| Some(*i) == before) {
        g.fill(Rect::new((r.x + r.w).round() - 1.5, bar.y + bar.h * 0.2, 3.0, bar.h * 0.6), 1.5, t.accent());
    }
    g.pop_clip();
    // Across the whole screen only the top line is seen; the sides stay beyond it.
    let lined = if s.style == DockStyle::Full { Rect::new(all.x - BEYOND, all.y, all.w + 2.0 * BEYOND, all.h) } else { all };
    g.edge(lined, radius, 0.0, t.edge());
    if let Some((r, text)) = label(g, s, l, bar.y) {
        // The label appears together with its button's background.
        let at = l.items.iter().filter(|(_, i)| !i.floats()).position(|(_, i)| s.hover == Some(*i));
        g.alpha = at.and_then(|i| m.looks.get(i)).map_or(1.0, |k| k.lit.value.clamp(0.0, 1.0));
        g.fill(r, 6.0, t.surface);
        g.text(&text, r, LABEL, t.ink);
        g.alpha = 1.0;
    }
}

/// Inside of the open panel or menu; `p` is the body's final position.
fn inside(g: &mut Gfx, s: &Scene, t: &Theme, l: &Layout, p: Rect) {
    if let Some(m) = &s.menu {
        let part = |i: &Item| if let Item::Menu(p) = i { Some(*p) } else { None };
        return m.draw(g, t, p, s.hover.as_ref().and_then(part));
    }
    if let Some(i) = s.sheet {
        glide::scope(("sheet", i));
        let part = |i: &Item| if let Item::Panel(h) = i { Some(*h) } else { None };
        let parts: Vec<_> = l.items.iter().filter_map(|(r, i)| Some((*r, part(i)?))).collect();
        s.modules[i].draw(g, t, &s.facts, p, &parts, s.hover.as_ref().and_then(part));
    }
}

const LABEL: Font = Font::new(120, 400).align(Align::Center);

fn paint(g: &mut Gfx, s: &Scene, t: &Theme, r: Rect, item: Item, zoom: f32, (grown, lit, mark): (f32, f32, f32)) {
    let zoom = zoom * grown.max(0.0);
    let accent = t.accent();
    let (cx, cy) = (r.x + r.w / 2.0, r.y + r.h / 2.0);
    let square = |side: f32| Rect::new(cx - side / 2.0, cy - side / 2.0, side, side);
    // Font size grows in 0.5 steps so no new text format is created every frame.
    let size = |base: f32| (base * zoom / 5.0).round() as u32 * 5;
    match item {
        Item::Start => {
            let (side, gap) = (7.25 * zoom, 1.5 * zoom);
            for (dx, dy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                let at = |d: f32| d * (side + gap) / 2.0 - side / 2.0;
                g.fill(Rect::new(cx + at(dx), cy + at(dy), side, side), 1.5, accent);
            }
        }
        Item::Search => g.icon('\u{E721}', r, size(190.0), t.ink),
        Item::Menu(_) | Item::Panel(_) => {}
        Item::Module(i) => {
            let m = &s.modules[i];
            if lit > 0.01 {
                let h = m.plate();
                g.fill(Rect::new(r.x + 1.0, cy - h / 2.0, r.w - 2.0, h), R_SMALL, t.veil.a(0.10 * lit.min(1.0)));
            }
            m.button(g, t, r, &s.facts, s.sheet == Some(i));
        }
        Item::App(i) => {
            let a = &s.apps[i];
            let active = a.windows.contains(&s.front);
            let plate = plate_size().min(r.w - 4.0) * zoom;
            let front = ((mark - 6.0) / 10.0).clamp(0.0, 1.0);
            if s.join == Some(i) {
                g.fill(square(plate + 4.0), 9.0, accent.a(0.35));
            }
            if front > 0.01 {
                g.fill(square(plate), 7.0 * zoom, t.ink.a(0.12 * front));
            }
            let at = square(icon_size().min(r.w - 4.0) * zoom);
            g.alpha = if s.drag == Some(i) { 0.55 } else { grown.clamp(0.0, 1.0) };
            match &a.icon {
                _ if a.is_folder() => {
                    g.fill(at, at.w * 0.25, t.veil.a(0.16 * g.alpha));
                    let side = at.w * 0.36;
                    for (n, icon) in a.inside.iter().take(4).enumerate().filter_map(|(n, a)| Some((n, a.icon.as_ref()?))) {
                        let step = at.w * 0.42;
                        g.image(icon, Rect::new(at.x + at.w * 0.11 + (n % 2) as f32 * step, at.y + at.w * 0.11 + (n / 2) as f32 * step, side, side), 0.0);
                    }
                }
                Some(p) => g.image(p, at, 0.0),
                None => g.icon('\u{ECAA}', at, size(160.0), t.dim),
            }
            g.alpha = 1.0;
            if let Some(n) = badges::label(waiting(s, a)).filter(|_| options::on(Opt::Badges)) {
                red_label(g, &n, r, at.x + at.w - 7.0, at.y - 5.0);
            } else if a.windows.iter().any(|w| s.calling.contains(w)) {
                g.fill(Rect::new(at.x + at.w - 5.0, at.y - 2.0, 8.0, 8.0), 4.0, RED);
            }
            if mark > 0.5 {
                let w = mark;
                let inset = ((r.h - plate) / 2.0 - 3.0) / 2.0;
                g.fill(Rect::new(cx - w / 2.0, r.y + r.h - inset - 3.0, w, 3.0), 1.5, if active { accent } else { t.dim });
            }
        }
    }
}

/// Unseen notifications; the foreground app's are already being seen.
fn waiting(s: &Scene, a: &App) -> u32 {
    a.each().iter().filter(|a| !a.windows.contains(&s.front)).map(|a| waiting_for(s, a)).sum()
}

/// The larger of the count in the Windows registry and the one in the window title.
fn waiting_for(s: &Scene, a: &App) -> u32 {
    let kept = a.ids.iter().filter_map(|id| s.facts.counts.get(&id.to_lowercase())).max();
    let titled = a.windows.iter().filter_map(|w| s.titled.get(w)).max();
    kept.max(titled).copied().unwrap_or(0)
}

/// Name of what is under the cursor, above the bar.
fn label(g: &mut Gfx, s: &Scene, l: &Layout, top: f32) -> Option<(Rect, String)> {
    let item = s.hover.filter(|_| !s.preview)?;
    let (r, _) = l.items.iter().find(|(_, i)| *i == item)?;
    let text = match item {
        Item::Start => i18n::t("dock.bar.start").to_string(),
        Item::Search => i18n::t("dock.bar.search").to_string(),
        Item::Module(i) => s.modules[i].label(&s.facts, l.on(item, s.cursor)),
        Item::Menu(p) => s.menu.as_ref()?.tip(p)?,
        Item::Panel(h) => s.tip(h)?,
        Item::App(i) => {
            let a = s.apps.get(i)?;
            match waiting(s, a) {
                n if n > 0 => i18n::tf("dock.bar.name_with_count", &[("name", &a.name), ("n", &n)]),
                _ => a.name.clone(),
            }
        }
    };
    let w = (g.width(&text, LABEL) + 20.0).min(LABEL_MAX);
    let top = if item.floats() { r.y + 2.0 } else { top - 8.0 };
    // While a panel is open, the bar's label must not cover it.
    if (l.panel.is_some() || s.menu.is_some() || !options::on(Opt::Names)) && !item.floats() {
        return None;
    }
    let mut x = r.x + r.w / 2.0 - w / 2.0;
    if s.style == DockStyle::Full {
        // The corner button's name must not overflow the screen.
        x = x.min(l.bar.w - w - 8.0);
    }
    Some((Rect::new(x.round(), top - 28.0, w, 28.0), text))
}

pub const LABEL_MAX: f32 = 260.0;

#[cfg(test)]
mod tests {
    use super::super::modules::{quick, tests::{facts, sample}};
    use super::super::wave;
    use super::*;
    use crate::net::Net;
    use crate::theme::snapshot;

    #[test]
    fn bar_stays_on_screen_and_items_do_not_overlap() {
        let end = [(26.0, Item::Module(0)), (74.0, Item::Module(1))];
        for style in [DockStyle::Floating, DockStyle::Docked, DockStyle::Full] {
            for (screen, apps) in [(1920.0, 0), (1920.0, 12), (1280.0, 60)] {
                let l = lay(screen, apps, &end, style);
                if style == DockStyle::Full {
                    assert_eq!((l.bar.x, l.bar.w), (0.0, screen));
                } else {
                    assert!(l.bar.x >= 19.0 && l.bar.x + l.bar.w <= screen - 19.0, "{style:?} {apps}");
                    let last = l.items.last().unwrap().0;
                    assert!((last.x + last.w + PAD - l.bar.x - l.bar.w).abs() < 0.1);
                }
                assert_eq!(l.items.len(), apps + 4);
                for p in l.items.windows(2) {
                    assert!(p[0].0.x + p[0].0.w <= p[1].0.x + 0.01, "{style:?} {apps}");
                }
            }
        }
    }

    #[test]
    fn dropped_items_go_between_the_pins() {
        let app = |pinned| App { pinned, ..App::default() };
        let s = Scene { apps: vec![app(true), app(true), app(false)], ..Scene::new(Vec::new(), facts(true)) };
        let l = layout(&s, 1920.0);
        let at = |i: usize, part: f32| l.items.iter().find(|(_, x)| *x == Item::App(i)).map(|(r, _)| r.x + r.w * part).unwrap();
        // Nothing can be put between open but unpinned apps.
        assert_eq!([0.0, at(0, 0.4), at(0, 0.6), at(1, 0.4), at(1, 0.6), at(2, 0.9), 1920.0].map(|x| insert_at(&s, &l, x)), [0, 0, 1, 1, 2, 2, 2]);
    }

    #[test]
    fn a_bar_at_the_edge_covers_whole_pixels_at_every_size() {
        for dpi in [96, 120, 144, 168, 192, 240, 288] {
            for size in 80..=180 {
                let scale = dpi as f32 / 96.0 * (size as f32 / 100.0);
                for style in [DockStyle::Docked, DockStyle::Full] {
                    let r = ground(style, lay(1920.0, 5, &[], style).bar, scale);
                    assert!((r.y + r.h) * scale >= canvas_px(scale) as f32, "{style:?} {dpi} {size}");
                    let top = r.y * scale;
                    assert!((top - top.round()).abs() < 0.01, "{style:?} {dpi} {size}: {top}");
                }
                // Windows end where a full bar begins.
                let room = canvas_px(scale) - (DockStyle::Full.reserved() * scale).round() as i32;
                assert_eq!(room, top_px(scale));
            }
        }
        let bar = lay(1920.0, 5, &[], DockStyle::Floating).bar;
        assert_eq!(ground(DockStyle::Floating, bar, 1.2).h, bar.h);
    }

    /// Whole, just above whole and half pixels.
    #[test]
    #[ignore = "draws with the graphics card"]
    fn the_first_and_last_lines_are_drawn_like_the_rest() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED) }.unwrap();
        for scale in [1.0, 1.2, 1.1 * 1.25, 1.1 * 1.75, 1.2 * 1.5] {
            for style in [DockStyle::Docked, DockStyle::Full] {
                let s = Scene { style, ..scene(true, sample(0, 0, 0, 0, 0)) };
                let l = layout(&s, W);
                let mut m = Motion::new();
                m.width.snap(l.bar.w);
                let (w, h) = ((W * scale) as usize, canvas_px(scale) as usize);
                let px = crate::theme::pixels(w as u32, h as u32, scale, |g| draw(g, &s, &l, &m));
                // Between the last app and the buttons, where nothing but the glass is.
                let x = ((l.split - 6.0) * scale) as usize;
                let at = |up: usize| px[((h - up) * w + x) * 4 + 3];
                assert!(at(1) > 0 && at(1).abs_diff(at(4)) <= 1, "{style:?} {scale}: {} {}", at(1), at(4));
                let first = h - top_px(scale) as usize;
                assert!(at(first).abs_diff(at(first - 4)) <= 1 && at(first + 1) <= 1, "{style:?} {scale}: {} {}", at(first), at(first + 1));
            }
        }
    }

    const W: f32 = 880.0;
    fn scene(dark: bool, modules: Vec<Box<dyn Module>>) -> Scene {
        let apps = [("explorer.exe", 1), ("notepad.exe", 1), ("System32\\cmd.exe", 0), ("regedit.exe", 1), ("System32\\mspaint.exe", 0), ("System32\\taskmgr.exe", 2), ("System32\\charmap.exe", 0)]
            .iter()
            .enumerate()
            .map(|(i, (f, n))| {
                let target = format!("C:\\Windows\\{f}");
                App { name: "Not Defteri".into(), icon: crate::search::sample_icon(&target), target, pinned: true, windows: (0..*n).map(|w| w + i as isize * 10).collect(), ids: vec![i.to_string()], ..App::default() }
            })
            .collect();
        Scene { apps, front: 10, ..Scene::new(modules, Facts { battery: None, counts: Default::default(), ..facts(dark) }) }
    }

    fn shoot(name: &str, s: &Scene) {
        let l = layout(s, W);
        let mut m = Motion::new();
        m.width.snap(l.bar.w);
        snapshot(&format!("{name}{}", if s.facts.dark { "" } else { "-light" }), W, CANVAS_H, |g| {
            g.shadow(&cast(s, &l, &m, g.scale()));
            draw(g, s, &l, &m);
        });
    }

    #[test]
    fn desktop_button_reaches_the_end_of_the_bar() {
        for style in [DockStyle::Floating, DockStyle::Docked, DockStyle::Full] {
            let mut s = scene(true, sample(0, 0, 0, 0, 0));
            s.style = style;
            let l = layout(&s, W);
            let (r, i) = *l.items.last().unwrap();
            assert_eq!(i, Item::Module(s.module(desktop::NAME).unwrap()));
            assert!((r.x + r.w - l.bar.x - l.bar.w).abs() < 0.1 && r.w >= 14.0, "{style:?}");
            assert!(on_desktop(&s, &l, r.x + r.w / 2.0) && !on_desktop(&s, &l, r.x - 1.0));
        }
    }

    #[test]
    #[ignore = "writes images into target/screens"]
    fn screens() {
        unsafe { windows::Win32::System::WinRT::RoInitialize(windows::Win32::System::WinRT::RO_INIT_SINGLETHREADED) }.unwrap();
        use start::View as V;
        for dark in [true, false] {
            for (name, view, text, hover) in [("start", V::Home, "", Part::Pin(1)), ("start-bottom", V::Home, "", Part::File(1)), ("start-search", V::Home, "not", Part::Hit(2)), ("start-sum", V::Home, "125*8", Part::Hit(2)), ("start-all", V::All, "", Part::All(4)), ("start-folder", V::Folder(2), "", Part::Inside(1)), ("start-pick", V::Pick(2), "", Part::Pick(3)), ("start-options", V::Options, "", Part::Choice(1, 2)), ("start-large", V::Home, "", Part::Pin(1)), ("start-small", V::Home, "", Part::Pin(1))] {
                let mut s = scene(dark, sample(0, 0, 0, 0, 0));
                let mut m = start::tests::menu(40, text);
                m.view = view;
                let size = if name == "start-large" { 2 } else { 0 };
                if matches!(name, "start-large" | "start-small") {
                    (0..3).for_each(|row| drop(m.press(Part::Choice(row, size))));
                }
                m.scroll(if name == "start-bottom" { 999.0 } else { 0.0 });
                if name == "start-sum" {
                    m.hits.insert(0, crate::search::Hit { name: "1.000".into(), detail: "125 × 8 · seçince kopyalanır".into(), target: "1000".into(), kind: crate::search::Kind::Answer, icon: None });
                }
                (s.menu, s.hover) = (Some(m), Some(Item::Menu(hover)));
                shoot(name, &s);
            }
        }
        {
            let mut s = scene(true, sample(0, 0, 0, 0, 0));
            s.menu = Some(start::tests::menu(40, ""));
            let l = layout(&s, W);
            let r = l.items.iter().find(|(_, i)| *i == Item::Menu(Part::Pin(4))).unwrap().0;
            s.menu.as_mut().unwrap().drag_to(Part::Pin(0), r.x + r.w / 2.0, r.y + 40.0, l.menu.unwrap());
            shoot("start-drag", &s);
        }
        for dark in [true, false] {
            let mut s = scene(dark, sample(0, 0, 0, 0, 0));
            let names = ["Dosya Gezgini", "Komut İstemi", "Paint", "Karakter Eşlem"];
            let mut inside: Vec<App> = [0, 2, 4, 6].map(|i| s.apps[i].clone()).to_vec();
            inside.iter_mut().zip(names).for_each(|(a, n)| a.name = n.into());
            s.apps.retain(|a| !inside.iter().any(|b| b.target == a.target));
            let windows = inside.iter().flat_map(|a| a.windows.clone()).collect();
            s.apps.insert(1, App { target: crate::apps::folder_key("Araçlar"), name: "Araçlar".into(), pinned: true, windows, inside, ..App::default() });
            (s.sheet, s.facts.folder, s.hover) = (s.module(folder::NAME), Some(s.apps[1].clone()), Some(Item::Panel((0, 1))));
            shoot("dock-folder", &s);
            s.facts.naming = Some(Default::default());
            shoot("dock-folder-name", &s);
            (s.sheet, s.drag, s.join, s.hover) = (None, Some(0), Some(2), None);
            shoot("dock-folder-drop", &s);
            (s.drag, s.join, s.insert) = (None, None, Some(2));
            shoot("dock-drop", &s);
        }
        for (dark, over) in [(true, false), (true, true), (false, false), (false, true)] {
            let mut s = scene(dark, sample(if over { 7 } else { 0 }, 0, 0, 0, 0));
            (s.facts, s.calling) = (facts(dark), vec![30]);
            if over {
                (s.sheet, s.hover) = (s.module("background"), Some(Item::Panel((0, 1))));
            }
            shoot(if over { "dock-hover" } else { "dock" }, &s);
        }
        for (dark, style) in [(true, DockStyle::Floating), (false, DockStyle::Floating), (true, DockStyle::Full)] {
            let mut s = scene(dark, sample(0, 0, 0, 0, 0));
            s.style = style;
            s.facts.mic = Some(true);
            let l = layout(&s, W);
            // A song: strong deep notes, weaker towards the high ones.
            let levels: crate::bands::Levels = std::array::from_fn(|i| ((1.0 - i as f32 / 60.0) * (0.55 + 0.45 * (i as f32 * 1.7).sin() * (i as f32 * 0.6).cos())).clamp(0.05, 1.0));
            let name = format!("dock-wave{}{}", if style == DockStyle::Full { "-full" } else { "" }, if dark { "" } else { "-light" });
            snapshot(&name, W, CANVAS_H, |g| {
                wave::look::Look::now().draw(g, &theme::theme(dark), l.bar, style.radius(), &levels);
                let mut m = Motion::new();
                m.width.snap(l.bar.w);
                draw(g, &s, &l, &m);
            });
        }
        for dark in [true, false] {
            let mut s = scene(dark, sample(0, 0, 0, 0, 0));
            let new = crate::service::News::Update(crate::update::State::Available(crate::update::Version::parse("1.1.0").unwrap()));
            s.modules.iter_mut().for_each(|m| m.news(&new));
            s.hover = s.module("update").map(Item::Module);
            shoot("dock-update", &s);
        }
        for (dark, style, name) in [(true, DockStyle::Floating, "dock-desktop"), (false, DockStyle::Full, "dock-desktop-full")] {
            let mut s = scene(dark, sample(0, 0, 0, 0, 0));
            (s.style, s.hover) = (style, s.module(desktop::NAME).map(Item::Module));
            s.facts.battery = Some(crate::sys::Battery { percent: 62, plugged: true });
            shoot(name, &s);
        }
        for dark in [true, false] {
            for (name, module, hover, modules) in [
                ("quick", "quick", (0, quick::SOUND), sample(0, 0, 0, 0, 7)),
                ("quick-cable", "quick", (0, quick::NETWORK), sample(0, 0, 0, 0, 0)),
                ("sound", "quick", (2, 0), sample(0, 6, 3, 0, 0)),
                ("sound-list", "quick", (1, 2), sample(0, 6, 12, 0, 0)),
                ("sound-empty", "quick", (4, 0), sample(0, 0, 1, 0, 0)),
                ("network", "quick", (1, 1), sample(0, 0, 0, 0, 7)),
                ("network-cable", "quick", (2, 0), sample(0, 0, 0, 0, 0)),
                ("bell", "bell", (0, 1), sample(0, 0, 0, 8, 0)),
                ("bell-empty", "bell", (2, 0), sample(0, 0, 0, 0, 0)),
                ("clock", "clock", (0, 2), sample(0, 0, 0, 0, 0)),
                ("desktops", "desktops", (0, 0), sample(0, 0, 4, 0, 0)),
                ("tools", "tools", (0, 1), sample(0, 0, 0, 0, 0)),
                ("background-empty", "background", (0, 0), sample(0, 0, 0, 0, 0)),
                ("background-many", "background", (0, 9), sample(16, 0, 0, 0, 0)),
            ] {
                let mut s = scene(dark, modules);
                (s.sheet, s.hover) = (s.module(module), Some(Item::Panel(hover)));
                s.facts.counts = [(badges::BELL.to_string(), 4)].into();
                if matches!(name, "quick" | "network") {
                    s.facts.net = Net::Wifi;
                }
                let page = if name.starts_with("sound") { quick::SOUND } else { quick::NETWORK };
                let m = &mut s.modules[s.sheet.unwrap()];
                if name.starts_with("sound") || name.starts_with("network") {
                    m.press((quick::home::MORE, page), false, &facts(dark));
                }
                if name == "sound-list" {
                    m.press((0, 0), false, &facts(dark));
                    m.scroll(-99, None, &facts(dark));
                }
                shoot(&format!("panel-{name}"), &s);
            }
        }
        let started = |view| {
            let mut s = scene(true, sample(0, 0, 0, 0, 0));
            let mut m = start::tests::menu(40, "");
            m.view = view;
            s.menu = Some(m);
            s
        };
        let (a, b) = (started(V::Home), started(V::All));
        let paint = |s: &Scene, g: &mut Gfx| {
            let l = layout(s, W);
            let mut m = Motion::new();
            m.width.snap(l.bar.w);
            draw(g, s, &l, &m);
        };
        crate::theme::film("motion-start", W, CANVAS_H, 5, |g| paint(&a, g), |g| paint(&b, g));
        // Opening, switching to another panel, closing and a new icon: pictures of a few of 60 frames.
        let mut s = scene(true, sample(0, 6, 3, 8, 0));
        let late = s.apps.pop().unwrap();
        let mut m = Motion::new();
        m.width.snap(layout(&s, W).bar.w);
        for (part, name) in [(0, "quick"), (1, "clock"), (2, ""), (3, "")] {
            if part == 3 {
                s.apps.push(late.clone());
            }
            let (before, sheet) = (s.sheet, s.module(name));
            s.sheet = sheet;
            let l = layout(&s, W);
            if let Some(i) = sheet {
                m.pop.home = l.middle(Item::Module(i));
                m.pop.fade.value = 0.0;
            }
            m.width.target = l.bar.w;
            m.follow(&s, &l);
            m.pop.aim(l.panel.map(|p| (p, MENU_RADIUS)), l.bar, s.style.radius());
            for frame in 1..=60 {
                m.step(1.0 / 60.0);
                if [2, 5, 9, 14, 60].contains(&frame) {
                    s.sheet = if m.pop.closing { before } else { sheet };
                    let l = layout(&s, W);
                    snapshot(&format!("frame-{part}-{frame:02}"), W, CANVAS_H, |g| draw(g, &s, &l, &m));
                    s.sheet = sheet;
                }
            }
            assert!(m.settled() && m.pop.on == sheet.is_some());
        }
    }
}
