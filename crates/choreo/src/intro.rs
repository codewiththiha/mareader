//! The staggered entrance a group of subjects plays together.
//!
//! Each slot waits its turn, then springs in. The opacity leads the spring.

use crate::ease::Ease;
use crate::frame::Frame;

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

    /// A popup menu growing out of the corner it opens against: fast, snappy,
    /// a whisper of overshoot. No travel — the pivot carries the direction.
    pub const MENU: Self = Self {
        duration: 0.20,
        stagger: 0.0,
        distance: 0.0,
        from_scale: 0.90,
        damping: 0.70,
    };

    /// An input field bouncing up into place from below, text kept crisp
    /// (no scale), a single clean overshoot before it settles.
    pub const INPUT: Self = Self {
        duration: 0.32,
        stagger: 0.0,
        distance: 7.0,
        from_scale: 1.0,
        damping: 0.6,
    };

    /// Total seconds until `count` staggered slots have all settled.
    pub fn total_span(self, count: usize) -> f32 {
        self.duration + self.stagger * count.saturating_sub(1) as f32
    }
}

/// The frame of `slot`'s entrance at `elapsed`, and whether it has settled.
pub fn intro_frame(elapsed: f32, slot: usize, spec: IntroSpec) -> (Frame, bool) {
    if spec.duration <= 0.0 {
        return (Frame::IDENTITY, true);
    }
    let local = elapsed - slot as f32 * spec.stagger;
    if local <= 0.0 {
        let hidden = Frame {
            opacity: 0.0,
            offset: [0.0, -spec.distance],
            scale: [spec.from_scale, spec.from_scale],
            ..Frame::IDENTITY
        };
        return (hidden, false);
    }
    if local >= spec.duration {
        return (Frame::IDENTITY, true);
    }
    let u = (local / spec.duration).clamp(0.0, 1.0);
    let spring = Ease::Spring { zeta: spec.damping }.eval(u);
    let opacity = Ease::Out.eval((u * 1.6).clamp(0.0, 1.0));
    let frame = Frame {
        opacity,
        offset: [0.0, -spec.distance * (1.0 - spring)],
        scale: [
            spec.from_scale + (1.0 - spec.from_scale) * spring,
            spec.from_scale + (1.0 - spec.from_scale) * spring,
        ],
        ..Frame::IDENTITY
    };
    (frame, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slot_waits_for_its_turn_then_settles() {
        let spec = IntroSpec::SATELLITE;
        let (early, settled) = intro_frame(0.02, 2, spec);
        assert!(!settled && early.opacity == 0.0);
        let (mid, settled) = intro_frame(0.16, 2, spec);
        assert!(!settled && mid.opacity > 0.4 && mid.scale[0] > spec.from_scale);
        let (done, settled) = intro_frame(spec.total_span(3) + 0.01, 2, spec);
        assert!(settled && done == Frame::IDENTITY);
    }

    #[test]
    fn a_hidden_slot_sits_above_its_place_and_faint() {
        let spec = IntroSpec::HEART;
        let (frame, settled) = intro_frame(0.0, 0, spec);
        assert!(!settled);
        assert_eq!(frame.opacity, 0.0);
        assert_eq!(frame.offset[1], -spec.distance);
        assert_eq!(frame.scale[0], spec.from_scale);
    }

    #[test]
    fn the_opacity_leads_the_spring() {
        let spec = IntroSpec::SATELLITE;
        let (early, _) = intro_frame(spec.duration * 0.25, 0, spec);
        let (late, _) = intro_frame(spec.duration * 0.9, 0, spec);
        assert!(early.opacity > early.scale[0] - 0.99, "the fade is ahead");
        assert!(late.opacity > late.scale[0], "the fade is ahead");
    }

    #[test]
    fn a_zero_length_intro_is_settled_at_once() {
        let spec = IntroSpec {
            duration: 0.0,
            ..IntroSpec::SATELLITE
        };
        let (frame, settled) = intro_frame(0.0, 0, spec);
        assert!(settled && frame == Frame::IDENTITY);
    }

    #[test]
    fn the_span_covers_every_slot() {
        let spec = IntroSpec::SATELLITE;
        let (_, settled) = intro_frame(spec.total_span(3) - 0.001, 2, spec);
        assert!(!settled, "the last slot is still arriving");
        let (_, settled) = intro_frame(spec.total_span(3), 2, spec);
        assert!(settled);
    }

    #[test]
    fn a_menu_grows_from_small_without_travelling() {
        let spec = IntroSpec::MENU;
        let (start, settled) = intro_frame(0.0, 0, spec);
        assert!(!settled);
        assert_eq!(start.offset, [0.0, 0.0], "the pivot carries the direction");
        assert!(start.scale[0] < 1.0 && start.scale[0] > 0.8, "starts small");
        let (mid, _) = intro_frame(spec.duration * 0.6, 0, spec);
        assert!(mid.scale[0] > start.scale[0], "it grows");
        let peak = (1..100)
            .map(|i| {
                intro_frame(spec.duration * i as f32 / 100.0, 0, spec)
                    .0
                    .scale[0]
            })
            .fold(0.0_f32, f32::max);
        assert!(peak > 1.0 && peak < 1.06, "a whisper of overshoot: {peak}");
        let (done, settled) = intro_frame(spec.duration, 0, spec);
        assert!(settled && done == Frame::IDENTITY);
    }

    #[test]
    fn an_input_rises_from_below_with_a_single_overshoot() {
        let spec = IntroSpec::INPUT;
        let (start, settled) = intro_frame(0.0, 0, spec);
        assert!(!settled);
        // The frame offsets up; the binding flips it to rise from below.
        assert_eq!(start.offset[1], -spec.distance, "starts a full lift away");
        assert_eq!(start.scale, [1.0, 1.0], "text is never scaled");
        // One perceptible overshoot; any later ripple is sub-pixel (< 0.1pt).
        let mut crossings = 0;
        let mut side = -1;
        let mut peak = 0.0_f32;
        for i in 1..100 {
            let (f, _) = intro_frame(spec.duration * i as f32 / 100.0, 0, spec);
            let v = f.offset[1];
            if v.abs() > 0.1 {
                let s = if v > 0.0 { 1 } else { -1 };
                if s != side {
                    crossings += 1;
                    side = s;
                }
            }
            peak = peak.max(v);
        }
        assert_eq!(crossings, 1, "one clean overshoot past the resting place");
        assert!(
            peak > 0.2 && peak < 1.5,
            "a visible, contained bounce: {peak}"
        );
        let (done, settled) = intro_frame(spec.duration, 0, spec);
        assert!(settled && done == Frame::IDENTITY);
    }
}
