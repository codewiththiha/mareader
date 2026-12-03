//! The curves the app already had, in one place.
//!
//! These are the small, shared motions: a highlight wiping across, a ring
//! lighting up and fading out again, a span of text revealing itself.
//! Each one is plain maths over a value, so the toolkit never has to know.

use crate::ease::Ease;
use crate::track::{Key, Track};

/// Cubic ease-out over `0..=1`.
pub fn ease_out(value: f32) -> f32 {
    Ease::Out.eval(value)
}

/// Hermite smoothstep over `0..=1`.
pub fn smoothstep(value: f32) -> f32 {
    Ease::Smooth.eval(value)
}

/// Sweeps a value from `from` to `target` over `duration` seconds.
///
/// The value continues from where it is, so a wipe that is turned around
/// does not jump.
pub fn stroke_sweep(from: f32, target: f32, elapsed: f32, duration: f32) -> (f32, bool) {
    let start = from.clamp(0.0, 1.0);
    let end = target.clamp(0.0, 1.0);
    if duration <= 0.0 || (end - start).abs() <= 1e-4 {
        return (end, false);
    }
    let mut track = Track::new();
    track.push(Key::new(0.0, start, Ease::Out));
    track.push(Key::new(f64::from(duration), end, Ease::Out));
    let (value, _) = track.sample(f64::from(elapsed.max(0.0)));
    (value.clamp(0.0, 1.0), elapsed.max(0.0) < duration)
}

/// The focus ring's strength, opening to `1` or closing to `0`.
///
/// The opening is a quick lift; the closing is a smooth tail.
pub fn ring_envelope(from: f32, opening: bool, elapsed: f32, duration: f32) -> (f32, bool) {
    let start = from.clamp(0.0, 1.0);
    let target = if opening { 1.0 } else { 0.0 };
    if duration <= 0.0 || (target - start).abs() <= 1e-4 {
        return (target, false);
    }
    let ease = if opening { Ease::Out } else { Ease::Smooth };
    let mut track = Track::new();
    track.push(Key::new(0.0, start, ease));
    track.push(Key::new(f64::from(duration), target, ease));
    let (value, _) = track.sample(f64::from(elapsed.max(0.0)));
    (value.clamp(0.0, 1.0), elapsed.max(0.0) < duration)
}

/// The visible share (`0..=1`) of `[offset, offset + width]` at `progress`.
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wipe_mirrors_itself_when_turned_around() {
        for step in 0..=20 {
            let t = step as f32 * 0.013;
            let (fwd, fwd_mov) = stroke_sweep(0.0, 1.0, t, 0.26);
            let (rev, rev_mov) = stroke_sweep(1.0, 0.0, t, 0.26);
            assert_eq!(fwd_mov, rev_mov);
            assert!((fwd + rev - 1.0).abs() < 1e-6, "{t}: {fwd} vs {rev}");
        }
    }

    #[test]
    fn a_wipe_that_is_turned_around_continues_where_it_was() {
        let (mid, _) = stroke_sweep(1.0, 0.0, 0.09, 0.26);
        let (resumed, mov) = stroke_sweep(mid, 1.0, 0.0, 0.46);
        assert!(mov && (resumed - mid).abs() < 1e-6);
    }

    #[test]
    fn a_ring_lifts_quickly_and_tails_away_slowly() {
        let (ring, r_mov) = ring_envelope(0.0, true, 0.06, 0.20);
        assert!(r_mov && ring > 0.25);

        let (early, mov1) = ring_envelope(1.0, false, 0.10, 0.50);
        let (half, mov2) = ring_envelope(1.0, false, 0.25, 0.50);
        let (done, mov3) = ring_envelope(1.0, false, 0.50, 0.50);
        assert!(mov1 && early > 0.85, "it holds its presence: {early}");
        assert!(mov2 && (half - 0.5).abs() < 1e-5);
        assert!(!mov3 && done == 0.0);
    }

    #[test]
    fn a_span_reveals_itself_from_the_left() {
        let (w0, w1, total) = (40.0, 60.0, 100.0);
        assert_eq!(span_prefix_share(0.0, w0, total, 0.70), 1.0);
        assert!((span_prefix_share(w0, w1, total, 0.70) - 0.50).abs() < 1e-6);
        assert!((span_prefix_share(0.0, w0, total, 0.20) - 0.50).abs() < 1e-6);
        assert_eq!(span_prefix_share(w0, w1, total, 0.20), 0.0);
    }

    #[test]
    fn the_curves_are_the_ones_the_app_already_used() {
        assert_eq!(ease_out(0.0), 0.0);
        assert_eq!(ease_out(1.0), 1.0);
        assert!(ease_out(0.5) > 0.5);
        assert_eq!(smoothstep(0.5), 0.5);
        assert_eq!(smoothstep(0.0), 0.0);
        assert_eq!(smoothstep(1.0), 1.0);
    }
}
