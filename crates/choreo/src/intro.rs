//! The staggered entrance a group of subjects plays together.
//!
//! Each slot waits its turn, then eases in; the fade may lead the motion.

use crate::ease::Ease;
use crate::frame::Frame;
use crate::outro::Reverse;

/// How a subject arrives: shrunk to size, or opened out to it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Arrival {
    /// The whole subject scales about its anchor, contents and all.
    #[default]
    Scale,
    /// The subject's box opens from the anchor corner along `sweep`;
    /// its contents keep their size and are revealed as the box grows.
    /// The box never passes its layout, so a spring cannot overshoot it.
    Expand,
}

/// Per-channel curves; `None` inherits the spec's own curve.
///
/// An entrance grows, travels and fades. Each may follow the inherited curve
/// or name its own, so one feel can be shared and then bent where it matters.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Curves {
    /// The curve the grow follows.
    pub scale: Option<Ease>,
    /// The curve the travel follows.
    pub rise: Option<Ease>,
    /// The curve the fade follows.
    pub fade: Option<Ease>,
}

impl Curves {
    /// Nothing overridden: every channel inherits.
    pub const INHERIT: Self = Self {
        scale: None,
        rise: None,
        fade: None,
    };
}

/// Parameters for a staggered entrance.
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
    /// The curve every channel inherits unless it names its own.
    pub ease: Ease,
    /// Per-channel curves that replace the inherited one.
    pub curves: Curves,
    /// How far the fade leads the motion; `1.0` keeps them together.
    pub fade_lead: f32,
    /// Whether the grow scales the subject or opens its box.
    pub arrival: Arrival,
}

impl IntroSpec {
    /// Snappy satellite blocks and badges blooming beside an anchored input.
    pub const SATELLITE: Self = Self {
        duration: 0.30,
        stagger: 0.042,
        distance: 7.0,
        from_scale: 0.84,
        ease: Ease::Spring { zeta: 0.66 },
        curves: Curves {
            fade: Some(Ease::Out),
            ..Curves::INHERIT
        },
        fade_lead: 1.6,
        arrival: Arrival::Scale,
    };

    /// Livelier pop for attempt hearts and small status glyphs.
    pub const HEART: Self = Self {
        duration: 0.34,
        stagger: 0.048,
        distance: 8.5,
        from_scale: 0.72,
        ease: Ease::Spring { zeta: 0.58 },
        curves: Curves {
            fade: Some(Ease::Out),
            ..Curves::INHERIT
        },
        fade_lead: 1.6,
        arrival: Arrival::Scale,
    };

    /// A title-bar menu opening out of the corner it opens against: the box
    /// pulls its far corner into place, quick to arrive, gentle to land.
    pub const MENU: Self = Self {
        duration: 0.12,
        stagger: 0.0,
        distance: 0.0,
        from_scale: 1.0,
        ease: Ease::Out,
        curves: Curves::INHERIT,
        fade_lead: 1.6,
        arrival: Arrival::Expand,
    };

    /// An ordinary popup blooming from its trigger corner: the whole card
    /// scales up from small, quick to arrive, gentle to land.
    pub const POPUP: Self = Self {
        duration: 0.14,
        stagger: 0.0,
        distance: 0.0,
        from_scale: 0.35,
        ease: Ease::Out,
        curves: Curves::INHERIT,
        fade_lead: 1.6,
        arrival: Arrival::Scale,
    };

    /// An input field bouncing up into place from below, text kept crisp
    /// (no scale), a single clean overshoot before it settles.
    pub const INPUT: Self = Self {
        duration: 0.32,
        stagger: 0.0,
        distance: 7.0,
        from_scale: 1.0,
        ease: Ease::Spring { zeta: 0.6 },
        curves: Curves {
            fade: Some(Ease::Out),
            ..Curves::INHERIT
        },
        fade_lead: 1.6,
        arrival: Arrival::Scale,
    };

    /// Total seconds until `count` staggered slots have all settled.
    pub fn total_span(self, count: usize) -> f32 {
        self.duration + self.stagger * count.saturating_sub(1) as f32
    }

    /// The curve the grow follows: its own, or the inherited one.
    pub fn scale_ease(self) -> Ease {
        self.curves.scale.unwrap_or(self.ease)
    }

    /// The curve the travel follows: its own, or the inherited one.
    pub fn rise_ease(self) -> Ease {
        self.curves.rise.unwrap_or(self.ease)
    }

    /// The curve the fade follows: its own, or the inherited one.
    pub fn fade_ease(self) -> Ease {
        self.curves.fade.unwrap_or(self.ease)
    }

    /// Gives the grow its own curve, leaving the others inherited.
    pub fn with_scale_ease(mut self, ease: Ease) -> Self {
        self.curves.scale = Some(ease);
        self
    }

    /// Gives the travel its own curve, leaving the others inherited.
    pub fn with_rise_ease(mut self, ease: Ease) -> Self {
        self.curves.rise = Some(ease);
        self
    }

    /// Chooses whether the grow scales the subject or opens its box.
    pub fn with_arrival(mut self, arrival: Arrival) -> Self {
        self.arrival = arrival;
        self
    }

    /// Gives the fade its own curve and lead.
    pub fn with_fade(mut self, ease: Ease, lead: f32) -> Self {
        self.curves.fade = Some(ease);
        self.fade_lead = lead;
        self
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
            sweep: match spec.arrival {
                Arrival::Scale => 1.0,
                Arrival::Expand => 0.0,
            },
            ..Frame::IDENTITY
        };
        return (hidden, false);
    }
    if local >= spec.duration {
        return (Frame::IDENTITY, true);
    }
    let u = (local / spec.duration).clamp(0.0, 1.0);
    let grown = spec.scale_ease().eval(u);
    let travelled = spec.rise_ease().eval(u);
    let opacity = spec.fade_ease().eval((u * spec.fade_lead).clamp(0.0, 1.0));
    let size = spec.from_scale + (1.0 - spec.from_scale) * grown;
    let (scale, sweep) = match spec.arrival {
        Arrival::Scale => ([size, size], 1.0),
        Arrival::Expand => ([1.0, 1.0], grown.clamp(0.0, 1.0)),
    };
    let frame = Frame {
        opacity,
        offset: [0.0, -spec.distance * (1.0 - travelled)],
        scale,
        sweep,
        ..Frame::IDENTITY
    };
    (frame, false)
}

/// The entrance played backwards: an exit that borrows no new values.
///
/// Samples the same spring from its end toward its start, so a subject leaves
/// the way it came. The flag turns true once it has fully gone.
pub fn outro_frame(elapsed: f32, slot: usize, spec: IntroSpec) -> (Frame, bool) {
    outro_frame_with(elapsed, slot, spec, Reverse::default())
}

/// The entrance reversed at a chosen pace and curve.
///
/// `reverse` may retime the exit and re-curve its progress; the default mirrors
/// the entrance exactly. The flag turns true once it has fully gone.
pub fn outro_frame_with(
    elapsed: f32,
    slot: usize,
    spec: IntroSpec,
    reverse: Reverse,
) -> (Frame, bool) {
    outro_frame_from(elapsed, slot, spec, spec.total_span(slot + 1), reverse)
}

/// The entrance unwound from wherever it had reached, not from its end.
///
/// `from` is the entrance time to leave from: a cut at 40% exits from 40%, in
/// 40% of the span. A `reverse` with its own duration still wins.
pub fn outro_frame_from(
    elapsed: f32,
    slot: usize,
    spec: IntroSpec,
    from: f32,
    reverse: Reverse,
) -> (Frame, bool) {
    let span = spec.total_span(slot + 1);
    let from = from.clamp(0.0, span);
    let dur = reverse.span(from);
    if spec.duration <= 0.0 || dur <= 0.0 || elapsed >= dur {
        let (gone, _) = intro_frame(0.0, slot, spec);
        return (gone, true);
    }
    let at = reverse.source_time(elapsed, from, from);
    let (frame, _) = intro_frame(at, slot, spec);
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
    fn a_menu_opens_its_box_without_travelling_or_squashing() {
        let spec = IntroSpec::MENU;
        assert_eq!(spec.arrival, Arrival::Expand, "the box opens");
        let (start, settled) = intro_frame(0.0, 0, spec);
        assert!(!settled);
        assert_eq!(start.offset, [0.0, 0.0], "the pivot carries the direction");
        assert_eq!(start.sweep, 0.0, "shut at the corner it opens against");
        assert_eq!(start.scale, [1.0, 1.0], "its contents keep their size");
        let (mid, _) = intro_frame(spec.duration * 0.6, 0, spec);
        assert!(mid.sweep > start.sweep, "it opens");
        assert_eq!(mid.scale, [1.0, 1.0], "still no squash");
        let (done, settled) = intro_frame(spec.duration, 0, spec);
        assert!(settled && done == Frame::IDENTITY);
    }

    #[test]
    fn a_menu_eases_out_and_never_bounces_past_its_place() {
        let spec = IntroSpec::MENU;
        assert_eq!(spec.ease, Ease::Out, "quick start, gentle landing");
        let mut last = 0.0_f32;
        for i in 0..=100 {
            let (f, _) = intro_frame(spec.duration * i as f32 / 100.0, 0, spec);
            assert!(f.sweep <= 1.0 + 1e-6, "no overshoot at {i}: {f:?}");
            assert!(f.sweep >= last - 1e-6, "it only opens at {i}");
            last = f.sweep;
        }
        let (early, _) = intro_frame(spec.duration * 0.25, 0, spec);
        assert!(early.sweep > 0.25, "ease-out leads: {early:?}");
    }

    #[test]
    fn a_popup_starts_small_enough_to_see_it_arrive() {
        let spec = IntroSpec::POPUP;
        assert!(spec.from_scale <= 0.4, "it starts small: {spec:?}");
        // The first painted frame is one 60Hz frame in, the fade having begun.
        let (first, _) = intro_frame(1.0 / 60.0, 0, spec);
        assert!(first.scale[0] < 0.6, "not already big: {first:?}");
        assert!(first.opacity > 0.2, "but visible: {first:?}");
        let (rest, settled) = intro_frame(spec.duration, 0, spec);
        assert!(settled && rest == Frame::IDENTITY);
    }

    #[test]
    fn the_two_popup_modes_differ_only_in_what_grows() {
        let title = IntroSpec::MENU;
        let plain = IntroSpec::POPUP;
        assert_eq!(title.arrival, Arrival::Expand);
        assert_eq!(plain.arrival, Arrival::Scale);
        assert_eq!(title.ease, plain.ease, "one feel, two modes");
        assert_eq!(title.fade_lead, plain.fade_lead);
        assert!(
            title.duration <= plain.duration,
            "the title box is quickest"
        );
        let (t, _) = intro_frame(title.duration * 0.5, 0, title);
        let (p, _) = intro_frame(plain.duration * 0.5, 0, plain);
        assert_eq!(t.scale, [1.0, 1.0], "the title contents never scale");
        assert!(t.sweep < 1.0, "its box is still opening");
        assert!(p.scale[0] < 1.0, "the plain card scales up");
        assert_eq!(p.sweep, 1.0, "with no box to open");
    }

    #[test]
    fn a_scaling_subject_leaves_the_wipe_alone() {
        let spec = IntroSpec::SATELLITE;
        assert_eq!(spec.arrival, Arrival::Scale);
        for i in 0..=10 {
            let (f, _) = intro_frame(spec.duration * i as f32 / 10.0, 0, spec);
            assert_eq!(f.sweep, 1.0, "no box to open at {i}");
        }
    }

    #[test]
    fn any_subject_can_choose_to_open_its_box_instead() {
        let spec = IntroSpec::SATELLITE
            .with_arrival(Arrival::Expand)
            .with_scale_ease(Ease::Linear);
        let (f, _) = intro_frame(spec.duration * 0.5, 0, spec);
        assert_eq!(f.scale, [1.0, 1.0], "the grow went to the box");
        assert!((f.sweep - 0.5).abs() < 1e-6, "half open: {f:?}");
        let (shut, _) = intro_frame(0.0, 0, spec);
        assert_eq!(shut.sweep, 0.0, "and it starts shut");
        let bouncy = IntroSpec::SATELLITE.with_arrival(Arrival::Expand);
        let (over, _) = intro_frame(bouncy.duration * 0.5, 0, bouncy);
        assert_eq!(over.sweep, 1.0, "a spring never opens past its layout");
    }

    #[test]
    fn every_channel_inherits_one_curve_by_default() {
        let spec = IntroSpec {
            duration: 0.4,
            distance: 10.0,
            from_scale: 0.5,
            ease: Ease::In,
            curves: Curves::INHERIT,
            fade_lead: 1.0,
            arrival: Arrival::Scale,
            ..IntroSpec::MENU
        };
        assert_eq!(spec.scale_ease(), Ease::In);
        assert_eq!(spec.rise_ease(), Ease::In);
        assert_eq!(spec.fade_ease(), Ease::In);
        let (f, _) = intro_frame(0.2, 0, spec);
        let want = Ease::In.eval(0.5);
        assert!((f.scale[0] - (0.5 + 0.5 * want)).abs() < 1e-5);
        assert!((f.offset[1] - (-10.0 * (1.0 - want))).abs() < 1e-5);
        assert!((f.opacity - want).abs() < 1e-5, "the fade inherits too");
    }

    #[test]
    fn one_channel_can_replace_the_inherited_curve() {
        let base = IntroSpec {
            duration: 0.4,
            distance: 10.0,
            from_scale: 0.5,
            ease: Ease::Linear,
            curves: Curves::INHERIT,
            fade_lead: 1.0,
            arrival: Arrival::Scale,
            ..IntroSpec::MENU
        };
        let spec = base.with_scale_ease(Ease::In);
        assert_eq!(spec.scale_ease(), Ease::In, "the grow bent");
        assert_eq!(spec.rise_ease(), Ease::Linear, "the travel inherits");
        assert_eq!(spec.fade_ease(), Ease::Linear, "the fade inherits");
        let (f, _) = intro_frame(0.2, 0, spec);
        assert!(
            (f.scale[0] - (0.5 + 0.5 * 0.125)).abs() < 1e-5,
            "cubic grow"
        );
        assert!((f.offset[1] - -5.0).abs() < 1e-5, "linear travel");
        assert!((f.opacity - 0.5).abs() < 1e-5, "linear fade");
    }

    #[test]
    fn the_travel_and_the_fade_can_each_take_their_own_curve() {
        let spec = IntroSpec::MENU
            .with_rise_ease(Ease::Out)
            .with_fade(Ease::In, 2.0);
        assert_eq!(spec.scale_ease(), spec.ease, "the grow still inherits");
        assert_eq!(spec.rise_ease(), Ease::Out);
        assert_eq!(spec.fade_ease(), Ease::In);
        assert_eq!(spec.fade_lead, 2.0);
        let (f, _) = intro_frame(spec.duration * 0.25, 0, spec);
        assert!((f.opacity - 0.125).abs() < 1e-5, "ease-in fade, led 2x");
    }

    #[test]
    fn a_menu_fade_leads_the_bloom() {
        let spec = IntroSpec::MENU;
        assert_eq!(spec.fade_ease(), Ease::Out, "the fade inherits the ease");
        assert_eq!(spec.fade_lead, 1.6, "and runs ahead of it");
        let (early, _) = intro_frame(spec.duration * 0.25, 0, spec);
        assert!(early.opacity > 0.7, "well opaque early: {early:?}");
        let (late, _) = intro_frame(spec.duration * 0.7, 0, spec);
        assert_eq!(late.opacity, 1.0, "solid before the size settles");
        assert!(late.sweep < 1.0, "while the box is still opening");
    }

    #[test]
    fn a_menu_close_mirrors_the_open_it_reverses() {
        let spec = IntroSpec::MENU;
        for i in 0..=20 {
            let p = i as f32 / 20.0;
            let (shut, _) = outro_frame(spec.duration * p, 0, spec);
            let (back, _) = intro_frame(spec.duration * (1.0 - p), 0, spec);
            assert!(
                (shut.sweep - back.sweep).abs() < 1e-5
                    && (shut.opacity - back.opacity).abs() < 1e-5,
                "the close is the open rewound at {p}"
            );
        }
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

    #[test]
    fn an_outro_starts_whole_and_ends_gone() {
        let spec = IntroSpec::MENU;
        let (start, done) = outro_frame(0.0, 0, spec);
        assert!(!done && start == Frame::IDENTITY, "it leaves from rest");
        let (gone, done) = outro_frame(spec.duration, 0, spec);
        assert!(done, "the exit is over");
        assert_eq!(gone.scale[0], spec.from_scale, "back to the spawn size");
        assert_eq!(gone.opacity, 0.0, "and faded out");
    }

    #[test]
    fn an_outro_is_the_entrance_run_backwards() {
        let spec = IntroSpec::MENU;
        for i in 1..100 {
            let elapsed = spec.duration * i as f32 / 100.0;
            let (out, _) = outro_frame(elapsed, 0, spec);
            let (back, _) = intro_frame(spec.duration - elapsed, 0, spec);
            assert!(
                (out.opacity - back.opacity).abs() < 1e-5
                    && (out.scale[0] - back.scale[0]).abs() < 1e-5,
                "the exit mirrors the entrance at {elapsed}"
            );
        }
    }

    #[test]
    fn an_outro_collapses_back_to_the_spawn() {
        let spec = IntroSpec::MENU;
        let (start, _) = outro_frame(0.0, 0, spec);
        let (mid, _) = outro_frame(spec.duration * 0.75, 0, spec);
        let (end, _) = outro_frame(spec.duration, 0, spec);
        assert_eq!(start.sweep, 1.0, "it leaves from rest");
        assert!(mid.sweep < 1.0, "shutting by the late exit: {mid:?}");
        assert!(end.sweep < mid.sweep, "and keeps shutting");
        assert_eq!(end.sweep, 0.0, "home to the corner it opened from");
    }

    #[test]
    fn a_zero_length_intro_has_no_outro_to_play() {
        let spec = IntroSpec {
            duration: 0.0,
            ..IntroSpec::MENU
        };
        let (_, done) = outro_frame(0.0, 0, spec);
        assert!(done, "nothing to reverse");
    }

    #[test]
    fn a_reverse_can_run_at_its_own_pace() {
        let spec = IntroSpec::MENU;
        let slow = Reverse::new().lasting(spec.duration * 2.0);
        let (_, done) = outro_frame_with(spec.duration, 0, spec, slow);
        assert!(!done, "a longer exit is still running at the intro's span");
        let (end, done) = outro_frame_with(spec.duration * 2.0, 0, spec, slow);
        assert!(done && end.scale[0] == spec.from_scale, "it ends gone");
    }

    #[test]
    fn an_interrupted_entrance_leaves_from_where_it_got_to() {
        let spec = IntroSpec::MENU;
        let cut = spec.duration * 0.4;
        let (was, _) = intro_frame(cut, 0, spec);
        let (start, done) = outro_frame_from(0.0, 0, spec, cut, Reverse::default());
        assert!(!done);
        assert!(
            (start.sweep - was.sweep).abs() < 1e-6,
            "it leaves from 40%, not from rest: {start:?}"
        );
        assert!(start.sweep < 1.0, "it never jumped to whole");
        let (gone, done) = outro_frame_from(cut, 0, spec, cut, Reverse::default());
        assert!(done, "the exit is only as long as the part that played");
        assert_eq!(gone.sweep, 0.0);
        assert_eq!(gone.opacity, 0.0);
    }

    #[test]
    fn an_interrupted_exit_mirrors_the_entrance_it_cut_short() {
        let spec = IntroSpec::MENU;
        let cut = spec.duration * 0.4;
        for i in 1..40 {
            let e = cut * i as f32 / 40.0;
            let (out, _) = outro_frame_from(e, 0, spec, cut, Reverse::default());
            let (back, _) = intro_frame(cut - e, 0, spec);
            assert!(
                (out.scale[0] - back.scale[0]).abs() < 1e-5
                    && (out.opacity - back.opacity).abs() < 1e-5,
                "the exit mirrors the entrance at {e}"
            );
        }
    }

    #[test]
    fn an_interrupted_exit_still_honours_its_own_duration() {
        let spec = IntroSpec::MENU;
        let cut = spec.duration * 0.4;
        let slow = Reverse::new().lasting(spec.duration);
        let (_, done) = outro_frame_from(cut, 0, spec, cut, slow);
        assert!(!done, "an explicit length wins over the cut");
        let (end, done) = outro_frame_from(spec.duration, 0, spec, cut, slow);
        assert!(done && end.scale[0] == spec.from_scale);
    }

    #[test]
    fn a_cut_at_the_very_start_has_nothing_to_unwind() {
        let spec = IntroSpec::MENU;
        let (frame, done) = outro_frame_from(0.0, 0, spec, 0.0, Reverse::default());
        assert!(done, "nothing played, nothing to reverse");
        assert_eq!(frame.scale[0], spec.from_scale);
    }

    #[test]
    fn a_reverse_can_take_its_own_curve() {
        let spec = IntroSpec::MENU;
        let eased = Reverse::new().eased(Ease::In);
        let (late, _) = outro_frame_with(spec.duration * 0.75, 0, spec, eased);
        let (linear, _) = outro_frame(spec.duration * 0.75, 0, spec);
        assert!(
            late.sweep > linear.sweep,
            "ease-in lingers open while linear has closed: {late:?} vs {linear:?}"
        );
    }
}
