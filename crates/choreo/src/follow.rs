//! A value that chases a target, and can be told a new target mid-flight.
//!
//! The destination may change at any moment. Retargeting never jumps.

use crate::ease::Ease;

/// How a follower moves towards its target.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mode {
    /// A fixed curve over a fixed time.
    Tween {
        /// How long the move takes, in seconds.
        secs: f64,
        /// The curve of the move.
        ease: Ease,
    },
    /// The damped spring, over a fixed time.
    Spring {
        /// How long the move takes, in seconds.
        secs: f64,
        /// The damping ratio; below one it overshoots.
        zeta: f32,
    },
}

impl Mode {
    /// The curve of this mode at `u`, the fraction of the move done.
    fn curve(self, u: f32) -> f32 {
        match self {
            Mode::Tween { ease, .. } => ease.eval(u),
            Mode::Spring { zeta, .. } => Ease::Spring { zeta }.eval(u),
        }
    }

    /// How long the move takes.
    pub fn secs(self) -> f64 {
        match self {
            Mode::Tween { secs, .. } => secs,
            Mode::Spring { secs, .. } => secs,
        }
    }
}

/// A value, or a set of them, that chases a target.
///
/// Asking for a new target restarts the curve from where the value is now.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Follow<const N: usize> {
    value: [f32; N],
    from: [f32; N],
    target: [f32; N],
    mode: Mode,
    started: f64,
}

impl<const N: usize> Follow<N> {
    /// A follower already at `value`, with `target` where it is going.
    pub fn new(value: [f32; N], target: [f32; N], mode: Mode) -> Self {
        Follow {
            value,
            from: value,
            target,
            mode,
            started: 0.0,
        }
    }

    /// A follower at `value`, heading for `target`, the move beginning now.
    pub fn starting(value: [f32; N], target: [f32; N], mode: Mode, now: f64) -> Self {
        Follow {
            value,
            from: value,
            target,
            mode,
            started: now,
        }
    }

    /// The value now, as last sampled.
    pub fn value(&self) -> [f32; N] {
        self.value
    }

    /// Where the follower is going.
    pub fn target(&self) -> [f32; N] {
        self.target
    }

    /// How the follower moves.
    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Changes how the follower moves, keeping where it is.
    pub fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
    }

    /// Whether the follower has arrived.
    pub fn settled(&self, now: f64) -> bool {
        self.secs_since(now) >= self.mode.secs()
    }

    /// Sends the follower to a new target.
    ///
    /// The move continues from the value it has now, so nothing jumps.
    pub fn retarget(&mut self, target: [f32; N], now: f64) {
        self.from = self.value;
        self.target = target;
        self.started = now;
    }

    /// Puts the follower at `target` at once, with no move.
    pub fn snap(&mut self, target: [f32; N], now: f64) {
        self.value = target;
        self.from = target;
        self.target = target;
        self.started = now;
    }

    /// The value at `now`, and whether it is still moving.
    pub fn sample(&mut self, now: f64) -> ([f32; N], bool) {
        let secs = self.mode.secs();
        let elapsed = self.secs_since(now);
        let moving = elapsed < secs;
        let u = if secs > 0.0 {
            (elapsed / secs).clamp(0.0, 1.0) as f32
        } else {
            1.0
        };
        let eased = self.mode.curve(u);
        for slot in 0..N {
            let from = self.from.get(slot).copied().unwrap_or(0.0);
            let to = self.target.get(slot).copied().unwrap_or(0.0);
            let value = from + (to - from) * eased;
            if let Some(slot) = self.value.get_mut(slot) {
                *slot = value;
            }
        }
        (self.value, moving)
    }

    /// How long ago the current move began.
    fn secs_since(&self, now: f64) -> f64 {
        (now - self.started).max(0.0)
    }
}

/// A bool's rate envelope, as egui's `animate_bool_with_time` keeps it.
///
/// First sight settles at the end; after that the value steps toward the
/// target at a steady rate, each step capped to one frame's worth of time.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BoolFollow {
    last: f32,
    tick: f64,
    seen: bool,
}

impl BoolFollow {
    /// The raw `0..=1` value at `now`, stepping toward `target` over `secs`.
    ///
    /// `dt` caps one step so a long gap never jumps the whole way; a
    /// non-positive `secs` lands at the target at once.
    pub fn step(&mut self, target: bool, now: f64, dt: f32, secs: f32) -> f32 {
        let (start, end) = if target { (0.0, 1.0) } else { (1.0, 0.0) };
        if !self.seen {
            self.seen = true;
            self.last = end;
            self.tick = now - f64::from(dt);
            return end;
        }
        if secs <= 0.0 {
            self.last = end;
            self.tick = now;
            return end;
        }
        let elapsed = ((now - self.tick) as f32).min(dt);
        let next = self.last + (end - start) * elapsed / secs;
        self.last = if next.is_finite() {
            next.clamp(0.0, 1.0)
        } else {
            end
        };
        self.tick = now;
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tween(secs: f64) -> Mode {
        Mode::Tween {
            secs,
            ease: Ease::Out,
        }
    }

    #[test]
    fn a_follower_starts_where_it_is() {
        let mut follow = Follow::new([0.0], [10.0], tween(1.0));
        let (value, moving) = follow.sample(0.0);
        assert_eq!(value, [0.0]);
        assert!(moving);
    }

    #[test]
    fn a_follower_arrives_and_settles() {
        let mut follow = Follow::new([0.0], [10.0], tween(1.0));
        let (value, moving) = follow.sample(1.0);
        assert!((value[0] - 10.0).abs() < 1e-5, "{value:?}");
        assert!(!moving);
        assert!(follow.settled(1.0));
    }

    #[test]
    fn a_follower_stops_at_its_target() {
        let mut follow = Follow::new([0.0], [10.0], tween(1.0));
        let (value, _) = follow.sample(9.0);
        assert!((value[0] - 10.0).abs() < 1e-5);
    }

    #[test]
    fn retargeting_never_jumps() {
        let mut follow = Follow::new([0.0], [10.0], tween(1.0));
        let (before, _) = follow.sample(0.5);
        follow.retarget([20.0], 0.5);
        let (after, _) = follow.sample(0.5);
        assert_eq!(before, after, "the value did not jump");
    }

    #[test]
    fn a_retargeted_follower_goes_to_the_new_target() {
        let mut follow = Follow::new([0.0], [10.0], tween(1.0));
        follow.sample(0.5);
        follow.retarget([20.0], 0.5);
        let (value, _) = follow.sample(1.5);
        assert!((value[0] - 20.0).abs() < 1e-5, "{value:?}");
    }

    #[test]
    fn a_retargeted_follower_is_still_moving() {
        let mut follow = Follow::new([0.0], [10.0], tween(1.0));
        follow.sample(0.9);
        follow.retarget([20.0], 0.9);
        let (_, moving) = follow.sample(0.9);
        assert!(moving, "the new move has started");
    }

    #[test]
    fn a_spring_follower_overshoots_on_its_way() {
        let mut follow = Follow::new(
            [0.0],
            [10.0],
            Mode::Spring {
                secs: 1.0,
                zeta: 0.5,
            },
        );
        let mut peak = 0.0_f32;
        for step in 0..100 {
            let (value, _) = follow.sample(f64::from(step) * 0.01);
            peak = peak.max(value[0]);
        }
        assert!(peak > 10.0, "the spring went past: {peak}");
    }

    #[test]
    fn a_tween_follower_does_not_overshoot() {
        let mut follow = Follow::new([0.0], [10.0], tween(1.0));
        let mut peak = 0.0_f32;
        for step in 0..100 {
            let (value, _) = follow.sample(f64::from(step) * 0.01);
            peak = peak.max(value[0]);
        }
        assert!(peak <= 10.0 + 1e-5, "the tween stayed put: {peak}");
    }

    #[test]
    fn a_two_dimensional_follower_moves_both_ways() {
        let mut follow = Follow::new([0.0, 0.0], [10.0, -4.0], tween(1.0));
        let (value, _) = follow.sample(1.0);
        assert!((value[0] - 10.0).abs() < 1e-5);
        assert!((value[1] + 4.0).abs() < 1e-5);
    }

    #[test]
    fn a_follower_that_is_already_there_stays_there() {
        let mut follow = Follow::new([5.0], [5.0], tween(1.0));
        let (value, moving) = follow.sample(0.5);
        assert_eq!(value, [5.0]);
        assert!(moving, "the move is still running even so");
    }

    #[test]
    fn a_bool_follower_settles_at_first_sight() {
        let mut b = BoolFollow::default();
        assert_eq!(b.step(true, 0.0, 1.0 / 60.0, 0.2), 1.0);
    }

    #[test]
    fn a_bool_follower_steps_on_the_toggle_frame() {
        let mut b = BoolFollow::default();
        b.step(false, 0.0, 1.0 / 60.0, 0.2);
        let v = b.step(true, 1.0 / 60.0, 1.0 / 60.0, 0.2);
        assert!(v > 0.0 && v < 1.0, "it moves at once: {v}");
    }

    #[test]
    fn a_bool_follower_reaches_the_target_over_time() {
        let mut b = BoolFollow::default();
        b.step(false, 0.0, 1.0 / 60.0, 0.2);
        let mut v = 0.0;
        for i in 1..=30 {
            v = b.step(true, f64::from(i) / 60.0, 1.0 / 60.0, 0.2);
        }
        assert_eq!(v, 1.0);
    }

    #[test]
    fn a_bool_follower_retargets_from_where_it_is() {
        let mut b = BoolFollow::default();
        b.step(false, 0.0, 1.0 / 60.0, 0.2);
        let up = b.step(true, 0.1, 1.0 / 60.0, 0.2);
        let down = b.step(false, 0.1 + 1.0 / 60.0, 1.0 / 60.0, 0.2);
        assert!(
            down < up,
            "it turns back from the live value: {up} -> {down}"
        );
    }

    #[test]
    fn a_bool_follower_with_no_time_lands_at_once() {
        let mut b = BoolFollow::default();
        b.step(false, 0.0, 1.0 / 60.0, 0.2);
        assert_eq!(b.step(true, 0.1, 1.0 / 60.0, 0.0), 1.0);
    }
}
