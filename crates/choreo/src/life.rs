//! The life of a subject: an entrance, an idle, and an exit.
//!
//! The exit composes over the settled entrance: a timeline only overrides
//! the channels it names.

use crate::frame::Frame;
use crate::idle::Idle;
use crate::intro::{IntroSpec, intro_frame};
use crate::timeline::Timeline;

/// How a subject appears.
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

/// The life of a subject.
///
/// The subject appears at [`Life::enter_at`] and leaves at
/// [`Life::begin_exit`]; both are told, never guessed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Life {
    entrance: Entrance,
    intro: Option<Timeline>,
    idle: Idle,
    outro: Option<Timeline>,
    entered: f64,
    exit_started: Option<f64>,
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

    /// Gives the subject an exit.
    pub fn with_outro(&mut self, outro: Timeline) -> &mut Self {
        self.outro = Some(outro);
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
        match (self.outro.as_ref(), self.exit_started) {
            (Some(outro), Some(start)) => (now - start) < outro.duration(),
            _ => false,
        }
    }

    /// Whether the subject has finished leaving by `now`.
    pub fn finished(&self, now: f64) -> bool {
        match (self.outro.as_ref(), self.exit_started) {
            (Some(outro), Some(start)) => (now - start) >= outro.duration(),
            (None, Some(_)) => true,
            _ => false,
        }
    }

    /// The frame at `now`.
    pub fn sample(&self, now: f64) -> Frame {
        let mut frame = self.entrance_frame(now);
        if let (Some(outro), Some(start)) = (&self.outro, self.exit_started) {
            let (exit, mask) = outro.sample((now - start).max(0.0));
            frame = frame.overlay(exit, mask);
        }
        let weight = frame.opacity.clamp(0.0, 1.0);
        frame.layered(self.idle.at(now).scaled_by(weight))
    }

    /// The entrance's frame alone, stopped where the exit found it.
    fn entrance_frame(&self, now: f64) -> Frame {
        let elapsed = (now - self.entered).max(0.0);
        let at = match self.exit_started {
            Some(start) => (start - self.entered).clamp(0.0, elapsed),
            None => elapsed,
        };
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

    /// The exit, if there is one.
    pub fn outro(&self) -> Option<&Timeline> {
        self.outro.as_ref()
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
}
