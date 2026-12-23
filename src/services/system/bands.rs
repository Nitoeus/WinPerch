//! Turns sound into the heights of bars: how loud each pitch is, deep ones first.

use crate::options::{self, Opt};
use std::f32::consts::PI;

pub const BANDS: usize = 48;
/// Height of every bar, 0..1.
pub type Levels = [f32; BANDS];

/// Lowest and highest pitch shown.
const PITCH: (f32, f32) = (45.0, 15_000.0);
/// How far below the loudest pitch a bar reaches zero.
const RANGE_DB: f32 = 40.0;
/// Quieter than this counts as silence, so noise is not blown up to full height.
const FLOOR: f32 = 0.004;
/// How much of the way a bar rises in a sixtieth of a second, and how much it falls in a second: soft, normal, fast.
const PACE: [(f32, f32); 3] = [(0.25, 1.1), (0.6, 2.4), (0.95, 5.0)];
/// Seconds until the loudest moment is half forgotten.
const FORGET: f32 = 3.0;

pub struct Analyser {
    rate: f32,
    /// The latest sound, oldest first.
    sound: Vec<f32>,
    window: Vec<f32>,
    loudest: f32,
    levels: Levels,
}

impl Analyser {
    pub fn new(rate: u32) -> Self {
        // About 40 ms: long enough to tell deep pitches apart, short enough to keep up with the beat.
        let n = (rate as usize / 25).next_power_of_two();
        let window = (0..n).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / n as f32).cos()).collect();
        Self { rate: rate as f32, sound: vec![0.0; n], window, loudest: FLOOR, levels: [0.0; BANDS] }
    }

    /// Adds new sound; as much of the oldest is forgotten.
    pub fn hear(&mut self, new: &[f32]) {
        let n = self.sound.len();
        let new = &new[new.len().saturating_sub(n)..];
        self.sound.copy_within(new.len().., 0);
        self.sound[n - new.len()..].copy_from_slice(new);
    }

    /// `dt`: seconds since the last call.
    pub fn levels(&mut self, dt: f32) -> Levels {
        let n = self.sound.len();
        let mut re: Vec<f32> = self.sound.iter().zip(&self.window).map(|(s, w)| s * w).collect();
        let mut im = vec![0.0; n];
        transform(&mut re, &mut im);
        let size: Vec<f32> = (0..n / 2).map(|i| re[i].hypot(im[i]) * 4.0 / n as f32).collect();
        let edge = |i: usize| PITCH.0 * (PITCH.1 / PITCH.0).powf(i as f32 / BANDS as f32) * n as f32 / self.rate;
        let loud: [f32; BANDS] = std::array::from_fn(|i| {
            let (from, to) = (edge(i), edge(i + 1));
            // High pitches carry less energy but are heard as well.
            strongest(&size, from, to) * (from * self.rate / n as f32 / 1000.0).powf(0.35)
        });
        let most = loud.iter().copied().fold(0.0, f32::max);
        self.loudest = (self.loudest * 0.5f32.powf(dt / FORGET)).max(most).max(FLOOR);
        for (level, loud) in self.levels.iter_mut().zip(loud) {
            let to = (1.0 + 20.0 * (loud / self.loudest).max(1e-6).log10() / RANGE_DB).clamp(0.0, 1.0).powf(1.5);
            *level = follow(*level, to, dt);
        }
        self.levels
    }
}

/// A bar on its way to a new height after `dt` seconds, at the pace the user chose.
pub fn follow(level: f32, to: f32, dt: f32) -> f32 {
    let (rise, fall) = PACE[options::get(Opt::WavePace) as usize];
    if to > level { level + (to - level) * (1.0 - (1.0 - rise).powf(dt * 60.0)) } else { (level - fall * dt).max(to) }
}

/// The same sound in fewer bars: each shows the loudest of its part.
pub fn fewer<const N: usize>(levels: &Levels) -> [f32; N] {
    std::array::from_fn(|i| levels[i * BANDS / N..(i + 1) * BANDS / N].iter().copied().fold(0.0, f32::max))
}

/// The highest value between two places; a band narrower than the gap between values is read in between.
fn strongest(size: &[f32], from: f32, to: f32) -> f32 {
    let at = |x: f32| {
        let i = (x as usize).min(size.len() - 2);
        size[i] + (size[i + 1] - size[i]) * (x - i as f32).clamp(0.0, 1.0)
    };
    let inside = (from.ceil() as usize)..(to as usize + 1).min(size.len());
    inside.map(|i| size[i]).fold(at(from).max(at(to)), f32::max)
}

/// Fourier transform in place; the length is a power of two.
fn transform(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let half = len / 2;
        for k in 0..half {
            let (sin, cos) = (-2.0 * PI * k as f32 / len as f32).sin_cos();
            for a in (k..n).step_by(len) {
                let b = a + half;
                let (r, i) = (re[b] * cos - im[b] * sin, re[b] * sin + im[b] * cos);
                (re[b], im[b]) = (re[a] - r, im[a] - i);
                (re[a], im[a]) = (re[a] + r, im[a] + i);
            }
        }
        len *= 2;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, pitch: f32, loud: f32) -> Vec<f32> {
        (0..rate / 5).map(|i| (2.0 * PI * pitch * i as f32 / rate as f32).sin() * loud).collect()
    }

    fn settled(a: &mut Analyser, sound: &[f32]) -> Levels {
        a.hear(sound);
        (0..60).map(|_| a.levels(0.016)).last().unwrap()
    }

    fn highest(l: &Levels) -> usize {
        (0..BANDS).max_by(|a, b| l[*a].total_cmp(&l[*b])).unwrap()
    }

    #[test]
    fn fewer_bars_keep_the_loudest_of_their_part() {
        let mut l: Levels = [0.1; BANDS];
        (l[0], l[13], l[47]) = (0.9, 0.5, 0.3);
        assert_eq!(fewer::<4>(&l), [0.9, 0.5, 0.1, 0.3]);
    }

    #[test]
    fn a_tone_raises_the_bar_of_its_own_pitch() {
        for rate in [44_100, 48_000, 96_000, 192_000] {
            for pitch in [80.0f32, 440.0, 3_000.0, 10_000.0] {
                let mut a = Analyser::new(rate);
                let l = settled(&mut a, &tone(rate, pitch, 0.5));
                let own = ((pitch / PITCH.0).ln() / (PITCH.1 / PITCH.0).ln() * BANDS as f32) as usize;
                assert!(highest(&l).abs_diff(own) <= 2, "{rate} {pitch}: {} instead of {own}", highest(&l));
                assert!(l[highest(&l)] > 0.9 && l.iter().all(|v| (0.0..=1.0).contains(v)));
            }
        }
    }

    #[test]
    fn a_quiet_song_moves_as_much_but_silence_does_not() {
        let mut a = Analyser::new(48_000);
        assert!(settled(&mut a, &tone(48_000, 440.0, 0.05)).iter().any(|v| *v > 0.9));
        let mut a = Analyser::new(48_000);
        assert!(settled(&mut a, &tone(48_000, 440.0, 0.0001)).iter().all(|v| *v < 0.3));
        assert_eq!(settled(&mut a, &[0.0; 48_000]), [0.0; BANDS]);
    }

    #[test]
    fn bars_fall_little_by_little() {
        let mut a = Analyser::new(48_000);
        let i = highest(&settled(&mut a, &tone(48_000, 440.0, 0.5)));
        a.hear(&[0.0; 9_600]);
        let falling: Vec<f32> = (0..40).map(|_| a.levels(0.016)[i]).collect();
        assert!(falling[0] > 0.9 && falling.windows(2).all(|p| p[1] <= p[0]) && falling[39] == 0.0);
    }
}
