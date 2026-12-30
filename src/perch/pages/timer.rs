//! Timer / Pomodoro; shows the remaining time on the closed perch.

use super::*;

pub struct Timer;

const PRESETS: [u32; 4] = [5 * 60, 15 * 60, 25 * 60, 45 * 60];
const CARD: Rect = Rect::new(LEFT, TOP_Y, INNER, 102.0);
const MINUS: Rect = Rect::new(CARD.x + 14.0, CARD.y + 30.0, 68.0, 36.0);
const PLUS: Rect = Rect::new(CARD.x + CARD.w - 82.0, CARD.y + 30.0, 68.0, 36.0);
const TOGGLE: Rect = Rect::new(LEFT, 204.0, INNER - 128.0, 40.0);
const RESET: Rect = Rect::new(LEFT + INNER - 120.0, 204.0, 120.0, 40.0);

impl Page for Timer {
    fn view(&self) -> View {
        View::Timer
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.timer.timer")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{E916}')
    }

    fn height(&self, _: &Scene) -> f32 {
        260.0
    }

    fn zones(&self, _: &Scene, z: &mut Vec<(Rect, Act)>) {
        z.push((MINUS, Act::TimerStep(-60)));
        z.push((PLUS, Act::TimerStep(60)));
        z.extend(PRESETS.iter().enumerate().map(|(i, s)| (preset(i), Act::TimerPreset(*s))));
        z.push((TOGGLE, Act::TimerToggle));
        z.push((RESET, Act::TimerReset));
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        draw_timer(g, s);
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        let tm = &mut app.scene.timer;
        match act {
            Act::TimerPreset(secs) => {
                tm.total = secs;
                tm.left = secs;
                tm.running = false;
            }
            Act::TimerStep(delta) => step_timer(tm, delta),
            Act::TimerToggle => {
                if tm.running {
                    tm.running = false;
                } else {
                    if tm.left == 0 {
                        tm.left = tm.total;
                    }
                    tm.running = true;
                }
            }
            Act::TimerReset => {
                tm.running = false;
                tm.left = tm.total;
            }
            _ => return false,
        }
        others::pass(app.hwnd, News::Timer(app.scene.timer));
        app.run_timer();
        true
    }
}

/// Once it has begun, what is left changes, also while it is paused; before that, the length.
pub fn step_timer(tm: &mut TimerState, delta: i32) {
    const MOST: i32 = 99 * 60;
    if tm.running || tm.left != tm.total {
        let next = tm.left as i32 + delta;
        // With less than that left there is nothing to take away.
        if next > 0 {
            tm.left = next.min(MOST) as u32;
            tm.total = tm.total.max(tm.left);
        }
    } else {
        tm.total = (tm.total as i32 + delta).clamp(60, MOST) as u32;
        tm.left = tm.total;
    }
}

/// `secs`: seconds since the last look. True if time is up.
pub fn tick_timer(tm: &mut TimerState, secs: u32) -> bool {
    if !tm.running {
        return false;
    }
    if tm.left > secs {
        tm.left -= secs;
        return false;
    }
    tm.running = false;
    tm.left = tm.total;
    true
}

fn preset(i: usize) -> Rect {
    let w = (INNER - 24.0) / 4.0;
    Rect::new(LEFT + i as f32 * (w + 8.0), 160.0, w, 36.0)
}

fn draw_timer(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    let tm = s.timer;
    plate::card(g, t, CARD, R_LARGE);

    for (r, act, label) in [(MINUS, Act::TimerStep(-60), "-1 dk"), (PLUS, Act::TimerStep(60), "+1 dk")] {
        let text = if label == "-1 dk" { i18n::t("perch.pages.timer.1_min") } else { i18n::t("perch.pages.timer.1_min_2") };
        plate::button(g, t, r, text, s.hover == Some(act));
    }

    let time_rect = Rect::new(CARD.x + 90.0, CARD.y + 10.0, CARD.w - 180.0, 68.0);
    g.text(&format_timer(tm.left), time_rect, Font::new(360, 600).align(Align::Center), if tm.running { s.accent() } else { t.ink });

    let progress = if tm.total > 0 { (1.0 - tm.left as f32 / tm.total as f32).clamp(0.0, 1.0) } else { 0.0 };
    let bar = Rect::new(CARD.x + 16.0, CARD.y + 84.0, CARD.w - 32.0, 5.0);
    g.fill(bar, 2.5, t.veil.a(0.12));
    if progress > 0.0 {
        g.fill(Rect::new(bar.x, bar.y, (bar.w * progress).max(5.0), bar.h), 2.5, s.accent());
    }

    for (i, secs) in PRESETS.iter().enumerate() {
        let r = preset(i);
        let picked = tm.total == *secs;
        let act = Act::TimerPreset(*secs);
        if picked {
            plate::chosen_of(g, t, "presets", r, R_MEDIUM);
        } else {
            card(g, t, r, R_MEDIUM);
        }
        plate::hover(g, t, r, R_MEDIUM, s.hover == Some(act));
        let label = i18n::tf("common.n_min", &[("n", &(secs / 60))]);
        g.text(&label, r, SMALL.align(Align::Center), t.ink);
    }

    g.fill(TOGGLE, R_LARGE, s.accent());
    plate::hover(g, t, TOGGLE, R_LARGE, s.hover == Some(Act::TimerToggle));
    g.text(
        if tm.running { i18n::t("perch.pages.timer.pause") } else { i18n::t("perch.pages.timer.start") },
        TOGGLE,
        STRONG.align(Align::Center),
        t.surface,
    );

    plate::card(g, t, RESET, R_LARGE);
    plate::hover(g, t, RESET, R_LARGE, s.hover == Some(Act::TimerReset));
    g.text(i18n::t("perch.pages.timer.reset"), RESET, BODY.align(Align::Center), t.ink);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn timer_formats_steps_and_completes_cleanly() {
        assert_eq!(format_timer(1500), "25:00");
        assert_eq!(format_timer(65), "01:05");
        let mut tm = TimerState { total: 60, left: 60, running: false };
        step_timer(&mut tm, -120);
        assert_eq!((tm.total, tm.left), (60, 60));
        step_timer(&mut tm, 60);
        assert_eq!((tm.total, tm.left), (120, 120));
        // Half a minute left does not become a whole one; paused, it goes on from where it was.
        for running in [true, false] {
            tm = TimerState { total: 1500, left: 30, running };
            step_timer(&mut tm, -60);
            assert_eq!((tm.total, tm.left), (1500, 30));
            tm.left = 754;
            step_timer(&mut tm, 60);
            assert_eq!((tm.total, tm.left), (1500, 814));
            step_timer(&mut tm, -60);
            assert_eq!((tm.total, tm.left), (1500, 754));
            tm.left = 1490;
            step_timer(&mut tm, 60);
            assert_eq!((tm.total, tm.left), (1550, 1550));
        }

        tm = TimerState { total: 120, left: 2, running: true };
        assert!(!tick_timer(&mut tm, 0) && !tick_timer(&mut tm, 1));
        assert_eq!((tm.left, tm.running), (1, true));
        assert!(tick_timer(&mut tm, 1));
        assert_eq!((tm.left, tm.running), (120, false));

        // Time passed while asleep counts too.
        tm.running = true;
        assert!(!tick_timer(&mut tm, 50));
        assert_eq!(tm.left, 70);
        assert!(tick_timer(&mut tm, 3600));
    }
}
