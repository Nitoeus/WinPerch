//! System status: CPU, memory and uptime. Updated only while the page is open.

use super::*;
use crate::stats::{self, Cmd};

pub struct Stats;

const CARD_W: f32 = (INNER - 12.0) / 2.0;
const CPU_CARD: Rect = Rect::new(LEFT, TOP_Y, CARD_W, 138.0);
const RAM_CARD: Rect = Rect::new(LEFT + CARD_W + 12.0, TOP_Y, CARD_W, 138.0);
const FOOT_CARD: Rect = Rect::new(LEFT, 198.0, INNER, 42.0);
const TASKMGR: Rect = Rect::new(LEFT + INNER - 134.0, 205.0, 126.0, 28.0);

impl Page for Stats {
    fn view(&self) -> View {
        View::Stats
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.stats.system")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{E9D9}')
    }

    fn height(&self, _: &Scene) -> f32 {
        256.0
    }

    fn zones(&self, _: &Scene, z: &mut Vec<(Rect, Act)>) {
        z.push((TASKMGR, Act::Open("taskmgr.exe")));
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        draw_stats(g, s);
    }

    fn opened(&self, app: &mut App) {
        others::watch(app.hwnd, others::STATS, true);
        let _ = app.stats_tx.send(Cmd::Watch(true));
    }

    fn closed(&self, app: &mut App) {
        if others::watch(app.hwnd, others::STATS, false) {
            let _ = app.stats_tx.send(Cmd::Watch(false));
        }
    }
}

fn draw_stats(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    let st = &s.stats;

    card(g, t, CPU_CARD, R_LARGE);
    g.icon('\u{E950}', Rect::new(CPU_CARD.x + 12.0, CPU_CARD.y + 10.0, 22.0, 22.0), 140, s.accent());
    g.text(i18n::t("perch.pages.stats.cpu"), Rect::new(CPU_CARD.x + 40.0, CPU_CARD.y + 10.0, 100.0, 22.0), STRONG, t.ink);
    if st.cores > 0 {
        g.text(&i18n::tf("perch.pages.stats.n_cores", &[("n", &st.cores)]), Rect::new(CPU_CARD.x + 14.0, CPU_CARD.y + 12.0, CPU_CARD.w - 28.0, 18.0), TINY.align(Align::Right), t.dim);
    }
    g.text(&percent(st.cpu), Rect::new(CPU_CARD.x + 14.0, CPU_CARD.y + 36.0, CPU_CARD.w - 28.0, 38.0), Font::new(250, 600), t.ink);

    let graph = Rect::new(CPU_CARD.x + 14.0, CPU_CARD.y + 82.0, CPU_CARD.w - 28.0, 42.0);
    g.fill(Rect::new(graph.x, graph.y + graph.h - 2.0, graph.w, 2.0), 1.0, t.veil.a(0.10));
    let slots = 24usize;
    let gap = 2.0;
    let bar_w = (graph.w - gap * (slots - 1) as f32) / slots as f32;
    let start = slots.saturating_sub(st.history.len());
    for i in 0..slots {
        let v = i.checked_sub(start).and_then(|idx| st.history.get(idx)).copied().unwrap_or(0.0);
        let h = (v * (graph.h - 4.0)).max(3.0);
        let x = graph.x + i as f32 * (bar_w + gap);
        let col = if i < start { t.veil.a(0.10) } else { s.accent() };
        g.fill(Rect::new(x, graph.y + graph.h - h, bar_w, h), 1.5, col);
    }

    card(g, t, RAM_CARD, R_LARGE);
    g.icon('\u{E964}', Rect::new(RAM_CARD.x + 12.0, RAM_CARD.y + 10.0, 22.0, 22.0), 140, s.accent());
    g.text(i18n::t("perch.pages.stats.memory"), Rect::new(RAM_CARD.x + 40.0, RAM_CARD.y + 10.0, 90.0, 22.0), STRONG, t.ink);
    let ram_detail = if st.ram_total_gb > 0.0 {
        format!("{:.1} / {:.0} GB", st.ram_used_gb, st.ram_total_gb)
    } else {
        "—".into()
    };
    g.text(&ram_detail, Rect::new(RAM_CARD.x + 14.0, RAM_CARD.y + 12.0, RAM_CARD.w - 28.0, 18.0), TINY.align(Align::Right), t.dim);
    g.text(&percent(st.ram_pct), Rect::new(RAM_CARD.x + 14.0, RAM_CARD.y + 36.0, RAM_CARD.w - 28.0, 38.0), Font::new(250, 600), t.ink);

    let bar = Rect::new(RAM_CARD.x + 14.0, RAM_CARD.y + 104.0, RAM_CARD.w - 28.0, 10.0);
    g.fill(bar, 5.0, t.veil.a(0.14));
    if st.ram_pct > 0.0 {
        g.fill(Rect::new(bar.x, bar.y, (bar.w * st.ram_pct.clamp(0.0, 1.0)).max(10.0), bar.h), 5.0, s.accent());
    }

    card(g, t, FOOT_CARD, R_LARGE);
    g.icon('\u{E917}', Rect::new(FOOT_CARD.x + 12.0, FOOT_CARD.y, 20.0, FOOT_CARD.h), 140, t.dim);
    let up = if st.uptime_secs > 0 { stats::format_uptime(st.uptime_secs) } else { i18n::t("perch.pages.stats.measuring").into() };
    g.text(&format!("{} · {up}", i18n::t("perch.pages.stats.uptime")), Rect::new(FOOT_CARD.x + 38.0, FOOT_CARD.y, FOOT_CARD.w - 200.0, FOOT_CARD.h), SMALL, t.ink);

    plate::button(g, t, TASKMGR, i18n::t("perch.pages.stats.task_manager"), s.hover == Some(Act::Open("taskmgr.exe")));
}
