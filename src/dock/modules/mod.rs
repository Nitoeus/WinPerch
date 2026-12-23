//! Dock features. Each lives in its own file and knows its own button, panel, data and clicks. The dock only
//! knows `Module`.
//!
//! To add one: a file implementing `Module` and a line in `all`. To remove one: delete that line.

mod background;
pub mod battery;
mod bell;
mod clock;
pub mod desktop;
mod desktops;
pub mod folder;
mod mic;
mod network;
pub mod quick;
mod sound;
mod tools;
mod update;

use super::sides::Wires;
use crate::measure::*;
use crate::plate;
use crate::apps::App;
use crate::badges::Counts;
use crate::gfx::{Align, Color, Font, Gfx, Rect};
use crate::input::Input;
use crate::net::Net;
use crate::service::News;
use crate::sys;
use crate::theme::Theme;

/// All features, in dock order.
pub fn all(w: &Wires, side: bool) -> Vec<Box<dyn Module>> {
    let mut all: Vec<Box<dyn Module>> = vec![
        Box::new(background::Background::default()),
        Box::new(desktops::Desktops::new(w)),
        Box::new(tools::Tools::default()),
        Box::new(quick::Quick::new(w)),
        Box::new(network::Network::new(w)),
        Box::new(sound::Sound::new(w)),
        Box::new(battery::Battery),
        Box::new(update::Update::default()),
        Box::new(clock::Clock::default()),
        Box::new(bell::Bell::new(w)),
        Box::new(folder::Folder),
        Box::new(desktop::Desktop),
    ];
    all.retain(|m| !side || !m.main_only());
    all
}

/// A clicked part of a panel: its kind and index. Only its own feature knows what it means.
pub type Hit = (u8, usize);

/// Facts several features look at.
pub struct Facts {
    pub dark: bool,
    /// Volume level and mute.
    pub sound: (f32, bool),
    /// If there is a microphone: is it muted?
    pub mic: Option<bool>,
    pub net: Net,
    pub battery: Option<sys::Battery>,
    pub counts: Counts,
    /// Folder whose panel is open.
    pub folder: Option<App>,
    /// New name being typed for the folder.
    pub naming: Option<Input>,
}

/// What the dock does when the panel is pressed.
pub enum After {
    Stay,
    Close,
    /// Closes the panel and opens a file, settings page or app.
    Open(String),
    /// Closes the panel and brings the app with this id to the front; launches it if not running.
    Show(String),
    /// Closes the panel and acts as if this app on the dock was pressed.
    App(String),
    /// Context menu of this app.
    Menu(String),
    /// The open folder's name will be typed.
    Rename,
}

pub trait Module {
    fn name(&self) -> &'static str;

    /// Only on the main screen's dock.
    fn main_only(&self) -> bool {
        false
    }

    /// Width of the button; None if not needed right now.
    fn width(&self, _: &Facts) -> Option<f32> {
        Some(BUTTON)
    }

    /// Size of the background shown under the cursor.
    fn plate(&self) -> f32 {
        super::plate_size()
    }

    fn button(&self, g: &mut Gfx, t: &Theme, r: Rect, f: &Facts, open: bool);

    fn label(&self, f: &Facts) -> String;

    /// The button was pressed: owner of the panel to open, or None.
    fn click(&self) -> Option<&'static str> {
        Some(self.name())
    }

    /// False if right click has nothing of its own to do.
    fn right_click(&self) -> bool {
        false
    }

    fn news(&mut self, _: &News) {}

    /// Starts or stops the service the panel needs.
    fn serve(&self, _on: bool) {}

    fn opened(&mut self) {}

    /// The panel closed and faded.
    fn closed(&mut self) {}

    fn size(&self, _: &Facts) -> (f32, f32) {
        (0.0, 0.0)
    }

    /// Clickable places in `p`; the topmost first.
    fn parts(&self, _: &Facts, _p: Rect) -> Vec<(Rect, Hit)> {
        Vec::new()
    }

    fn draw(&self, _: &mut Gfx, _: &Theme, _: &Facts, _p: Rect, _: &[(Rect, Hit)], _hover: Option<Hit>) {}

    fn tip(&self, _: Hit) -> Option<String> {
        None
    }

    fn press(&mut self, _: Hit, _right: bool, _: &Facts) -> After {
        After::Stay
    }

    /// Is it a slider that works as soon as it is pressed?
    fn slides(&self, _: Hit) -> bool {
        false
    }

    /// `v`: 0..1
    fn slide(&mut self, _: Hit, _v: f32, _: &mut Facts) {}

    fn released(&self) {}

    /// Wheel: `by` rows down. False if it has nothing to do; then the volume changes.
    fn scroll(&mut self, _by: i64, _hover: Option<Hit>, _: &Facts) -> bool {
        false
    }
}

const BUTTON: f32 = 30.0;

/// Shared panel sizes.
const W: f32 = 340.0;
const PAD: f32 = 14.0;
const INNER: f32 = W - 2.0 * PAD;
/// Title of the panel.
const HEAD: f32 = 34.0;
/// Name of a group.
const CAPTION_H: f32 = 22.0;
/// Buttons at the bottom, with the space above them.
const FOOT: f32 = FOOT_H + 10.0;
const FOOT_H: f32 = 30.0;

/// Panel position. `middle`: middle of its button, `bottom`: its bottom edge.
pub fn place((w, h): (f32, f32), middle: f32, bottom: f32, screen: f32) -> Rect {
    let h = h.round();
    Rect::new((middle - w / 2.0).round().clamp(8.0, (screen - w - 8.0).max(8.0)), bottom - h, w, h)
}

/// Button `i` of `n` side by side at the bottom.
fn foot(p: Rect, i: usize, n: usize) -> Rect {
    const GAP: f32 = 8.0;
    let w = (p.w - 2.0 * PAD + GAP) / n as f32;
    Rect::new(p.x + PAD + i as f32 * w, p.y + p.h - PAD - FOOT_H, w - GAP, FOOT_H)
}

/// Name of the panel, at its top.
fn head(g: &mut Gfx, t: &Theme, p: Rect, name: &str) {
    g.text(name, Rect::new(p.x + PAD, p.y + PAD, p.w - 2.0 * PAD, 24.0), TITLE, t.ink);
}

/// Lights up under the mouse.
fn lit(g: &mut Gfx, t: &Theme, r: Rect, radius: f32, over: bool) {
    plate::hover(g, t, r, radius, over);
}

fn slider(g: &mut Gfx, t: &Theme, r: Rect, v: f32) {
    plate::slider(g, t, r, v, t.accent());
}

/// Scrolling list: how many rows, how many visible, which is first visible.
#[derive(Clone, Copy)]
struct List {
    all: usize,
    shown: usize,
    top: usize,
}

impl List {
    fn new(all: usize, most: usize, top: usize) -> Self {
        let shown = all.min(most);
        Self { all, shown, top: top.min(all - shown) }
    }

    fn rows(self) -> impl Iterator<Item = (usize, usize)> {
        (self.top..self.top + self.shown).enumerate()
    }

    /// New first row; None if there is no room to scroll.
    fn scroll(self, by: i64) -> Option<usize> {
        (self.all > self.shown).then(|| self.top.saturating_add_signed(by as isize).min(self.all - self.shown))
    }

    /// `rows`: area taken by the rows, the line stands to their right.
    fn mark(self, g: &mut Gfx, t: &Theme, p: Rect, y: f32, h: f32) {
        if self.all > self.shown {
            let k = h / self.all as f32;
            g.fill(Rect::new(p.x + p.w - 7.0, y + k * self.top as f32, 3.0, k * self.shown as f32), 1.5, t.veil.a(0.25));
        }
    }
}

pub const RED: Color = Color::hex(0xB94A54);

/// Number on a red background; stays inside `cell`.
pub fn red_label(g: &mut Gfx, n: &str, cell: Rect, x: f32, y: f32) {
    const FONT: Font = Font::new(90, 700).align(Align::Center);
    let w = (g.width(n, FONT) + 7.0).max(14.0);
    let b = Rect::new(x.min(cell.x + cell.w - w), y.max(cell.y + 1.0), w, 14.0);
    g.fill(b, 7.0, RED);
    g.text(n, b, FONT, Color::hex(0xFFFFFF));
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::mixer::{Channel, Device, Mixer};
    use crate::{notes, tray, wifi};

    /// The canvas takes a panel at most as tall as the start menu.
    pub const MOST: f32 = crate::dock::start::HEIGHT;

    pub fn facts(dark: bool) -> Facts {
        Facts { dark, sound: (0.62, false), mic: Some(false), net: Net::Wired, battery: Some(sys::Battery { percent: 84, plugged: false }), counts: [("0", 3), ("2", 12), ("5", 250), (crate::badges::BELL, 4)].map(|(a, n)| (a.to_string(), n)).into(), folder: None, naming: None }
    }

    /// Features no service listens to, with sample data.
    pub fn sample(icons: usize, apps: usize, devices: usize, notes: usize, networks: usize) -> Vec<Box<dyn Module>> {
        let outs = ["Hoparlör (Realtek(R) Audio)", "Kulaklık (Arctis Nova 7 Wireless)", "LG ULTRAGEAR (NVIDIA High Definition Audio)"];
        let names = ["Brave", "Discord", "Euro Truck Simulator 2", "Spotify"];
        let says = [("Discord", "Ayşe", "Akşam oyuna geliyor musun?"), ("Posta", "Fatura hazır", "Aralık faturanız ekte, son ödeme 28 Aralık."), ("Takvim", "Toplantı 15 dakika sonra", ""), ("Steam", "İndirme bitti", "Euro Truck Simulator 2 oynamaya hazır")];
        let icon = |i: usize| crate::search::shell_icon(["C:\\Windows\\regedit.exe", "C:\\Windows\\notepad.exe", "C:\\Windows\\explorer.exe"][i % 3]);
        let ssids = ["Ev", "Ev 5 GHz", "Komşu", "Kafe Misafir", "TP-Link_4F2A", "iPhone", "Ofis"];
        let news = [
            News::Tray((0..icons).map(|i| tray::tests::icon(names[i % 4], icon(i))).collect()),
            News::Mixer(Mixer {
                devices: (0..devices).map(|i| Device { id: i.to_string(), name: outs[i % 3].into(), on: i + 1 == devices }).collect(),
                apps: (0..apps).map(|i| Channel { key: i.to_string(), name: names[i % 4].into(), icon: icon(i), level: 1.0 - i as f32 * 0.03, muted: i == 1 }).collect(),
            }),
            News::Radios { wifi: (networks > 0).then_some(true), bluetooth: Some(false) },
            News::Wifi(wifi::State { name: Some("Ev".into()), denied: false, all: (0..networks).map(|i| wifi::tests::network(ssids[i % 7], 95u32.saturating_sub(i as u32 * 14), i == 0, i < 2)).collect() }),
            News::Notes(notes::State {
                denied: false,
                ready: true,
                all: (0..notes).map(|i| notes::Note { id: i as u32, app: String::new(), name: says[i % 4].0.into(), icon: icon(i), title: says[i % 4].1.into(), text: says[i % 4].2.into(), at: sys::now() - 40 - 4000 * i as i64 }).collect(),
            }),
        ];
        let mut news = Vec::from(news);
        if devices > 0 {
            news.push(News::Desktops(crate::desks::State { names: (0..devices).map(|i| if i == 1 { "Oyun".into() } else { String::new() }).collect(), now: devices / 2 }));
        }
        let mut all = all(&Wires::unheard(), false);
        for m in &mut all {
            m.opened();
            news.iter().for_each(|n| m.news(n));
        }
        all
    }

    #[test]
    fn every_panel_fits_and_its_buttons_stay_inside() {
        let f = facts(true);
        for (icons, apps, devices, notes, networks) in [(0, 0, 0, 0, 0), (1, 1, 1, 1, 1), (99, 30, 12, 60, 40), (7, 3, 5, 5, 6)] {
            for mut m in sample(icons, apps, devices, notes, networks) {
                for (middle, down) in [(10.0, 0), (600.0, 99), (1270.0, 2)] {
                    m.scroll(down, None, &f);
                    let p = place(m.size(&f), middle, 460.0, 1280.0);
                    assert!(p.h <= MOST && p.x >= 8.0 && p.x + p.w <= 1272.0, "{} {}", m.name(), p.h);
                    let parts = m.parts(&f, p);
                    for (i, (r, hit)) in parts.iter().enumerate() {
                        assert!(r.x >= p.x && r.x + r.w <= p.x + p.w && r.y >= p.y && r.y + r.h <= p.y + p.h, "{} {hit:?}", m.name());
                        let over = |q: &Rect| r.x + 0.5 < q.x + q.w && q.x + 0.5 < r.x + r.w && r.y + 0.5 < q.y + q.h && q.y + 0.5 < r.y + r.h;
                        assert!(m.name() == bell::NAME_OF && hit.0 == bell::DROP || parts[i + 1..].iter().all(|q| !over(&q.0)), "{} {hit:?}", m.name());
                    }
                }
            }
        }
    }

    /// When a feature is removed from the list, the rest keep working.
    #[test]
    fn every_module_stands_on_its_own() {
        let all = sample(3, 3, 3, 3, 3);
        let mut names: Vec<_> = all.iter().map(|m| m.name()).collect();
        assert!(all.iter().filter_map(|m| m.click()).all(|n| names.contains(&n)));
        names.sort();
        names.dedup();
        assert_eq!(names.len(), all.len());
        assert!(super::all(&Wires::unheard(), true).len() < all.len());
    }

    #[test]
    fn lists_stop_at_both_ends() {
        assert_eq!(List::new(5, 6, 3).scroll(1), None);
        assert_eq!((List::new(10, 4, 99).top, List::new(10, 4, 0).scroll(-1), List::new(10, 4, 5).scroll(9)), (6, Some(0), Some(6)));
    }
}
