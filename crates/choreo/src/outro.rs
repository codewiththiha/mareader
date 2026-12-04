//! What a subject does on its way out.
//!
//! An exit may be nothing, a bespoke timeline, or the entrance reversed. The
//! reversal borrows no new values: it samples the entrance backward in time.

use crate::ease::Ease;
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
    fn a_reverse_can_be_retimed_and_recured() {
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
}
