//! The life of a subject: an entrance, an idle, and an exit.
//!
//! The exit is bespoke, nothing, or the entrance reversed; a bespoke timeline
//! only overrides the channels it names.

use crate::frame::Frame;
use crate::idle::Idle;
use crate::intro::{IntroSpec, intro_frame};
use crate::outro::{Outro, Reverse};
use crate::timeline::Timeline;

/// How a subject appears.
///
/// The spring's spec is much larger than `None` and is kept inline all the
/// same: L0 may not reach for the heap, and a boxed spec would cost `Copy`.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Entrance {
    /// It was never told to appear.
    #[default]
    None,
    /// A staggered spring, in `slot` of its group.
    Spring {
        /// The spring's shape.
        spec: IntroSpec,
        /// Which slot of the group this subject is.
        slot: usize,
    },
}

/// The outro a new [`Life`] starts with.
///
/// Off unless the crate's `auto-outro` feature is on: then an entrance alone
/// implies a reversed exit. A life may always override this for itself.
#[cfg(feature = "auto-outro")]
pub const DEFAULT_OUTRO: Outro = Outro::Auto(Reverse {
    duration: None,
    ease: crate::ease::Ease::Linear,
});
/// The outro a new [`Life`] starts with: none, unless `auto-outro` is on.
#[cfg(not(feature = "auto-outro"))]
pub const DEFAULT_OUTRO: Outro = Outro::None;

/// Whether an entrance alone implies a reversed exit in this build.
pub const AUTO_OUTRO: bool = cfg!(feature = "auto-outro");

/// How far into its entrance a subject had got when it was let go.
///
/// Held to the entrance's span: past it the subject has landed, and an exit
/// starts from there, never from however long it stood. Every exit asks here.
pub fn reached(opened: f64, now: f64, span: f32) -> f32 {
    ((now - opened).max(0.0) as f32).min(span)
}

/// The life of a subject.
///
/// The subject appears at [`Life::enter_at`] and leaves at
/// [`Life::begin_exit`]; both are told, never guessed.
#[derive(Clone, Debug, PartialEq)]
pub struct Life {
    entrance: Entrance,
    intro: Option<Timeline>,
    idle: Idle,
    outro: Outro,
    entered: f64,
    exit_started: Option<f64>,
}

impl Default for Life {
    fn default() -> Self {
        Life {
            entrance: Entrance::None,
            intro: None,
            idle: Idle::None,
            outro: DEFAULT_OUTRO,
            entered: 0.0,
            exit_started: None,
        }
    }
}

impl Life {
    /// A life with nothing in it.
    pub fn new() -> Self {
        Life::default()
    }

    /// Gives the subject an entrance.
    pub fn with_intro(&mut self, intro: Timeline) -> &mut Self {
        self.intro = Some(intro);
        self
    }

    /// Gives the subject a staggered spring entrance.
    ///
    /// The spring is the same one the satellites use, so a group of subjects
    /// may share one feel.
    pub fn with_spring(&mut self, spec: IntroSpec, slot: usize) -> &mut Self {
        self.entrance = Entrance::Spring { spec, slot };
        self
    }

    /// Gives the subject something to do while it waits.
    pub fn with_idle(&mut self, idle: Idle) -> &mut Self {
        self.idle = idle;
        self
    }

    /// Gives the subject a bespoke exit timeline.
    pub fn with_outro(&mut self, outro: Timeline) -> &mut Self {
        self.outro = Outro::Only(outro);
        self
    }

    /// Gives the subject an automatic exit: its entrance, reversed.
    pub fn with_auto_outro(&mut self, reverse: Reverse) -> &mut Self {
        self.outro = Outro::Auto(reverse);
        self
    }

    /// Takes the exit away: the subject vanishes at once when it leaves.
    pub fn no_outro(&mut self) -> &mut Self {
        self.outro = Outro::None;
        self
    }

    /// Sets the whole exit policy at once.
    pub fn with_outro_policy(&mut self, outro: Outro) -> &mut Self {
        self.outro = outro;
        self
    }

    /// Says when the subject appeared.
    pub fn enter_at(&mut self, now: f64) -> &mut Self {
        self.entered = now;
        self
    }

    /// Says when the subject began to leave.
    ///
    /// Calling this twice keeps the first time, so a caller may report a
    /// repeated close without restarting the exit.
    pub fn begin_exit(&mut self, now: f64) -> &mut Self {
        if self.exit_started.is_none() {
            self.exit_started = Some(now);
        }
        self
    }

    /// When the subject began to leave, if it has.
    pub fn exit_started(&self) -> Option<f64> {
        self.exit_started
    }

    /// Whether the subject is on its way out.
    pub fn exiting(&self) -> bool {
        self.exit_started.is_some()
    }

    /// Whether the subject has an entrance at all.
    pub fn has_entrance(&self) -> bool {
        match self.entrance {
            Entrance::Spring { .. } => true,
            Entrance::None => self.intro.is_some(),
        }
    }

    /// Whether the entrance is still running at `now`.
    pub fn intro_running(&self, now: f64) -> bool {
        match self.entrance {
            Entrance::Spring { spec, slot } => {
                (now - self.entered) < f64::from(spec.total_span(slot + 1))
            }
            Entrance::None => match &self.intro {
                Some(intro) => (now - self.entered) < intro.duration(),
                None => false,
            },
        }
    }

    /// Whether the exit is still running at `now`.
    pub fn outro_running(&self, now: f64) -> bool {
        match self.exit_started {
            Some(start) => (now - start) < self.outro_duration(),
            None => false,
        }
    }

    /// Whether the subject has finished leaving by `now`.
    pub fn finished(&self, now: f64) -> bool {
        match self.exit_started {
            Some(start) => (now - start) >= self.outro_duration(),
            None => false,
        }
    }

    /// How long the entrance runs, in seconds.
    fn entrance_span(&self) -> f64 {
        match self.entrance {
            Entrance::Spring { spec, slot } => f64::from(spec.total_span(slot + 1)),
            Entrance::None => self.intro.as_ref().map_or(0.0, Timeline::duration),
        }
    }

    /// How long the exit runs, in seconds.
    fn outro_duration(&self) -> f64 {
        match &self.outro {
            Outro::Only(outro) => outro.duration(),
            Outro::Auto(reverse) if self.has_entrance() => {
                f64::from(reverse.span(self.exit_from()))
            }
            _ => 0.0,
        }
    }

    /// The entrance time the exit reverses out of.
    ///
    /// An entrance cut short leaves from where it reached, so the exit is only
    /// as long as the part that actually played.
    fn exit_from(&self) -> f32 {
        let span = self.entrance_span();
        match self.exit_started {
            Some(start) => reached(self.entered, start, span as f32),
            None => span as f32,
        }
    }

    /// The frame at `now`.
    pub fn sample(&self, now: f64) -> Frame {
        let mut frame = self.entrance_frame(now);
        if let (Outro::Only(outro), Some(start)) = (&self.outro, self.exit_started) {
            let (exit, mask) = outro.sample((now - start).max(0.0));
            frame = frame.overlay(exit, mask);
        }
        let weight = frame.opacity.clamp(0.0, 1.0);
        frame.layered(self.idle.at(now).scaled_by(weight))
    }

    /// The entrance's frame alone, stopped where the exit found it.
    ///
    /// An automatic exit runs this same entrance backward from where it was,
    /// so the subject leaves the way it came without a jump.
    fn entrance_frame(&self, now: f64) -> Frame {
        let elapsed = (now - self.entered).max(0.0);
        let mut at = match self.exit_started {
            Some(start) => (start - self.entered).clamp(0.0, elapsed),
            None => elapsed,
        };
        if let (Outro::Auto(reverse), Some(start)) = (&self.outro, self.exit_started) {
            let from = self.exit_from();
            at = f64::from(reverse.source_time((now - start) as f32, from, from));
        }
        match self.entrance {
            Entrance::Spring { spec, slot } => {
                let (frame, _) = intro_frame(at as f32, slot, spec);
                frame
            }
            Entrance::None => match &self.intro {
                Some(intro) => {
                    let (entrance, mask) = intro.sample(at);
                    Frame::IDENTITY.overlay(entrance, mask)
                }
                None => Frame::IDENTITY,
            },
        }
    }

    /// The entrance, if there is one.
    pub fn intro(&self) -> Option<&Timeline> {
        self.intro.as_ref()
    }

    /// The bespoke exit timeline, if one was set.
    pub fn outro(&self) -> Option<&Timeline> {
        match &self.outro {
            Outro::Only(outro) => Some(outro),
            _ => None,
        }
    }

    /// The whole exit policy.
    pub fn outro_policy(&self) -> &Outro {
        &self.outro
    }

    /// The idle motion.
    pub fn idle(&self) -> Idle {
        self.idle
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::effect::Effect;
    use crate::idle::DriftSpec;
    use crate::intro::IntroSpec;
    use crate::recipe::Recipe;

    fn entrance() -> Timeline {
        let mut r = Recipe::new();
        r.fade_in(1.0).pop_in(0.5, 1.0);
        r.build()
    }

    fn exit() -> Timeline {
        let mut r = Recipe::new();
        r.fade_out(0.5).rise(-10.0, 0.5);
        r.build()
    }

    #[test]
    fn a_subject_with_nothing_in_it_does_nothing() {
        let life = Life::new();
        assert_eq!(life.sample(0.0), Frame::IDENTITY);
        assert!(!life.exiting());
        assert!(!life.finished(0.0));
    }

    #[test]
    fn an_entrance_plays_when_the_subject_appears() {
        let mut life = Life::new();
        life.with_intro(entrance()).enter_at(10.0);
        let frame = life.sample(10.0);
        assert_eq!(frame.opacity, 0.0);
        let frame = life.sample(11.0);
        assert_eq!(frame.opacity, 1.0);
    }

    #[test]
    fn an_entrance_that_began_earlier_is_already_under_way() {
        let mut life = Life::new();
        life.with_intro(entrance()).enter_at(10.0);
        let frame = life.sample(10.5);
        assert!(frame.opacity > 0.0 && frame.opacity < 1.0);
    }

    #[test]
    fn an_exit_composes_over_the_settled_entrance() {
        let mut life = Life::new();
        life.with_intro(entrance()).with_outro(exit()).enter_at(0.0);
        life.begin_exit(2.0);
        let frame = life.sample(2.25);
        assert!(frame.opacity < 1.0, "the exit faded it");
        assert_eq!(frame.scale, [1.0, 1.0], "the entrance's scale is untouched");
    }

    #[test]
    fn an_exit_leaves_the_entrance_alone_until_it_starts() {
        let mut life = Life::new();
        life.with_intro(entrance()).with_outro(exit()).enter_at(0.0);
        let frame = life.sample(1.0);
        assert_eq!(frame.opacity, 1.0);
    }

    #[test]
    fn an_exit_finishes_when_its_timeline_does() {
        let mut life = Life::new();
        life.with_outro(exit()).enter_at(0.0);
        life.begin_exit(5.0);
        assert!(!life.finished(5.0));
        assert!(life.finished(5.5));
    }

    #[test]
    fn a_subject_with_no_exit_is_finished_once_it_leaves() {
        let mut life = Life::new();
        life.enter_at(0.0);
        life.begin_exit(5.0);
        assert!(life.finished(5.0));
    }

    #[test]
    fn a_late_exit_leaves_from_the_entrance_span() {
        let span = IntroSpec::SATELLITE.total_span(1);
        assert_eq!(reached(0.0, 5.0, span), span, "stood long: it has landed");
        assert_eq!(reached(10.0, 10.0, span), 0.0, "left before it arrived");
        let half = reached(0.0, f64::from(span) / 2.0, span);
        assert!((half - span / 2.0).abs() < 1e-6, "half wound: {half}");
    }

    #[test]
    fn an_entrance_alone_implies_an_exit() {
        assert!(
            matches!(DEFAULT_OUTRO, Outro::Auto(_)),
            "reversed by default"
        );
    }

    #[test]
    fn an_idle_drift_rides_on_top() {
        let mut life = Life::new();
        life.with_idle(Idle::Drift {
            spec: DriftSpec::SATELLITE,
            seed: 3,
        });
        life.enter_at(0.0);
        let frame = life.sample(1.3);
        assert!(frame.offset[0].abs() > 0.0 || frame.offset[1].abs() > 0.0);
    }

    #[test]
    fn a_hidden_subject_does_not_drift() {
        let mut life = Life::new();
        life.with_intro(entrance())
            .with_idle(Idle::Drift {
                spec: DriftSpec::SATELLITE,
                seed: 3,
            })
            .enter_at(0.0);
        let frame = life.sample(0.0);
        assert_eq!(frame.offset, [0.0, 0.0], "nothing to see, nothing to drift");
    }

    #[test]
    fn asking_to_leave_twice_keeps_the_first_time() {
        let mut life = Life::new();
        life.with_outro(exit()).enter_at(0.0);
        life.begin_exit(5.0);
        life.begin_exit(9.0);
        assert_eq!(life.exit_started(), Some(5.0));
    }

    #[test]
    fn the_entrance_and_exit_are_readable() {
        let mut life = Life::new();
        life.with_intro(entrance()).with_outro(exit());
        assert!(life.intro().is_some());
        assert!(life.outro().is_some());
        assert_eq!(life.idle(), Idle::None);
    }

    #[test]
    fn a_named_effect_can_be_an_entrance() {
        let mut life = Life::new();
        life.with_intro(Effect::FadeIn { secs: 0.5 }.bake())
            .enter_at(0.0);
        let frame = life.sample(0.0);
        assert_eq!(frame.opacity, 0.0);
        assert!(life.sample(0.5).opacity >= 1.0);
    }

    #[test]
    fn the_entrance_stops_where_it_was_when_the_exit_began() {
        let mut life = Life::new();
        life.with_intro(entrance()).with_outro(exit()).enter_at(0.0);
        life.begin_exit(0.1);
        let frame = life.sample(0.2);
        let (stopped, _) = entrance().sample(0.1);
        assert_eq!(frame.scale, stopped.scale, "the entrance stopped");
        assert!(frame.opacity < 1.0, "the exit is fading it");
    }

    #[test]
    fn an_auto_outro_reverses_a_spring_entrance() {
        let spec = IntroSpec::MENU;
        let mut life = Life::new();
        life.with_spring(spec, 0)
            .with_auto_outro(Reverse::default())
            .enter_at(0.0);
        life.begin_exit(1.0);
        let start = life.sample(1.0);
        assert_eq!(start.scale[0], 1.0, "it leaves from rest");
        assert!(life.outro_running(1.1), "the exit is under way");
        let end = life.sample(1.0 + f64::from(spec.duration));
        assert_eq!(end.scale[0], spec.from_scale, "back to the spawn size");
        assert_eq!(end.opacity, 0.0, "and faded out");
        assert!(life.finished(1.0 + f64::from(spec.duration)), "it is gone");
    }

    #[test]
    fn an_auto_outro_reverses_a_timeline_entrance() {
        let mut life = Life::new();
        life.with_intro(entrance())
            .with_auto_outro(Reverse::default())
            .enter_at(0.0);
        life.begin_exit(2.0);
        let start = life.sample(2.0);
        assert_eq!(start.opacity, 1.0, "it leaves from rest");
        assert_eq!(start.scale[0], 1.0);
        let end = life.sample(3.0);
        assert!(end.opacity < 0.01, "back to the fade's start: {end:?}");
        assert!((end.scale[0] - 0.5).abs() < 1e-4, "back to the pop's start");
    }

    #[test]
    fn an_auto_outro_mirrors_the_entrance_exactly() {
        let spec = IntroSpec::MENU;
        let mut life = Life::new();
        life.with_spring(spec, 0)
            .with_auto_outro(Reverse::default())
            .enter_at(0.0);
        life.begin_exit(1.0);
        for i in 1..28 {
            let e = f64::from(spec.duration) * f64::from(i) / 28.0;
            let out = life.sample(1.0 + e);
            let (back, _) = intro_frame(spec.duration - e as f32, 0, spec);
            assert!(
                (out.scale[0] - back.scale[0]).abs() < 1e-3,
                "the exit mirrors the entrance at {e}"
            );
        }
    }

    #[test]
    fn an_auto_outro_can_be_retimed() {
        let mut life = Life::new();
        life.with_spring(IntroSpec::MENU, 0)
            .with_auto_outro(Reverse::new().lasting(0.5))
            .enter_at(0.0);
        life.begin_exit(1.0);
        assert!(life.outro_running(1.4), "a longer exit still runs");
        assert!(!life.finished(1.4));
        assert!(life.finished(1.5), "it ends at its own pace");
    }

    #[test]
    fn an_auto_outro_does_not_jump_on_a_mid_flight_exit() {
        let spec = IntroSpec::MENU;
        let mut life = Life::new();
        life.with_spring(spec, 0)
            .with_auto_outro(Reverse::default())
            .enter_at(0.0);
        life.begin_exit(0.1);
        let out = life.sample(0.1);
        let (was, _) = intro_frame(0.1, 0, spec);
        assert!(
            (out.scale[0] - was.scale[0]).abs() < 1e-4,
            "it leaves from where it was, not from rest"
        );
    }

    #[test]
    fn an_auto_outro_is_only_as_long_as_the_entrance_that_played() {
        let spec = IntroSpec::MENU;
        let cut = f64::from(spec.duration) * 0.4;
        let mut life = Life::new();
        life.with_spring(spec, 0)
            .with_auto_outro(Reverse::default())
            .enter_at(0.0);
        life.begin_exit(cut);
        assert!(life.outro_running(cut), "the exit begins at once");
        let end = cut * 2.0 + 0.01;
        assert!(life.finished(end), "40% in means 40% out, not a full span");
        let (gone, _) = intro_frame(0.0, 0, spec);
        assert_eq!(life.sample(end).scale, gone.scale, "it ends gone");
    }

    #[test]
    fn an_auto_outro_can_be_disabled() {
        let mut life = Life::new();
        life.with_spring(IntroSpec::MENU, 0)
            .with_auto_outro(Reverse::default())
            .no_outro()
            .enter_at(0.0);
        life.begin_exit(1.0);
        assert_eq!(life.outro_policy(), &Outro::None);
        assert!(life.finished(1.0), "no exit to play: it vanishes");
    }

    #[test]
    fn an_auto_outro_can_be_replaced_by_a_bespoke_one() {
        let mut life = Life::new();
        life.with_spring(IntroSpec::MENU, 0)
            .with_auto_outro(Reverse::default())
            .with_outro(exit())
            .enter_at(0.0);
        life.begin_exit(1.0);
        assert!(life.outro().is_some(), "the bespoke timeline wins");
        assert!(life.finished(1.5), "it runs the bespoke exit's length");
    }

    #[test]
    fn an_auto_outro_with_no_entrance_finishes_at_once() {
        let mut life = Life::new();
        life.with_auto_outro(Reverse::default()).enter_at(0.0);
        life.begin_exit(5.0);
        assert!(life.finished(5.0), "nothing to reverse");
    }

    #[test]
    fn a_new_life_takes_the_crate_default_outro() {
        let life = Life::new();
        assert_eq!(life.outro_policy(), &DEFAULT_OUTRO);
    }
}
