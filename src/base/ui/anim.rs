//! Spring animation that can change direction midway, and the beat it moves to.

use std::time::Instant;

#[derive(Clone, Copy, Debug)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    velocity: f32,
    stiffness: f32,
    damping: f32,
}

impl Spring {
    /// `response`: approximate duration of the motion (s). `ratio`: 1 = no bounce, <1 = slight overshoot.
    pub fn new(value: f32, response: f32, ratio: f32) -> Self {
        let omega = std::f32::consts::TAU / response;
        Self { value, target: value, velocity: 0.0, stiffness: omega * omega, damping: 2.0 * ratio * omega }
    }

    /// Same meaning as in `new`; the motion under way goes on at its speed.
    pub fn tune(&mut self, response: f32, ratio: f32) {
        *self = Self { value: self.value, target: self.target, velocity: self.velocity, ..Self::new(0.0, response, ratio) };
    }

    pub fn snap(&mut self, v: f32) {
        self.value = v;
        self.target = v;
        self.velocity = 0.0;
    }

    /// Advances in small fixed steps; a long frame delay does not blow up the spring.
    pub fn step(&mut self, dt: f32) {
        const H: f32 = 1.0 / 480.0;
        let mut left = dt.clamp(0.0, 0.1);
        while left > 0.0 {
            let h = left.min(H);
            let a = self.stiffness * (self.target - self.value) - self.damping * self.velocity;
            self.velocity += a * h;
            self.value += self.velocity * h;
            left -= h;
        }
        if self.settled() {
            self.snap(self.target);
        }
    }

    /// What is left is too small to see: under a sixth of a pixel for lengths, less for what goes from 0 to 1.
    pub fn settled(&self) -> bool {
        let small = (0.0004 * self.target.abs()).clamp(0.002, 0.15);
        (self.target - self.value).abs() < small && self.velocity.abs() < 25.0 * small
    }
}

/// Time between frames. The screen shows them evenly even when the program wakes a little early or late, so
/// small differences are smoothed out.
#[derive(Default)]
pub struct Beat {
    last: Option<Instant>,
    step: f32,
}

impl Beat {
    /// A motion begins now.
    pub fn start(&mut self) {
        *self = Self { last: Some(Instant::now()), step: 0.0 };
    }

    /// Seconds since the previous frame.
    pub fn tick(&mut self) -> f32 {
        let now = Instant::now();
        let raw = self.last.replace(now).map_or(0.0, |l| (now - l).as_secs_f32()).max(0.004);
        self.step = even(self.step, raw);
        self.step
    }
}

/// A real delay is not hidden: the motion catches up with it.
fn even(before: f32, raw: f32) -> f32 {
    if (raw - before).abs() < 0.5 * before { before + (raw - before) * 0.2 } else { raw }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaches_target_and_rests() {
        let mut s = Spring::new(0.0, 0.35, 0.8);
        s.target = 640.0;
        for _ in 0..120 {
            s.step(1.0 / 60.0);
        }
        assert_eq!(s.value, 640.0);
    }

    #[test]
    fn long_frame_stays_stable() {
        let mut s = Spring::new(0.0, 0.2, 1.0);
        s.target = 100.0;
        for _ in 0..50 {
            s.step(5.0);
            assert!(s.value.is_finite() && s.value > -20.0 && s.value < 120.0);
        }
    }

    #[test]
    fn wide_things_do_not_jump_at_the_end() {
        let mut s = Spring::new(180.0, 0.36, 0.82);
        s.target = 640.0;
        let mut last = 0.0;
        while !s.settled() {
            let before = s.value;
            s.step(1.0 / 144.0);
            last = (s.value - before).abs();
        }
        assert!(last < 0.25, "the last step was {last}");
    }

    #[test]
    fn uneven_waking_gives_even_steps() {
        let mut step = 1.0 / 144.0;
        for i in 0..100 {
            step = even(step, 1.0 / 144.0 + if i % 2 == 0 { 0.002 } else { -0.002 });
            assert!((step - 1.0 / 144.0).abs() < 0.0005);
        }
        assert_eq!(even(step, 0.05), 0.05);
    }

    #[test]
    fn turns_back_mid_way() {
        let mut s = Spring::new(0.0, 0.35, 0.8);
        s.target = 100.0;
        s.step(0.1);
        s.target = 0.0;
        for _ in 0..120 {
            s.step(1.0 / 60.0);
        }
        assert_eq!(s.value, 0.0);
    }
}
