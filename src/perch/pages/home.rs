//! Playing music or video.

use super::*;
use crate::media;

pub struct Home;

impl Page for Home {
    fn view(&self) -> View {
        View::Home
    }

    fn name(&self) -> &'static str {
        i18n::t("perch.pages.home.music")
    }

    fn icon(&self) -> Option<char> {
        Some('\u{EC4F}')
    }

    fn height(&self, _: &Scene) -> f32 {
        208.0
    }

    fn zones(&self, s: &Scene, z: &mut Vec<(Rect, Act)>) {
        if let Some(m) = &s.media {
            z.extend([(PLAY, Act::Play), (BACK, Act::Previous), (NEXT, Act::Next)]);
            if m.can_seek && m.duration > 0.0 {
                z.push((seek(m), Act::Seek));
            }
            if s.volume.is_some() {
                z.push((SPEAKER, Act::Mute));
                z.push((grip(MUSIC_VOLUME), Act::Volume));
            }
        }
    }

    fn draw(&self, g: &mut Gfx, s: &Scene) {
        player(g, s);
    }

    fn ground(&self, g: &mut Gfx, s: &Scene) {
        haze(g, s);
    }

    fn volume_bar(&self) -> Option<Rect> {
        Some(MUSIC_VOLUME)
    }

    fn press(&self, app: &mut App, act: Act) -> bool {
        let cmd = match act {
            Act::Play => media::Cmd::Toggle,
            Act::Next => media::Cmd::Next,
            Act::Previous => media::Cmd::Previous,
            _ => return false,
        };
        let _ = app.media_tx.send(cmd);
        true
    }

    fn drag(&self, app: &mut App, act: Act, x: f32) {
        if let (Act::Seek, Some(m)) = (act, &mut app.scene.media) {
            m.assume_position(part(seek(m), x) as f64 * m.duration);
        }
    }

    fn dropped(&self, app: &mut App, act: Act) {
        if let (Act::Seek, Some(m)) = (act, &app.scene.media) {
            let _ = app.media_tx.send(media::Cmd::Seek(m.position()));
        }
    }
}

const COVER: Rect = Rect::new(LEFT, TOP_Y, 108.0, 108.0);
/// Name of the song, over the whole width beside the cover.
const TEXT: Rect = Rect::new(COVER.x + COVER.w + 20.0, TOP_Y + 3.0, INNER - COVER.w - 20.0, 26.0);
/// The row of buttons, with the volume at its end.
const PLAY: Rect = Rect::new(TEXT.x + 40.0, TOP_Y + 63.0, 44.0, 44.0);
const BACK: Rect = Rect::new(PLAY.x - 51.0, PLAY.y + 2.0, 40.0, 40.0);
const NEXT: Rect = Rect::new(PLAY.x + PLAY.w + 11.0, PLAY.y + 2.0, 40.0, 40.0);
const MUSIC_VOLUME: Rect = Rect::new(LEFT + INNER - 137.0, PLAY.y + 12.0, 130.0, 20.0);
const SPEAKER: Rect = Rect::new(MUSIC_VOLUME.x - 41.0, PLAY.y + 7.0, 30.0, 30.0);
/// The played time, the wave and the time left stand in one row.
const TIMES: Rect = Rect::new(LEFT, 172.0, INNER, 20.0);

/// Where the wave stands between the times, which take as much room as the longest of them needs.
fn seek(m: &media::Media) -> Rect {
    let side = match m.duration {
        ..=0.0 => 0.0,
        ..600.0 => 36.0,
        ..3600.0 => 46.0,
        _ => 64.0,
    };
    Rect::new(TIMES.x + side, TIMES.y, TIMES.w - 2.0 * side, TIMES.h)
}

/// How much of the cover's colours is laid behind the page.
const HAZE: f32 = 0.6;

/// The background at its farthest from the theme's own: text on the page has to be readable on it.
pub fn hazy_ground(t: &Theme) -> Color {
    use crate::image::{HAZE_DARK, HAZE_LIGHT};
    let (to, most) = if t.light { (Color::hex(0x000000), HAZE_LIGHT) } else { (Color::hex(0xFFFFFF), HAZE_DARK) };
    let farthest = Color::hex(if t.light { 0xFFFFFF } else { 0x000000 }).mix(to, most);
    t.ground().mix(farthest, HAZE)
}


/// Colours of the cover, spread behind the page.
fn haze(g: &mut Gfx, s: &Scene) {
    let Some(all) = s.media.as_ref().and_then(|m| m.haze.as_ref()) else { return };
    // Square, so only its middle band shows; starts softly below the edge of the screen.
    let page = hot(s);
    g.push_soft(page, 46.0, 0.0);
    let whole = g.alpha;
    g.alpha = whole * HAZE;
    g.image(&all[s.theme().light as usize], Rect::new(page.x, page.y + (page.h - page.w) / 2.0, page.w, page.w), 0.0);
    g.alpha = whole;
    g.pop_clip();
}

fn player(g: &mut Gfx, s: &Scene) {
    let t = &s.theme();
    let Some(m) = &s.media else {
        let line = |y: f32| Rect::new(LEFT, y, INNER, 22.0);
        g.icon('\u{EC4F}', Rect::new(LEFT, 76.0, INNER, 36.0), 300, t.dim);
        g.text(i18n::t("perch.pages.home.nothing_is_playing"), line(122.0), STRONG.align(Align::Center), t.ink);
        return g.text(i18n::t("perch.pages.home.music_and_video_will"), line(144.0), SMALL.align(Align::Center), t.dim);
    };
    let accent = s.accent();
    cover(g, t, m, COVER, 18.0);
    g.text(&m.title, TEXT, Font::new(190, 700), t.ink);
    g.text(&m.artist, Rect { y: TEXT.y + 27.0, h: 22.0, ..TEXT }, Font::new(145, 400), accent);
    // The play button stands out: it is the one that is looked for.
    let over = s.hover == Some(Act::Play);
    let round = plate::grown(PLAY, over);
    g.fill(round, round.w / 2.0, t.ink);
    g.icon(if m.playing { '\u{F8AE}' } else { '\u{F5B0}' }, PLAY, 190, t.surface);
    for (r, icon, act) in [(BACK, '\u{F8AC}', Act::Previous), (NEXT, '\u{F8AD}', Act::Next)] {
        plate::hover(g, t, r, r.w / 2.0, s.hover == Some(act));
        g.icon(icon, r, 180, t.ink);
    }
    if let Some((level, muted)) = s.volume {
        plate::hover(g, t, SPEAKER, R_SMALL, s.hover == Some(Act::Mute));
        g.icon(speaker_icon(level, muted), SPEAKER, 160, t.dim);
        slider(g, s, MUSIC_VOLUME, if muted { 0.0 } else { level });
    }
    // Played part is a wave, the cursor a vertical bar, the rest a flat line.
    let line = seek(m);
    let mid = line.y + line.h / 2.0;
    let at = line.x + line.w * m.progress();
    g.fill(Rect::new(at + 5.0, mid - 1.5, line.x + line.w - at - 5.0, 3.0), 1.5, t.veil.a(0.2));
    g.wave(line.x + 1.0, at - 4.0, mid, if m.playing { 3.2 } else { 0.0 }, 3.0, accent);
    g.fill(Rect::new(at - 1.8, mid - 8.5, 3.6, 17.0), 1.8, t.ink);
    if m.duration > 0.0 {
        g.text(&minutes(m.position()), TIMES, TINY, t.dim);
        g.text(&format!("-{}", minutes(m.duration - m.position())), TIMES, TINY.align(Align::Right), t.dim);
    }
}

fn minutes(sec: f64) -> String {
    let t = sec.max(0.0) as u64;
    if t >= 3600 { format!("{}:{:02}:{:02}", t / 3600, t / 60 % 60, t % 60) } else { format!("{}:{:02}", t / 60, t % 60) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::size;

    /// Whatever the cover: a white one in the dark theme, a black one in the light theme.
    #[test]
    fn text_stays_readable_on_the_cover_colours() {
        for (ground, dark) in (0..size::GROUND_COUNT).flat_map(|i| [(i, true), (i, false)]) {
            size::wear(ground, 0);
            let t = crate::theme::theme(dark);
            let back = hazy_ground(&t);
            let dim = back.mix(t.dim, t.dim.3);
            assert!(t.ink.contrast(back) >= 4.5 && dim.contrast(back) >= 4.5, "{ground} {dark} {:.2} {:.2}", t.ink.contrast(back), dim.contrast(back));
        }
        // Whatever background people pick themselves.
        for own in [0x000000, 0xFFFFFF, 0x0000FF, 0x00FF00, 0xFF0000, 0xFFFF00, 0x00FFFF, 0xFF00FF, 0x808080] {
            size::wear(size::OWN_GROUND, 0);
            size::Dye::Ground.pick(own);
            for dark in [true, false] {
                let t = crate::theme::theme(dark);
                let back = hazy_ground(&t);
                assert!(t.ink.contrast(back) >= 4.5 && back.mix(t.dim, t.dim.3).contrast(back) >= 4.5, "{own:06X} {dark}");
            }
        }
        size::wear(0, 0);
    }
}
