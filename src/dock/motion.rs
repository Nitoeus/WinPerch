//! Dock motion: items sliding and growing, the panel body opening and closing.

use super::bar::*;
use crate::anim::Spring;
use crate::gfx::Rect;

/// Springs of the perch: size bounces slightly, position and visibility do not.
pub fn elastic(v: f32) -> Spring {
    Spring::new(v, 0.36, 0.82)
}

pub fn smooth(v: f32) -> Spring {
    Spring::new(v, 0.26, 1.0)
}

/// Body of the panel and the start menu. Comes out from behind its button, changes shape when moving from one
/// to another, returns to its button when closing.
#[derive(Clone, Copy)]
pub struct Pop {
    pub on: bool,
    pub closing: bool,
    /// Middle of the button that opened it.
    pub home: f32,
    pub x: Spring,
    pub w: Spring,
    pub h: Spring,
    pub bottom: Spring,
    pub radius: Spring,
    /// Visibility of the content.
    pub fade: Spring,
}

impl Pop {
    /// Small body behind the bar while closed: middle, width, height, bottom edge, corner. `round`: corner of
    /// the bar; under a button at the end, the body would show from behind it.
    fn seed(&self, bar: Rect, round: f32) -> [f32; 5] {
        const W: f32 = 60.0;
        let inside = round + W / 2.0;
        let middle = self.home.min(bar.x + bar.w - inside).max(bar.x + inside);
        [middle, W, 12.0, bar.y + 16.0, 6.0]
    }

    pub fn springs(&mut self) -> [&mut Spring; 6] {
        [&mut self.x, &mut self.w, &mut self.h, &mut self.bottom, &mut self.radius, &mut self.fade]
    }

    pub fn aim(&mut self, open: Option<(Rect, f32)>, bar: Rect, round: f32) {
        if open.is_none() && !self.on {
            return;
        }
        let seed = self.seed(bar, round);
        if !self.on {
            self.springs().into_iter().zip(seed).for_each(|(s, v)| s.snap(v));
            self.fade.snap(0.0);
            self.on = true;
        }
        self.closing = open.is_none();
        // Closing is quicker and does not bounce. Its middle and width move at one pace: a middle that is ahead
        // would throw the body out past its button.
        let pace = if self.closing { [(0.26, 1.0), (0.26, 1.0), (0.26, 1.0), (0.24, 1.0), (0.26, 1.0), (0.14, 1.0)] } else { [(0.30, 1.0), (0.38, 0.84), (0.38, 0.88), (0.30, 1.0), (0.30, 1.0), (0.28, 1.0)] };
        self.springs().into_iter().zip(pace).for_each(|(s, (seconds, ratio))| s.tune(seconds, ratio));
        let to = open.map_or(seed, |(r, radius)| [r.x + r.w / 2.0, r.w, r.h, r.y + r.h, radius]);
        self.springs().into_iter().zip(to).for_each(|(s, v)| s.target = v);
        self.fade.target = open.is_some() as u8 as f32;
    }

    pub fn body(&self) -> Rect {
        let (w, h) = (self.w.value.max(1.0), self.h.value.max(1.0));
        Rect::new(self.x.value - w / 2.0, self.bottom.value - h, w, h)
    }

    /// Everywhere the body will pass until it rests.
    pub fn reach(&self) -> Rect {
        let (mut p, first) = (*self, self.body());
        let (mut left, mut top, mut right, mut bottom) = (first.x, first.y, first.x + first.w, first.y + first.h);
        // Two seconds at most.
        for _ in 0..240 {
            p.springs().into_iter().for_each(|s| s.step(1.0 / 120.0));
            let b = p.body();
            (left, top, right, bottom) = (left.min(b.x), top.min(b.y), right.max(b.x + b.w), bottom.max(b.y + b.h));
            if p.springs().iter().all(|s| s.settled()) {
                break;
            }
        }
        Rect::new(left, top, right - left, bottom - top)
    }
}

/// Motion of an item on the bar.
pub struct Look {
    pub key: String,
    /// Its place in the layout and the distance to it.
    pub at: f32,
    pub dx: Spring,
    /// A new icon appears by growing.
    pub size: Spring,
    /// Background of the button under the cursor or whose panel is open.
    pub lit: Spring,
    /// Width of the open-app line.
    pub mark: Spring,
}

/// `size`, `lit`, `mark`: their values at rest.
pub fn rest(s: &Scene, item: Item) -> (f32, f32, f32) {
    let open = s.sheet.is_some_and(|i| s.button(i) == item);
    let mark = match item {
        Item::App(i) if s.apps[i].windows.contains(&s.front) => 16.0,
        Item::App(i) if !s.apps[i].windows.is_empty() => 6.0,
        _ => 0.0,
    };
    // Held down, an icon gives way a little; released, it springs back.
    let size = if s.pressed == Some(item) { 0.86 } else { 1.0 };
    (size, (open || s.hover == Some(item)) as u8 as f32, mark)
}

pub struct Motion {
    pub width: Spring,
    /// Strength of magnification: 1 while the cursor is on the bar.
    pub lens: Spring,
    /// Sliding off the bottom edge: 1 while hidden.
    pub tuck: Spring,
    pub pop: Pop,
    /// Items on the bar, in layout order.
    pub looks: Vec<Look>,
}

impl Motion {
    pub fn new() -> Self {
        let pop = Pop { on: false, closing: false, home: 0.0, x: Spring::new(0.0, 0.3, 1.0), w: elastic(0.0), h: Spring::new(0.0, 0.36, 0.86), bottom: Spring::new(0.0, 0.3, 1.0), radius: Spring::new(0.0, 0.3, 1.0), fade: smooth(0.0) };
        Self { width: elastic(0.0), lens: smooth(0.0), tuck: Spring::new(0.0, 0.3, 1.0), pop, looks: Vec::new() }
    }

    pub fn zoom(&self, s: &Scene, x: f32) -> f32 {
        let d = ((x - s.cursor) / CELL).abs() / 2.0;
        let near = if d < 1.0 { (d * std::f32::consts::FRAC_PI_2).cos() } else { 0.0 };
        1.0 + growth() * self.lens.value * near * near
    }

    pub fn springs(&mut self) -> impl Iterator<Item = &mut Spring> {
        let looks = self.looks.iter_mut().flat_map(|l| [&mut l.dx, &mut l.size, &mut l.lit, &mut l.mark]);
        [&mut self.width, &mut self.lens, &mut self.tuck].into_iter().chain(self.pop.springs()).chain(looks)
    }

    /// Targets the items' new place and state; moved ones slide, new ones appear.
    pub fn follow(&mut self, s: &Scene, l: &Layout) {
        let mut old = std::mem::take(&mut self.looks);
        let first = old.is_empty();
        for (r, item) in l.items.iter().filter(|(_, i)| !i.floats()) {
            let key = match item {
                Item::App(i) => s.apps[*i].target.clone(),
                Item::Module(i) => s.modules[*i].name().to_string(),
                other => format!("{other:?}"),
            };
            let (size, lit, mark) = rest(s, *item);
            let mut look = match old.iter().position(|o| o.key == key) {
                Some(i) => old.swap_remove(i),
                None => Look { key, at: r.x, dx: elastic(0.0), size: elastic(if first { size } else { 0.2 }), lit: smooth(if first { lit } else { 0.0 }), mark: elastic(if first { mark } else { 0.0 }) },
            };
            look.dx.value += look.at - r.x;
            look.at = r.x;
            (look.size.target, look.lit.target, look.mark.target) = (size, lit, mark);
            self.looks.push(look);
        }
    }

    pub fn step(&mut self, dt: f32) {
        self.springs().for_each(|s| s.step(dt));
        if self.pop.closing && self.pop.springs().iter().all(|s| s.settled()) {
            (self.pop.on, self.pop.closing) = (false, false);
        }
    }

    pub fn settled(&mut self) -> bool {
        !self.pop.closing && self.springs().all(|s| s.settled())
    }
}

#[cfg(test)]
mod tests {
    use super::super::modules::tests::facts;
    use super::*;
    use crate::apps::App;

    #[test]
    fn items_slide_from_where_they_were() {
        let app = |n: &str| App { name: n.into(), target: n.into(), pinned: true, ..App::default() };
        let mut s = Scene { apps: vec![app("a"), app("b")], ..Scene::new(Vec::new(), facts(true)) };
        let place = |s: &Scene| layout(s, 1920.0);
        let mut m = Motion::new();
        m.follow(&s, &place(&s));
        assert!(m.looks.iter().all(|k| k.size.settled() && k.dx.settled()), "no motion on first open");
        let seen = |m: &Motion, n: &str| m.looks.iter().find(|k| k.key == n).map(|k| k.at + k.dx.value).unwrap();
        let (a, b) = (seen(&m, "a"), seen(&m, "b"));
        s.apps.swap(0, 1);
        s.apps.push(app("c"));
        m.follow(&s, &place(&s));
        assert!((seen(&m, "a") - a).abs() < 0.01 && (seen(&m, "b") - b).abs() < 0.01);
        for _ in 0..120 {
            m.step(1.0 / 60.0);
        }
        assert!(m.looks.iter().all(|k| k.dx.value == 0.0 && k.size.value == 1.0));
        assert!(seen(&m, "b") < seen(&m, "a"));
    }

    #[test]
    fn a_pressed_icon_gives_way_and_springs_back() {
        let mut s = Scene::new(Vec::new(), facts(true));
        let l = layout(&s, 1920.0);
        let mut m = Motion::new();
        for (pressed, size) in [(None, 1.0), (Some(Item::Start), 0.86), (None, 1.0)] {
            s.pressed = pressed;
            m.follow(&s, &l);
            (0..120).for_each(|_| m.step(1.0 / 60.0));
            assert_eq!(m.looks[0].size.value, size);
        }
    }

    #[test]
    fn a_closed_panel_returns_behind_the_bar() {
        let mut p = Motion::new();
        p.pop.home = 500.0;
        let open = Rect::new(400.0, 100.0, 340.0, BAR_Y - GAP - 100.0);
        let bar = Rect::new(200.0, BAR_Y, 700.0, BAR_H);
        p.pop.aim(Some((open, RADIUS)), bar, RADIUS);
        assert!(p.pop.body().y > BAR_Y);
        (0..120).for_each(|_| p.step(1.0 / 60.0));
        assert!((p.pop.body().y - open.y).abs() < 0.01 && p.settled());
        p.pop.aim(None, bar, RADIUS);
        assert!(!p.settled());
        (0..120).for_each(|_| p.step(1.0 / 60.0));
        assert!(!p.pop.on && p.settled());
    }

    #[test]
    fn a_moving_body_stays_in_its_room_and_within_the_bars_ends() {
        let bar = Rect::new(200.0, BAR_Y, 700.0, BAR_H);
        let open = |x: f32| Rect::new(x, 60.0, 560.0, BAR_Y - GAP - 60.0);
        // Under the first button, the last one and one in the middle.
        for (home, x) in [(224.0, 270.0), (880.0, 320.0), (550.0, 270.0)] {
            let mut p = Motion::new();
            p.pop.home = home;
            for (to, frames) in [(Some((open(x), MENU_RADIUS)), 120), (None, 5), (Some((open(x), MENU_RADIUS)), 7), (None, 120)] {
                p.pop.aim(to, bar, RADIUS);
                let room = p.pop.reach();
                for _ in 0..frames {
                    p.step(1.0 / 60.0);
                    let b = p.pop.body();
                    assert!(b.x >= room.x - 0.5 && b.y >= room.y - 0.5 && b.x + b.w <= room.x + room.w + 0.5, "{home} {b:?} {room:?}");
                    assert!(b.x >= bar.x + RADIUS - 0.5 && b.x + b.w <= bar.x + bar.w - RADIUS + 0.5, "{home} {b:?}");
                }
            }
        }
    }
}
