//! Pure, toolkit-free choreography curves, spring intros, and idle drift (L0).
//!
//! The curve, spring, drift and entrance maths live in `mareader-choreo`.
//! This module keeps the names the app already uses.

/// The reach and rate of an idle drift.
///
/// The engine owns the maths; the app owns the two presets.
pub use mareader_choreo::DriftSpec;

/// A 2D transform and opacity sample for any visual element.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub offset: [f32; 2],
    pub scale: f32,
    pub alpha: f32,
}

impl Pose {
    pub const IDENTITY: Self = Self {
        offset: [0.0, 0.0],
        scale: 1.0,
        alpha: 1.0,
    };

    /// Reads the pose out of an engine frame.
    pub fn from_frame(frame: mareader_choreo::Frame) -> Self {
        Self {
            offset: frame.offset,
            scale: frame.scale.first().copied().unwrap_or(1.0),
            alpha: frame.opacity,
        }
    }
}

impl Default for Pose {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// Parameters for a staggered spring entrance.
pub use mareader_choreo::IntroSpec;

/// Cubic ease-out over `0..=1`.
pub fn ease_out(value: f32) -> f32 {
    mareader_choreo::ease_out(value)
}

/// Hermite smoothstep (`3x² - 2x³`) over `0..=1` for gentle fade-out tails.
pub fn smoothstep(value: f32) -> f32 {
    mareader_choreo::smoothstep(value)
}

/// Sweeps highlight width from `from` to `target` as `(progress, moving)`.
pub fn stroke_sweep(from: f32, target: f32, elapsed: f32, duration: f32) -> (f32, bool) {
    mareader_choreo::stroke_sweep(from, target, elapsed, duration)
}

/// Focus-ring strength (`opening`: intro `-> 1`, else smooth outro `-> 0`).
pub fn ring_envelope(from: f32, opening: bool, elapsed: f32, duration: f32) -> (f32, bool) {
    mareader_choreo::ring_envelope(from, opening, elapsed, duration)
}

/// Visible share (`0..=1`) of `[offset, offset + width]` at `progress`.
pub fn span_prefix_share(offset: f32, width: f32, total: f32, progress: f32) -> f32 {
    mareader_choreo::span_prefix_share(offset, width, total, progress)
}

/// Unit-interval damped spring (`0..=1`), overshooting when `zeta < 1`.
pub fn spring(zeta: f32, progress: f32) -> f32 {
    mareader_choreo::Ease::Spring { zeta }.eval(progress)
}

/// Evaluates `slot`'s staggered entrance at `elapsed` as `(pose, settled)`.
pub fn intro_pose(elapsed: f32, slot: usize, spec: IntroSpec) -> (Pose, bool) {
    let (frame, settled) = mareader_choreo::intro_frame(elapsed, slot, spec);
    (Pose::from_frame(frame), settled)
}

/// Unbalanced 2D drift from three incommensurate harmonics (`1`, `√2`, `φ`).
///
/// Each `seed` detunes base frequencies and phases so neighbours never move
/// in mechanical balance or synchronous lockstep.
pub fn idle_drift(time: f64, seed: u32, spec: DriftSpec) -> [f32; 2] {
    mareader_choreo::drift(time, seed, spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_hits_endpoints_and_overshoots_when_underdamped() {
        assert_eq!(spring(0.6, 0.0), 0.0);
        assert_eq!(spring(0.6, 1.0), 1.0);
        let peak = (1..100)
            .map(|i| spring(0.58, i as f32 / 100.0))
            .fold(0.0_f32, f32::max);
        assert!(peak > 1.01 && peak < 1.25, "tactile overshoot: {peak}");
    }

    #[test]
    fn staggered_intro_waits_for_its_slot_then_settles() {
        let spec = IntroSpec::SATELLITE;
        let (early, settled) = intro_pose(0.02, 2, spec);
        assert!(!settled && early.alpha == 0.0);
        let (mid, settled) = intro_pose(0.16, 2, spec);
        assert!(!settled && mid.alpha > 0.4 && mid.scale > spec.from_scale);
        let (done, settled) = intro_pose(spec.total_span(3) + 0.01, 2, spec);
        assert!(settled && done == Pose::IDENTITY);
    }

    #[test]
    fn idle_drift_stays_bounded_desynchronized_and_unbalanced() {
        let spec = DriftSpec::HEART;
        for step in 0..120 {
            let t = f64::from(step) * 0.17;
            let [x0, y0] = idle_drift(t, 1, spec);
            let [x1, y1] = idle_drift(t, 2, spec);
            assert!(x0.abs() <= spec.amp_x + 1e-4 && y0.abs() <= spec.amp_y + 1e-4);
            assert!(x1.abs() <= spec.amp_x + 1e-4 && y1.abs() <= spec.amp_y + 1e-4);
        }
        let a = idle_drift(1.3, 10, spec);
        let b = idle_drift(1.3, 11, spec);
        assert!((a[0] - b[0]).abs() + (a[1] - b[1]).abs() > 0.25);
        let half = 0.5 / f64::from(spec.rate_hz);
        let later = idle_drift(1.3 + half, 10, spec);
        assert!((a[1] + later[1]).abs() > 0.08, "not a balanced sine mirror");
    }

    #[test]
    fn reverse_wipe_mirrors_forward_draw_and_reverses_mid_stroke_cleanly() {
        for step in 0..=20 {
            let t = step as f32 * 0.013;
            let (fwd, fwd_mov) = stroke_sweep(0.0, 1.0, t, 0.26);
            let (rev, rev_mov) = stroke_sweep(1.0, 0.0, t, 0.26);
            assert_eq!(fwd_mov, rev_mov);
            assert!((fwd + rev - 1.0).abs() < 1e-6, "{t}: {fwd} vs {rev}");
        }
        let (mid, _) = stroke_sweep(1.0, 0.0, 0.09, 0.26);
        let (resumed, mov) = stroke_sweep(mid, 1.0, 0.0, 0.46);
        assert!(mov && (resumed - mid).abs() < 1e-6);
    }

    #[test]
    fn ring_intro_overlaps_wipe_and_close_outro_fades_smoothly() {
        let (wipe, w_mov) = stroke_sweep(1.0, 0.0, 0.06, 0.26);
        let (ring, r_mov) = ring_envelope(0.0, true, 0.06, 0.20);
        assert!(w_mov && r_mov && wipe < 1.0 && wipe > 0.0 && ring > 0.25);

        let (early_out, mov1) = ring_envelope(1.0, false, 0.10, 0.50);
        let (half_out, mov2) = ring_envelope(1.0, false, 0.25, 0.50);
        let (done_out, mov3) = ring_envelope(1.0, false, 0.50, 0.50);
        assert!(
            mov1 && early_out > 0.85,
            "holds early presence: {early_out}"
        );
        assert!(mov2 && (half_out - 0.5).abs() < 1e-5);
        assert!(!mov3 && done_out == 0.0);
    }

    #[test]
    fn the_facade_gives_the_engines_answers() {
        for step in 0..=4 {
            let value = step as f32 / 4.0;
            assert_eq!(ease_out(value), mareader_choreo::ease_out(value));
            assert_eq!(smoothstep(value), mareader_choreo::smoothstep(value));
        }
        let share = (0.0, 40.0, 100.0, 0.7);
        assert_eq!(
            span_prefix_share(share.0, share.1, share.2, share.3),
            mareader_choreo::span_prefix_share(share.0, share.1, share.2, share.3)
        );
        assert_eq!(
            spring(0.6, 0.5),
            mareader_choreo::Ease::Spring { zeta: 0.6 }.eval(0.5)
        );
        let spec = DriftSpec::HEART;
        assert_eq!(
            idle_drift(1.3, 7, spec),
            mareader_choreo::drift(1.3, 7, spec)
        );
    }
}
