//! What a subject does on its way out.
//!
//! An exit may be nothing, a bespoke timeline, or the entrance reversed. The
//! reversal borrows no new values: it samples the entrance backward in time.

use crate::ease::Ease;
use crate::frame::Frame;
use crate::intro::{IntroSpec, intro_frame, outro_frame_from};
use crate::timeline::Timeline;

/// How an automatic reversal is timed and eased.
///
/// `Linear` mirrors the entrance exactly, inheriting its own feel; any other
/// ease re-curves the exit. `None` duration keeps the entrance's own span.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reverse {
    /// Outro seconds; `None` keeps the entrance's own span.
    pub duration: Option<f32>,
    /// Ease over the outro's progress; `Linear` mirrors the entrance.
    pub ease: Ease,
}

impl Default for Reverse {
    fn default() -> Self {
        Reverse {
            duration: None,
            ease: Ease::Linear,
        }
    }
}

impl Reverse {
    /// A reversal that mirrors the entrance at its own pace.
    pub fn new() -> Self {
        Reverse::default()
    }

    /// Sets the outro's length in seconds.
    pub fn lasting(mut self, secs: f32) -> Self {
        self.duration = Some(secs);
        self
    }

    /// Sets the curve the exit's progress follows.
    pub fn eased(mut self, ease: Ease) -> Self {
        self.ease = ease;
        self
    }

    /// The outro's length, given the entrance's span.
    pub(crate) fn span(self, entrance: f32) -> f32 {
        self.duration.unwrap_or(entrance)
    }

    /// The source time in `[0, from]` to sample at outro `elapsed`.
    ///
    /// At zero it returns `from`; at the outro's end, zero (the entrance's
    /// start). `fallback` times the exit when no duration was set.
    pub(crate) fn source_time(self, elapsed: f32, from: f32, fallback: f32) -> f32 {
        let dur = self.duration.unwrap_or(fallback);
        if dur <= 0.0 {
            return 0.0;
        }
        let progress = (elapsed / dur).clamp(0.0, 1.0);
        from * (1.0 - self.ease.eval(progress))
    }
}

/// An opacity-only exit: the subject holds its pose and fades away.
///
/// Unlike a reversal it borrows no motion backward; every channel but the
/// fade keeps the frame it had reached, so a menu leaves without shrinking.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fade {
    /// Outro seconds; zero vanishes at once.
    pub duration: f32,
    /// Ease over the fade's progress.
    pub ease: Ease,
}

impl Default for Fade {
    fn default() -> Self {
        Fade {
            duration: 0.12,
            ease: Ease::Out,
        }
    }
}

impl Fade {
    /// A fade that holds the pose for `secs`, then is gone.
    pub fn lasting(secs: f32) -> Self {
        Fade {
            duration: secs,
            ..Fade::default()
        }
    }

    /// Sets the curve the fade's progress follows.
    pub fn eased(mut self, ease: Ease) -> Self {
        self.ease = ease;
        self
    }
}

/// The frame `elapsed` into a fade from `from`, and whether it has gone.
///
/// Only the opacity moves toward zero; the pose in `from` is held, so the
/// subject fades out where it stands instead of unwinding its entrance.
pub fn fade_frame(elapsed: f32, from: Frame, fade: Fade) -> (Frame, bool) {
    if fade.duration <= 0.0 || elapsed >= fade.duration {
        let gone = Frame {
            opacity: 0.0,
            ..from
        };
        return (gone, true);
    }
    let progress = (elapsed / fade.duration).clamp(0.0, 1.0);
    let opacity = from.opacity * (1.0 - fade.ease.eval(progress));
    (Frame { opacity, ..from }, false)
}

/// How a popup leaves, chosen live: fade, reverse its entrance, or vanish.
///
/// Production keeps the default fade; the Debug tab may pick any of these.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Exit {
    /// Hold the reached pose and drop only the opacity.
    Fade(Fade),
    /// Unwind the entrance from the pose it reached.
    Reverse(Reverse),
    /// Gone on the first frame, with nothing to play.
    Instant,
}

impl Default for Exit {
    fn default() -> Self {
        Exit::Fade(Fade::default())
    }
}

/// The frame `elapsed` into an exit from entrance time `from`, and done.
///
/// `Fade` holds the pose `from` reached; `Reverse` unwinds the entrance from
/// there; `Instant` is gone at once.
pub fn exit_frame(elapsed: f32, from: f32, spec: IntroSpec, exit: Exit) -> (Frame, bool) {
    match exit {
        Exit::Fade(fade) => {
            let (pose, _) = intro_frame(from, 0, spec);
            fade_frame(elapsed, pose, fade)
        }
        Exit::Reverse(rev) => outro_frame_from(elapsed, 0, spec, from, rev),
        Exit::Instant => (
            Frame {
                opacity: 0.0,
                ..Frame::IDENTITY
            },
            true,
        ),
    }
}

/// What a subject does when it leaves.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Outro {
    /// Vanish at once; paint your own exit if you want one.
    #[default]
    None,
    /// Reverse the entrance automatically.
    Auto(Reverse),
    /// A bespoke exit timeline.
    Only(Timeline),
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_default_reverse_mirrors_at_the_entrance_s_pace() {
        let rev = Reverse::default();
        assert_eq!(rev.span(0.3), 0.3, "no duration keeps the span");
        assert_eq!(rev.source_time(0.0, 0.3, 0.3), 0.3, "starts where it was");
        assert_eq!(rev.source_time(0.3, 0.3, 0.3), 0.0, "ends at the start");
        let mid = rev.source_time(0.15, 0.3, 0.3);
        assert!((mid - 0.15).abs() < 1e-6, "linear mirrors: {mid}");
    }

    #[test]
    fn a_reverse_can_be_retimed_and_recurved() {
        let rev = Reverse::new().lasting(0.6).eased(Ease::In);
        assert_eq!(rev.span(0.3), 0.6, "the duration wins");
        assert_eq!(rev.source_time(0.0, 0.3, 0.3), 0.3, "still starts whole");
        assert_eq!(rev.source_time(0.6, 0.3, 0.3), 0.0, "ends at the start");
        let early = rev.source_time(0.15, 0.3, 0.3);
        assert!(early > 0.15, "ease-in lingers near the start: {early}");
    }

    #[test]
    fn a_zero_length_exit_lands_at_the_start_at_once() {
        let rev = Reverse::new().lasting(0.0);
        assert_eq!(rev.source_time(0.0, 0.3, 0.3), 0.0, "nothing to play");
    }

    #[test]
    fn the_default_outro_is_to_vanish() {
        assert_eq!(Outro::default(), Outro::None);
    }

    #[test]
    fn a_fade_holds_the_pose_and_only_drops_the_opacity() {
        let pose = Frame {
            opacity: 1.0,
            scale: [0.6, 0.6],
            offset: [3.0, -4.0],
            sweep: 0.4,
            ..Frame::IDENTITY
        };
        let fade = Fade::lasting(0.2);
        let (start, done) = fade_frame(0.0, pose, fade);
        assert!(!done && start.opacity == 1.0, "it begins where it stood");
        let (mid, done) = fade_frame(0.1, pose, fade);
        assert!(!done && mid.opacity > 0.0 && mid.opacity < 1.0, "fading");
        assert_eq!(mid.scale, pose.scale, "the size is held, not unwound");
        assert_eq!(mid.offset, pose.offset, "the place is held");
        assert_eq!(mid.sweep, pose.sweep, "the box is held");
        let (end, done) = fade_frame(0.2, pose, fade);
        assert!(done && end.opacity == 0.0, "gone at the end");
        assert_eq!(end.scale, pose.scale, "still the same pose at the end");
    }

    #[test]
    fn a_fade_can_be_recurved_and_a_zero_fade_vanishes_at_once() {
        let pose = Frame::IDENTITY;
        let eased = Fade::lasting(0.2).eased(Ease::Linear);
        let (mid, _) = fade_frame(0.1, pose, eased);
        assert!((mid.opacity - 0.5).abs() < 1e-6, "linear halves: {mid:?}");
        let (gone, done) = fade_frame(0.0, pose, Fade::lasting(0.0));
        assert!(done && gone.opacity == 0.0, "no span, no wait");
    }

    #[test]
    fn a_fade_from_a_part_pose_keeps_that_part_opacity() {
        let pose = Frame {
            opacity: 0.5,
            ..Frame::IDENTITY
        };
        let (start, _) = fade_frame(0.0, pose, Fade::lasting(0.2));
        assert_eq!(start.opacity, 0.5, "it fades from where it was");
        let (mid, _) = fade_frame(0.1, pose, Fade::lasting(0.2).eased(Ease::Linear));
        assert!((mid.opacity - 0.25).abs() < 1e-6, "half of half: {mid:?}");
    }

    #[test]
    fn an_exit_defaults_to_a_fade() {
        assert_eq!(Exit::default(), Exit::Fade(Fade::default()));
    }

    #[test]
    fn a_fade_exit_holds_the_settled_pose() {
        let spec = IntroSpec::POPUP;
        let (mid, done) = exit_frame(0.06, spec.duration, spec, Exit::default());
        assert!(!done && mid.scale == [1.0, 1.0], "the pose is held");
        assert!(mid.opacity > 0.0 && mid.opacity < 1.0, "only opacity falls");
    }

    #[test]
    fn a_reverse_exit_unwinds_from_the_reached_pose() {
        let spec = IntroSpec::MENU;
        let cut = spec.duration * 0.5;
        let (start, done) = exit_frame(0.0, cut, spec, Exit::Reverse(Reverse::default()));
        let (reached, _) = intro_frame(cut, 0, spec);
        assert!(!done, "still leaving");
        assert!(
            (start.sweep - reached.sweep).abs() < 1e-5,
            "it leaves from where it got to"
        );
        let (gone, done) = exit_frame(cut, cut, spec, Exit::Reverse(Reverse::default()));
        assert!(done && gone.opacity == 0.0, "fully unwound");
    }

    #[test]
    fn an_instant_exit_is_gone_at_once() {
        let (frame, done) = exit_frame(0.0, 0.1, IntroSpec::MENU, Exit::Instant);
        assert!(done && frame.opacity == 0.0, "no exit to wait out");
    }
}
