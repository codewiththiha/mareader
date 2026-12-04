//! A damped spring that chases a target with real momentum.
//!
//! It integrates velocity, so a retarget keeps the card's speed. Critically
//! damped, it settles on the target without flying past it.

/// The shape and rest thresholds of a damped spring.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpringTuning {
    /// Natural frequency in radians per second; higher is stiffer.
    pub omega: f32,
    /// Distance below which the spring counts as arrived.
    pub near: f32,
    /// Speed below which the spring counts as still.
    pub slow: f32,
    /// The longest sub-step one integration takes, for steadiness.
    pub step: f32,
}

/// A point in `N` dimensions chasing a target, carrying velocity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring<const N: usize> {
    pos: [f32; N],
    vel: [f32; N],
}

impl<const N: usize> Spring<N> {
    /// A spring at rest at `pos`.
    pub fn at(pos: [f32; N]) -> Self {
        Spring { pos, vel: [0.0; N] }
    }

    /// Where the spring is now.
    pub fn pos(&self) -> [f32; N] {
        self.pos
    }

    /// How fast it is moving, per axis.
    pub fn vel(&self) -> [f32; N] {
        self.vel
    }

    /// Integrates toward `target` for `dt` seconds; true while still moving.
    ///
    /// The pull is critically damped, so the spring never flies past its
    /// target. Once close and slow enough it snaps home and reports rest.
    pub fn step(&mut self, target: [f32; N], dt: f32, tuning: SpringTuning) -> bool {
        let stiffness = tuning.omega * tuning.omega;
        let damping = 2.0 * tuning.omega;
        let mut left = dt;
        while left > 0.0 {
            let h = left.min(tuning.step);
            for ((p, v), goal) in self.pos.iter_mut().zip(&mut self.vel).zip(&target) {
                let pull = (goal - *p) * stiffness - *v * damping;
                *v += pull * h;
                *p += *v * h;
            }
            left -= h;
        }
        let distance = length(&sub(&target, &self.pos));
        let speed = length(&self.vel);
        let moving = distance > tuning.near || speed > tuning.slow;
        if !moving {
            self.pos = target;
            self.vel = [0.0; N];
        }
        moving
    }
}

/// The component-wise difference `a - b`, without indexing.
fn sub<const N: usize>(a: &[f32; N], b: &[f32; N]) -> [f32; N] {
    let mut out = [0.0; N];
    for ((o, x), y) in out.iter_mut().zip(a).zip(b) {
        *o = x - y;
    }
    out
}

/// The Euclidean length of a vector.
fn length(v: &[f32]) -> f32 {
    v.iter().map(|x| x * x).sum::<f32>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The grid's tuning: cards settle in about a fifth of a second.
    const TUNING: SpringTuning = SpringTuning {
        omega: 30.0,
        near: 0.25,
        slow: 4.0,
        step: 1.0 / 120.0,
    };

    #[test]
    fn a_critical_spring_settles_without_flying_past() {
        let mut spring = Spring::at([0.0, 0.0]);
        let target = [170.0, 0.0];
        let mut frames = 0;
        loop {
            let moving = spring.step(target, 1.0 / 60.0, TUNING);
            assert!(spring.pos()[0] <= 170.5, "{:?}", spring.pos());
            frames += 1;
            if !moving {
                break;
            }
            assert!(frames < 60, "still moving after a second");
        }
        assert!(frames > 3, "it eased");
        assert_eq!(spring.pos(), target, "it snapped home");
    }

    #[test]
    fn velocity_carries_across_a_retarget() {
        let mut spring = Spring::at([0.0]);
        for _ in 0..4 {
            spring.step([100.0], 1.0 / 60.0, TUNING);
        }
        assert!(spring.vel()[0] > 1.0, "built up speed: {:?}", spring.vel());
        // A tiny step toward a new target keeps the old momentum almost intact.
        spring.step([-100.0], 1.0 / 10_000.0, TUNING);
        assert!(
            spring.vel()[0] > 0.0,
            "momentum carried: {:?}",
            spring.vel()
        );
    }

    #[test]
    fn resting_on_target_reports_still_and_zero_speed() {
        let mut spring = Spring::at([5.0, 7.0]);
        let moving = spring.step([5.0, 7.0], 1.0 / 60.0, TUNING);
        assert!(!moving, "already home");
        assert_eq!(spring.vel(), [0.0, 0.0]);
    }

    #[test]
    fn two_axes_arrive_together() {
        let mut spring = Spring::at([0.0, 0.0]);
        let target = [120.0, -80.0];
        for _ in 0..120 {
            if !spring.step(target, 1.0 / 60.0, TUNING) {
                break;
            }
        }
        assert_eq!(spring.pos(), target);
    }
}
