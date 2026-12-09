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
    /// A hand-drawn curve through as many points as fit in [`Path`].
    Curve(Path),
}

/// The roundest a curve's ends can be, and the room a point may take.
const POINTS: usize = 8;
const GAP: f32 = 0.02;
const LOW: f32 = -0.5;
const HIGH: f32 = 1.5;

/// A curve drawn by hand: up to [`POINTS`] points, ordered by `x`.
///
/// The ends hold still — a curve maps `0` to `0` and `1` to `1` — and every
/// point between them can be placed, moved or taken away. Plain data with a
/// fixed size, so it stays `Copy` and a sampling pass still allocates nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Path {
    len: usize,
    pts: [[f32; 2]; POINTS],
}

impl Default for Path {
    fn default() -> Self {
        Self::straight()
    }
}

/// A straight line: the two ends, and nothing between them.
const STRAIGHT: [[f32; 2]; POINTS] = [
    [0.0, 0.0],
    [1.0, 1.0],
    [0.0, 0.0],
    [0.0, 0.0],
    [0.0, 0.0],
    [0.0, 0.0],
    [0.0, 0.0],
    [0.0, 0.0],
];

impl Path {
    /// The most points a curve may hold.
    pub const POINTS: usize = POINTS;

    /// A straight line from `0` to `1`.
    pub const fn straight() -> Self {
        Self {
            len: 2,
            pts: STRAIGHT,
        }
    }

    /// How many points the curve holds, its two ends included.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Whether it is still the two ends alone.
    pub fn is_empty(&self) -> bool {
        self.len <= 2
    }

    /// Its points, left to right.
    pub fn points(&self) -> &[[f32; 2]] {
        self.pts.get(..self.len).unwrap_or(&[])
    }

    /// The value at `x`, read through a spline of the points around it.
    pub fn eval(&self, t: f32) -> f32 {
        let x = t.clamp(0.0, 1.0);
        let n = self.len();
        if n < 2 {
            return x;
        }
        let mut i = 0;
        while i + 2 < n && x > self.x_at(i + 1) {
            i += 1;
        }
        let (x1, x2) = (self.x_at(i), self.x_at(i + 1));
        let u = match x2 > x1 {
            true => ((x - x1) / (x2 - x1)).clamp(0.0, 1.0),
            false => 0.0,
        };
        let before = self.y_at(if i == 0 { i } else { i - 1 });
        let after = self.y_at(if i + 2 < n { i + 2 } else { n - 1 });
        spline(before, self.y_at(i), self.y_at(i + 1), after, u)
    }

    /// Adds a point at `(x, y)` and gives back where it landed.
    ///
    /// `None` when there is no room left; a point never lands on an end.
    pub fn add(&mut self, x: f32, y: f32) -> Option<usize> {
        let n = self.len();
        if n >= POINTS {
            return None;
        }
        let mut at = n - 1;
        for (i, p) in self.points().iter().enumerate() {
            if p.first().is_some_and(|px| x < *px) {
                at = i.max(1);
                break;
            }
        }
        if at < n {
            self.pts.copy_within(at..n, at + 1);
        }
        if let Some(slot) = self.pts.get_mut(at) {
            *slot = [x.clamp(0.0, 1.0), y.clamp(LOW, HIGH)];
        }
        self.len += 1;
        Some(at)
    }

    /// Takes a point away, its two ends excepted.
    pub fn remove(&mut self, i: usize) -> bool {
        let n = self.len();
        if i == 0 || i + 1 >= n {
            return false;
        }
        self.pts.copy_within(i + 1..n, i);
        self.len -= 1;
        true
    }

    /// Moves a point between its neighbours, its two ends excepted.
    pub fn place(&mut self, i: usize, x: f32, y: f32) -> bool {
        let n = self.len();
        if i == 0 || i + 1 >= n {
            return false;
        }
        let lo = (self.x_at(i - 1) + GAP).min(1.0);
        let hi = (self.x_at(i + 1) - GAP).max(lo);
        let at = x.clamp(lo, hi);
        if let Some(slot) = self.pts.get_mut(i) {
            *slot = [at, y.clamp(LOW, HIGH)];
        }
        true
    }

    fn x_at(&self, i: usize) -> f32 {
        self.points()
            .get(i)
            .and_then(|p| p.first())
            .copied()
            .unwrap_or(1.0)
    }

    fn y_at(&self, i: usize) -> f32 {
        self.points()
            .get(i)
            .and_then(|p| p.last())
            .copied()
            .unwrap_or(0.0)
    }
}

/// A Catmull-Rom spline through four heights, the points between them in `u`.
fn spline(p0: f32, p1: f32, p2: f32, p3: f32, u: f32) -> f32 {
    let (u2, u3) = (u * u, u * u * u);
    0.5 * (2.0 * p1
        + (p2 - p0) * u
        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * u2
        + (3.0 * p1 - p0 - 3.0 * p2 + p3) * u3)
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
            Self::Curve(path) => path.eval(x),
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
    const CURVES: [Ease; 12] = [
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
        Ease::Curve(Path::straight()),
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
    fn a_drawn_curve_holds_its_ends_and_reads_through_its_points() {
        let mut path = Path::straight();
        assert_eq!(path.len(), 2);
        assert!(path.is_empty(), "nothing between the ends");
        assert!(!path.place(0, 0.5, 0.5), "an end does not move");
        assert!(!path.remove(0) && !path.remove(1), "nor is one taken");
        let at = path.add(0.5, 0.8).expect("room for a point");
        assert_eq!(at, 1, "between the ends");
        assert_eq!(path.len(), 3);
        assert!(path.eval(0.5) > 0.7, "it bends through the point");
        assert!(path.place(1, 0.0, 0.2), "a neighbour keeps it in its place");
        let moved = path.points().get(1).copied().unwrap_or([1.0, 1.0]);
        assert!(moved.first().is_some_and(|x| *x > 0.0), "kept in order");
        assert!(path.remove(1) && path.len() == 2, "and it comes away again");
        assert_eq!(path.eval(0.5), 0.5, "straight once more");
    }

    #[test]
    fn a_drawn_curve_keeps_its_points_in_order_and_has_a_size() {
        let mut path = Path::straight();
        for k in 1..Path::POINTS - 1 {
            assert!(path.add(k as f32 / Path::POINTS as f32, 0.9).is_some());
        }
        assert_eq!(path.len(), Path::POINTS, "full");
        assert!(path.add(0.4, 0.2).is_none(), "and it says so");
        let xs: Vec<f32> = path
            .points()
            .iter()
            .filter_map(|p| p.first().copied())
            .collect();
        assert!(
            xs.windows(2).all(|w| w.first() <= w.last()),
            "left to right: {xs:?}"
        );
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
