//! Building a preset of one's own.
//!
//! A recipe is a builder that bakes a timeline. The named presets in
//! [`crate::effect`] are recipes that ship with the engine; this is the same
//! thing written by hand, so a user can make one of their own and share it.

use crate::channel::{Axis, Channel};
use crate::ease::Ease;
use crate::geometry::Direction;
use crate::timeline::Timeline;

/// A builder for a timeline.
///
/// Every step writes keys on one channel. Steps all start at the same place
/// unless the recipe is told otherwise, so a fade, a rise and a pop played
/// together describe one entrance. Call [`Recipe::after`] to start the next
/// step once the last one has finished.
#[derive(Clone, Debug, PartialEq)]
pub struct Recipe {
    timeline: Timeline,
    cursor: f64,
    end: f64,
    ease: Ease,
}

impl Default for Recipe {
    fn default() -> Self {
        Self::new()
    }
}

impl Recipe {
    /// An empty recipe, all steps starting at zero.
    pub fn new() -> Self {
        Recipe {
            timeline: Timeline::new(),
            cursor: 0.0,
            end: 0.0,
            ease: Ease::Out,
        }
    }

    /// Starts the next steps at `at` seconds.
    pub fn at(&mut self, at: f64) -> &mut Self {
        self.cursor = at.max(0.0);
        self
    }

    /// Starts the next steps after the last one has finished.
    pub fn after(&mut self) -> &mut Self {
        self.cursor = self.end;
        self
    }

    /// The curve the next steps use.
    pub fn ease(&mut self, ease: Ease) -> &mut Self {
        self.ease = ease;
        self
    }

    /// Fades one value to another.
    pub fn fade(&mut self, from: f32, to: f32, secs: f64) -> &mut Self {
        let (start, stop) = self.span(secs);
        let ease = self.ease;
        self.timeline.key(Channel::Opacity, start, from, ease).key(
            Channel::Opacity,
            stop,
            to,
            ease,
        );
        self
    }

    /// Fades in from nothing.
    pub fn fade_in(&mut self, secs: f64) -> &mut Self {
        self.fade(0.0, 1.0, secs)
    }

    /// Fades out to nothing.
    pub fn fade_out(&mut self, secs: f64) -> &mut Self {
        self.fade(1.0, 0.0, secs)
    }

    /// Moves the subject up into place.
    pub fn rise(&mut self, dist: f32, secs: f64) -> &mut Self {
        let (start, stop) = self.span(secs);
        let ease = self.ease;
        self.timeline
            .key(Channel::Offset(Axis::Y), start, dist, ease)
            .key(Channel::Offset(Axis::Y), stop, 0.0, ease);
        self
    }

    /// Moves the subject in from one side.
    pub fn slide_in(&mut self, dir: Direction, dist: f32, secs: f64) -> &mut Self {
        let (start, stop) = self.span(secs);
        let ease = self.ease;
        let (axis, sign) = dir.axis();
        let from = sign * dist;
        self.timeline
            .key(Channel::Offset(axis), start, from, ease)
            .key(Channel::Offset(axis), stop, 0.0, ease);
        self
    }

    /// Grows the subject into place.
    pub fn pop_in(&mut self, from: f32, secs: f64) -> &mut Self {
        let (start, stop) = self.span(secs);
        let ease = self.ease;
        self.timeline
            .key(Channel::Scale(Axis::X), start, from, ease)
            .key(Channel::Scale(Axis::X), stop, 1.0, ease)
            .key(Channel::Scale(Axis::Y), start, from, ease)
            .key(Channel::Scale(Axis::Y), stop, 1.0, ease);
        self
    }

    /// Sharpens the subject into place.
    pub fn blur_in(&mut self, from: f32, secs: f64) -> &mut Self {
        let (start, stop) = self.span(secs);
        let ease = self.ease;
        self.timeline
            .key(Channel::Blur, start, from, ease)
            .key(Channel::Blur, stop, 0.0, ease);
        self
    }

    /// Lights the glow ring and puts it out.
    pub fn ring(&mut self, from: f32, to: f32, secs: f64) -> &mut Self {
        let (start, stop) = self.span(secs);
        let ease = self.ease;
        self.timeline
            .key(Channel::Ring, start, from, ease)
            .key(Channel::Ring, stop, to, ease);
        self
    }

    /// Wipes the highlight across.
    pub fn sweep(&mut self, secs: f64) -> &mut Self {
        let (start, stop) = self.span(secs);
        let ease = self.ease;
        self.timeline
            .key(Channel::Sweep, start, 0.0, ease)
            .key(Channel::Sweep, stop, 1.0, ease);
        self
    }

    /// Rounds the subject's corners.
    pub fn round(&mut self, radius: f32, secs: f64) -> &mut Self {
        let (start, stop) = self.span(secs);
        let ease = self.ease;
        for corner in crate::channel::Corner::ALL {
            self.timeline
                .key(Channel::Corner(corner), start, 0.0, ease)
                .key(Channel::Corner(corner), stop, radius, ease);
        }
        self
    }

    /// The timeline the recipe describes.
    pub fn build(&self) -> Timeline {
        self.timeline.clone()
    }

    /// How long the recipe runs.
    pub fn duration(&self) -> f64 {
        self.end
    }

    /// The time the next step will start at.
    pub fn cursor(&self) -> f64 {
        self.cursor
    }

    /// Reserves `secs` from the cursor, and gives back where it starts and ends.
    fn span(&mut self, secs: f64) -> (f64, f64) {
        let start = self.cursor;
        let stop = start + secs.max(0.0);
        self.end = self.end.max(stop);
        (start, stop)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::channel::Channel4;

    #[test]
    fn a_fade_in_holds_nothing_then_opaque() {
        let mut r = Recipe::new();
        r.fade_in(1.0);
        let tl = r.build();
        let (frame, _) = tl.sample(0.0);
        assert_eq!(frame.opacity, 0.0);
        let (frame, _) = tl.sample(1.0);
        assert_eq!(frame.opacity, 1.0);
    }

    #[test]
    fn a_rise_comes_up_from_below() {
        let mut r = Recipe::new();
        r.rise(8.0, 1.0);
        let tl = r.build();
        let (frame, _) = tl.sample(0.0);
        assert_eq!(frame.offset[1], 8.0);
        let (frame, _) = tl.sample(1.0);
        assert_eq!(frame.offset[1], 0.0);
    }

    #[test]
    fn steps_play_together_unless_told_otherwise() {
        let mut r = Recipe::new();
        r.fade_in(1.0).rise(8.0, 1.0);
        let tl = r.build();
        let (frame, _) = tl.sample(0.0);
        assert_eq!(frame.opacity, 0.0);
        assert_eq!(frame.offset[1], 8.0, "both start together");
        assert_eq!(tl.duration(), 1.0);
    }

    #[test]
    fn a_step_can_follow_the_one_before() {
        let mut r = Recipe::new();
        r.fade_in(1.0).after().fade_out(1.0);
        let tl = r.build();
        let (frame, _) = tl.sample(0.0);
        assert_eq!(frame.opacity, 0.0);
        let (frame, _) = tl.sample(1.0);
        assert_eq!(frame.opacity, 1.0, "the fade reached the top");
        let (frame, _) = tl.sample(2.0);
        assert_eq!(frame.opacity, 0.0, "and then the fade out took over");
        assert_eq!(tl.duration(), 2.0);
    }

    #[test]
    fn a_step_can_start_where_it_is_told() {
        let mut r = Recipe::new();
        r.fade_in(1.0).at(0.5).rise(8.0, 0.5);
        let tl = r.build();
        let (frame, _) = tl.sample(0.5);
        assert_eq!(frame.offset[1], 8.0, "the rise starts when it was told");
        let (frame, _) = tl.sample(1.0);
        assert_eq!(frame.offset[1], 0.0, "and it has finished");
        assert_eq!(frame.opacity, 1.0, "the fade had already finished");
    }

    #[test]
    fn a_slide_in_comes_from_its_side() {
        let mut r = Recipe::new();
        r.slide_in(Direction::Left, 20.0, 1.0);
        let tl = r.build();
        let (frame, _) = tl.sample(0.0);
        assert_eq!(frame.offset[0], -20.0);
        let (frame, _) = tl.sample(1.0);
        assert_eq!(frame.offset[0], 0.0);
    }

    #[test]
    fn a_slide_up_comes_from_above() {
        let mut r = Recipe::new();
        r.slide_in(Direction::Up, 12.0, 1.0);
        let tl = r.build();
        let (frame, _) = tl.sample(0.0);
        assert_eq!(frame.offset[1], -12.0);
    }

    #[test]
    fn a_pop_in_grows_on_both_axes() {
        let mut r = Recipe::new();
        r.pop_in(0.5, 1.0);
        let tl = r.build();
        let (frame, _) = tl.sample(0.0);
        assert_eq!(frame.scale, [0.5, 0.5]);
        let (frame, _) = tl.sample(1.0);
        assert_eq!(frame.scale, [1.0, 1.0]);
    }

    #[test]
    fn a_blur_in_sharpens() {
        let mut r = Recipe::new();
        r.blur_in(6.0, 1.0);
        let tl = r.build();
        let (frame, _) = tl.sample(0.0);
        assert_eq!(frame.blur, 6.0);
        let (frame, _) = tl.sample(1.0);
        assert_eq!(frame.blur, 0.0);
    }

    #[test]
    fn a_ring_lights_and_goes_out() {
        let mut r = Recipe::new();
        r.ring(0.0, 1.0, 0.5);
        let tl = r.build();
        let (frame, _) = tl.sample(0.5);
        assert_eq!(frame.ring, 1.0);
    }

    #[test]
    fn rounding_touches_every_corner() {
        let mut r = Recipe::new();
        r.round(8.0, 1.0);
        let tl = r.build();
        let (frame, mask) = tl.sample(1.0);
        assert_eq!(frame.corner, [8.0, 8.0, 8.0, 8.0]);
        for corner in crate::channel::Corner::ALL {
            assert!(mask.has(Channel::Corner(corner)));
        }
    }

    #[test]
    fn the_curve_can_be_chosen() {
        let mut r = Recipe::new();
        r.ease(Ease::Linear).fade_in(1.0);
        let tl = r.build();
        let (frame, _) = tl.sample(0.5);
        assert!((frame.opacity - 0.5).abs() < 1e-5, "linear halfway");
    }

    #[test]
    fn a_recipe_holds_only_the_channels_it_names() {
        let mut r = Recipe::new();
        r.fade_in(1.0);
        let tl = r.build();
        let (_, mask) = tl.sample(0.5);
        assert!(mask.has(Channel::Opacity));
        assert!(!mask.has(Channel::Blur));
        assert!(!mask.has(Channel::Tint(Channel4::R)));
    }
}
