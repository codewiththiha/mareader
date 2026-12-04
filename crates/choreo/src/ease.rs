//! How a value travels between two keyframes.

/// The curve a value follows between keyframes.
///
/// Every curve maps `0.0` to `0.0` and `1.0` to `1.0`, so a track's ends
/// never move. Curves may overshoot in the middle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Ease {
    /// Constant speed.
    Linear,
    /// Slow start, quick finish.
    In,
    /// Quick start, gentle landing.
    #[default]
    Out,
    /// Hermite smoothstep: slow at both ends.
    Smooth,
    /// Cubic in and out.
    InOut,
    /// `t` raised to a power; `0.5` is the midpoint.
    Power(f32),
    /// One minus `(1-t)^p`: quick start, gentle landing; `2` is quadratic.
    OutPower(f32),
    /// A damped spring that may overshoot once.
    Spring { zeta: f32 },
    /// A swing that settles; the period is how long a swing takes.
    Elastic { period: f32 },
    /// A pull back before the start.
    Back { overshoot: f32 },
    /// A bounce at the end.
    Bounce,
    /// A CSS-style cubic bezier through two control points.
    Bezier { x1: f32, y1: f32, x2: f32, y2: f32 },
}

impl Ease {
    /// The value at `t` in `0..=1`.
    pub fn eval(self, t: f32) -> f32 {
        let x = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => x,
            Self::In => x * x * x,
            Self::Out => 1.0 - (1.0 - x).powi(3),
            Self::Smooth => x * x * (3.0 - 2.0 * x),
            Self::InOut => {
                if x < 0.5 {
                    4.0 * x * x * x
                } else {
                    let y = -2.0 * x + 2.0;
                    1.0 - y * y * y / 2.0
                }
            }
            Self::Power(p) => x.powf(p),
            Self::OutPower(p) => 1.0 - (1.0 - x).powf(p),
            Self::Spring { zeta } => spring(zeta, x),
            Self::Elastic { period } => elastic(x, period),
            Self::Back { overshoot } => back(x, overshoot),
            Self::Bounce => bounce(x),
            Self::Bezier { x1, y1, x2, y2 } => bezier(x, x1, y1, x2, y2),
        }
    }
}

/// A damped spring, normalised so it ends at `1.0`.
fn spring(zeta: f32, progress: f32) -> f32 {
    if progress <= 0.0 {
        return 0.0;
    }
    if progress >= 1.0 {
        return 1.0;
    }
    let z = zeta.clamp(0.15, 0.999);
    let w = 6.0 / z;
    let wd = w * (1.0 - z * z).sqrt();
    let sample =
        |t: f32| 1.0 - (-z * w * t).exp() * ((wd * t).cos() + (z * w / wd) * (wd * t).sin());
    sample(progress) + (1.0 - sample(1.0)) * progress
}

/// A decaying swing that settles at `1.0`.
fn elastic(x: f32, period: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let p = period.clamp(0.05, 2.0);
    let decay = (2.0 * std::f32::consts::PI / p) * (x - p * 0.25);
    1.0 + (2.0_f32.powf(-10.0 * x) * decay.sin())
}

/// A pull back before the start, then forward.
fn back(x: f32, overshoot: f32) -> f32 {
    let c = overshoot * 1.70158;
    let c3 = c + 1.0;
    c3 * x * x * x - c * x * x
}

/// A bounce that settles at `1.0`.
fn bounce(x: f32) -> f32 {
    const N: f32 = 7.5625;
    const D: f32 = 2.75;
    if x < 1.0 / D {
        N * x * x
    } else if x < 2.0 / D {
        let t = x - 1.5 / D;
        N * t * t + 0.75
    } else if x < 2.5 / D {
        let t = x - 2.25 / D;
        N * t * t + 0.9375
    } else {
        let t = x - 2.625 / D;
        N * t * t + 0.984375
    }
}

/// A cubic bezier, solved for `x` by bisection so no guess can go wrong.
fn bezier(x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    if x <= 0.0 {
        return 0.0;
    }
    if x >= 1.0 {
        return 1.0;
    }
    let (mut low, mut high) = (0.0_f32, 1.0_f32);
    for _ in 0..24 {
        let mid = (low + high) * 0.5;
        if curve_x(mid, x1, x2) < x {
            low = mid;
        } else {
            high = mid;
        }
    }
    curve_y((low + high) * 0.5, y1, y2)
}

/// The `x` of the bezier at `t`.
fn curve_x(t: f32, x1: f32, x2: f32) -> f32 {
    let u = 1.0 - t;
    3.0 * u * u * t * x1 + 3.0 * u * t * t * x2 + t * t * t
}

/// The `y` of the bezier at `t`.
fn curve_y(t: f32, y1: f32, y2: f32) -> f32 {
    let u = 1.0 - t;
    3.0 * u * u * t * y1 + 3.0 * u * t * t * y2 + t * t * t
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The curves that must land on their ends.
    const CURVES: [Ease; 11] = [
        Ease::Linear,
        Ease::In,
        Ease::Out,
        Ease::Smooth,
        Ease::InOut,
        Ease::Power(2.0),
        Ease::OutPower(2.0),
        Ease::Spring { zeta: 0.6 },
        Ease::Elastic { period: 0.3 },
        Ease::Back { overshoot: 1.7 },
        Ease::Bounce,
    ];

    #[test]
    fn every_curve_starts_at_zero_and_ends_at_one() {
        for curve in CURVES {
            assert_eq!(curve.eval(0.0), 0.0, "{curve:?} at the start");
            assert!((curve.eval(1.0) - 1.0).abs() < 1e-5, "{curve:?} at the end");
        }
    }

    #[test]
    fn every_curve_clamps_outside_the_unit_range() {
        for curve in CURVES {
            assert_eq!(curve.eval(-1.0), 0.0, "{curve:?} below");
            assert_eq!(curve.eval(2.0), 1.0, "{curve:?} above");
        }
    }

    #[test]
    fn out_is_the_cubic_the_old_code_used() {
        for step in 0..=20 {
            let x = step as f32 / 20.0;
            let expected = 1.0 - (1.0 - x).powi(3);
            assert!((Ease::Out.eval(x) - expected).abs() < 1e-6, "at {x}");
        }
    }

    #[test]
    fn out_power_is_the_quadratic_the_crossfade_used() {
        for step in 0..=20 {
            let x = step as f32 / 20.0;
            let expected = 1.0 - (1.0 - x) * (1.0 - x);
            assert!(
                (Ease::OutPower(2.0).eval(x) - expected).abs() < 1e-6,
                "at {x}"
            );
        }
    }

    #[test]
    fn smooth_is_the_hermite_the_old_code_used() {
        for step in 0..=20 {
            let x = step as f32 / 20.0;
            let expected = x * x * (3.0 - 2.0 * x);
            assert!((Ease::Smooth.eval(x) - expected).abs() < 1e-6, "at {x}");
        }
    }

    #[test]
    fn an_underdamped_spring_overshoots_then_settles() {
        let peak = (1..100)
            .map(|i| Ease::Spring { zeta: 0.58 }.eval(i as f32 / 100.0))
            .fold(0.0_f32, f32::max);
        assert!(peak > 1.01 && peak < 1.25, "tactile overshoot: {peak}");
    }

    #[test]
    fn a_bezier_follows_its_control_points() {
        let ease = Ease::Bezier {
            x1: 0.42,
            y1: 0.0,
            x2: 0.58,
            y2: 1.0,
        };
        assert!(ease.eval(0.5) > 0.3 && ease.eval(0.5) < 0.7, "the midpoint");
        assert!(ease.eval(0.25) < ease.eval(0.75), "it climbs");
    }

    #[test]
    fn a_back_curve_pulls_back_before_it_moves() {
        assert!(
            Ease::Back { overshoot: 1.7 }.eval(0.15) < 0.0,
            "it pulls back"
        );
    }
}
