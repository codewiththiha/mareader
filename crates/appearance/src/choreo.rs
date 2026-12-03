//! Pure, toolkit-free choreography curves, spring intros, and idle drift (L0).
//!
//! Keeping curve math and quasi-periodic drift as pure data lets front-ends
//! test and share motion without linking `egui` or `wgpu`.

use std::f32::consts::{GOLDEN_RATIO, SQRT_2, TAU};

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

    /// Adds drift scaled by how far the element has settled in.
    pub fn with_drift(self, drift: [f32; 2]) -> Self {
        let weight = self.alpha.clamp(0.0, 1.0);
        Self {
            offset: [
                self.offset[0] + drift[0] * weight,
                self.offset[1] + drift[1] * weight,
            ],
            ..self
        }
    }
}

impl Default for Pose {
    fn default() -> Self {
        Self::IDENTITY
    }
}

/// Parameters for a staggered spring entrance.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IntroSpec {
    /// Seconds one slot takes to settle.
    pub duration: f32,
    /// Delay added per slot index.
    pub stagger: f32,
    /// Starting outward offset in points (positive = away from anchor).
    pub distance: f32,
    /// Starting scale (`1.0` = no scale change).
    pub from_scale: f32,
    /// Damping ratio (`< 1.0` gives a crisp spring bounce; `1.0` no overshoot).
    pub damping: f32,
}

impl IntroSpec {
    /// Snappy satellite blocks and badges blooming beside an anchored input.
    pub const SATELLITE: Self = Self {
        duration: 0.30,
        stagger: 0.042,
        distance: 7.0,
        from_scale: 0.84,
        damping: 0.66,
    };

    /// Livelier pop for attempt hearts and small status glyphs.
    pub const HEART: Self = Self {
        duration: 0.34,
        stagger: 0.048,
        distance: 8.5,
        from_scale: 0.72,
        damping: 0.58,
    };

    /// Total seconds until `count` staggered slots have all settled.
    pub fn total_span(self, count: usize) -> f32 {
        self.duration + self.stagger * count.saturating_sub(1) as f32
    }
}

/// Parameters for non-periodic, unbalanced idle floating.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriftSpec {
    /// Peak horizontal excursion in points.
    pub amp_x: f32,
    /// Peak vertical excursion in points.
    pub amp_y: f32,
    /// Base cycle rate in Hz before per-seed detuning.
    pub rate_hz: f32,
}

impl DriftSpec {
    /// Gentle organic float for satellite pills (`[C2]`, `[POS]`, `?`).
    pub const SATELLITE: Self = Self {
        amp_x: 1.15,
        amp_y: 1.85,
        rate_hz: 0.27,
    };

    /// Slightly livelier, independent float for attempt hearts.
    pub const HEART: Self = Self {
        amp_x: 1.05,
        amp_y: 2.15,
        rate_hz: 0.33,
    };
}

/// Cubic ease-out over `0..=1`.
pub fn ease_out(value: f32) -> f32 {
    let x = value.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

/// Hermite smoothstep (`3x² - 2x³`) over `0..=1` for gentle fade-out tails.
pub fn smoothstep(value: f32) -> f32 {
    let x = value.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// Sweeps highlight width progress from `from` to `target` as `(progress, moving)`.
pub fn stroke_sweep(from: f32, target: f32, elapsed: f32, duration: f32) -> (f32, bool) {
    let start = from.clamp(0.0, 1.0);
    let end = target.clamp(0.0, 1.0);
    if duration <= 0.0 || (end - start).abs() <= 1e-4 {
        return (end, false);
    }
    let u = (elapsed.max(0.0) / duration).clamp(0.0, 1.0);
    let p = (start + (end - start) * ease_out(u)).clamp(0.0, 1.0);
    (p, u < 1.0)
}

/// Evaluates focus-ring strength (`opening`: intro `-> 1`, else smooth outro `-> 0`).
pub fn ring_envelope(from: f32, opening: bool, elapsed: f32, duration: f32) -> (f32, bool) {
    let start = from.clamp(0.0, 1.0);
    let target = if opening { 1.0 } else { 0.0 };
    if duration <= 0.0 || (target - start).abs() <= 1e-4 {
        return (target, false);
    }
    let u = (elapsed.max(0.0) / duration).clamp(0.0, 1.0);
    let s = if opening {
        start + (1.0 - start) * ease_out(u)
    } else {
        start * (1.0 - smoothstep(u))
    };
    (s.clamp(0.0, 1.0), u < 1.0)
}

/// Visible width fraction (`0..=1`) of segment `[offset, offset + width]` at `progress`.
pub fn span_prefix_share(offset: f32, width: f32, total: f32, progress: f32) -> f32 {
    let p = progress.clamp(0.0, 1.0);
    if p <= 0.0 || width <= 0.0 || total <= 0.0 {
        return 0.0;
    }
    if p >= 1.0 {
        return 1.0;
    }
    ((total * p - offset) / width).clamp(0.0, 1.0)
}

/// Unit-interval damped spring (`0..=1`), overshooting when `zeta < 1`.
pub fn spring(zeta: f32, progress: f32) -> f32 {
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

/// Evaluates `slot`'s staggered entrance at `elapsed` as `(pose, settled)`.
pub fn intro_pose(elapsed: f32, slot: usize, spec: IntroSpec) -> (Pose, bool) {
    if spec.duration <= 0.0 {
        return (Pose::IDENTITY, true);
    }
    let local = elapsed - slot as f32 * spec.stagger;
    if local <= 0.0 {
        let hidden = Pose {
            offset: [0.0, -spec.distance],
            scale: spec.from_scale,
            alpha: 0.0,
        };
        return (hidden, false);
    }
    if local >= spec.duration {
        return (Pose::IDENTITY, true);
    }
    let u = (local / spec.duration).clamp(0.0, 1.0);
    let s = spring(spec.damping, u);
    let alpha = ease_out((u * 1.6).clamp(0.0, 1.0));
    let pose = Pose {
        offset: [0.0, -spec.distance * (1.0 - s)],
        scale: spec.from_scale + (1.0 - spec.from_scale) * s,
        alpha,
    };
    (pose, false)
}

/// Unbalanced 2D drift from three incommensurate harmonics (`1`, `√2`, `φ`).
///
/// Each `seed` detunes base frequencies and phases so neighbours never move
/// in mechanical balance or synchronous lockstep.
pub fn idle_drift(time: f64, seed: u32, spec: DriftSpec) -> [f32; 2] {
    if spec.amp_x <= 0.0 && spec.amp_y <= 0.0 {
        return [0.0, 0.0];
    }
    let h0 = mix(seed ^ 0x9e37_79b9);
    let h1 = mix(h0.wrapping_add(0x85eb_ca6b));
    let h2 = mix(h1.wrapping_add(0xc2b2_ae35));
    let detune_x = 0.84 + 0.32 * unit(h0);
    let detune_y = 0.82 + 0.36 * unit(h1);
    let wx = TAU * spec.rate_hz * detune_x;
    let wy = TAU * spec.rate_hz * detune_y * 1.09;
    // Wrap time gently so f32 precision stays crisp across multi-hour sessions.
    let t = (time % 3600.0) as f32;
    let p0 = TAU * unit(h0 >> 8);
    let p1 = TAU * unit(h1 >> 8);
    let p2 = TAU * unit(h2 >> 8);
    let p3 = TAU * unit(h2.rotate_left(13));
    let dx = 0.56 * (wx * t + p0).sin()
        + 0.29 * (wx * GOLDEN_RATIO * t + p1).sin()
        + 0.15 * (wx * SQRT_2 * t + p2).cos();
    let dy = 0.54 * (wy * t + p1).sin()
        + 0.31 * (wy * SQRT_2 * t + p3).sin()
        + 0.15 * (wy * GOLDEN_RATIO * t + p0).cos();
    [dx * spec.amp_x, dy * spec.amp_y]
}

fn mix(mut x: u32) -> u32 {
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^ (x >> 16)
}

fn unit(hash: u32) -> f32 {
    (hash & 0xffff) as f32 / 65535.0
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
    fn span_prefix_share_wipes_multiline_segments_in_reverse_order() {
        let (w0, w1, total) = (40.0, 60.0, 100.0);
        assert_eq!(span_prefix_share(0.0, w0, total, 0.70), 1.0);
        assert!((span_prefix_share(w0, w1, total, 0.70) - 0.50).abs() < 1e-6);
        assert!((span_prefix_share(0.0, w0, total, 0.20) - 0.50).abs() < 1e-6);
        assert_eq!(span_prefix_share(w0, w1, total, 0.20), 0.0);
    }
}
