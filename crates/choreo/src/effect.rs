//! The named effects the engine ships with.
//!
//! An effect is a recipe that is already written. Each one bakes a
//! [`Timeline`], which is plain data: an effect can be inspected, stored,
//! adjusted and shared, and the front end never has to know what is inside
//! it.

use crate::channel::Channel;
use crate::ease::Ease;
use crate::geometry::Direction;
use crate::recipe::Recipe;
use crate::timeline::Timeline;

/// A ready-made motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Effect {
    /// Fades in from nothing.
    FadeIn {
        /// How long it takes.
        secs: f64,
    },
    /// Fades out to nothing.
    FadeOut {
        /// How long it takes.
        secs: f64,
    },
    /// Moves the subject up into place.
    Rise {
        /// How far below its place it starts, in points.
        dist: f32,
        /// How long it takes.
        secs: f64,
    },
    /// Moves the subject in from one side.
    SlideIn {
        /// Which side it comes from.
        dir: Direction,
        /// How far out it starts, in points.
        dist: f32,
        /// How long it takes.
        secs: f64,
    },
    /// Grows the subject into place.
    PopIn {
        /// The scale it starts at.
        from: f32,
        /// How long it takes.
        secs: f64,
    },
    /// Sharpens the subject into place.
    BlurIn {
        /// The blur it starts at, in points.
        from: f32,
        /// How long it takes.
        secs: f64,
    },
    /// Lights the glow ring and puts it out again.
    GlowRing {
        /// How long it takes.
        secs: f64,
    },
    /// Wipes the highlight across.
    Sweep {
        /// How long it takes.
        secs: f64,
    },
    /// Rounds the subject's corners.
    Round {
        /// The radius it ends at, in points.
        radius: f32,
        /// How long it takes.
        secs: f64,
    },
}

impl Effect {
    /// The timeline this effect describes.
    pub fn bake(&self) -> Timeline {
        let mut r = Recipe::new();
        match *self {
            Effect::FadeIn { secs } => {
                r.fade_in(secs);
            }
            Effect::FadeOut { secs } => {
                r.fade_out(secs);
            }
            Effect::Rise { dist, secs } => {
                r.rise(dist, secs);
            }
            Effect::SlideIn { dir, dist, secs } => {
                r.slide_in(dir, dist, secs);
            }
            Effect::PopIn { from, secs } => {
                r.pop_in(from, secs);
            }
            Effect::BlurIn { from, secs } => {
                r.blur_in(from, secs);
            }
            Effect::GlowRing { secs } => {
                r.ring(0.0, 1.0, secs);
            }
            Effect::Sweep { secs } => {
                r.sweep(secs);
            }
            Effect::Round { radius, secs } => {
                r.round(radius, secs);
            }
        }
        r.build()
    }

    /// How long the effect runs.
    pub fn duration(&self) -> f64 {
        match *self {
            Effect::FadeIn { secs }
            | Effect::FadeOut { secs }
            | Effect::Rise { secs, .. }
            | Effect::SlideIn { secs, .. }
            | Effect::PopIn { secs, .. }
            | Effect::BlurIn { secs, .. }
            | Effect::GlowRing { secs }
            | Effect::Sweep { secs }
            | Effect::Round { secs, .. } => secs,
        }
    }

    /// The channels the effect drives.
    pub fn channels(&self) -> Vec<Channel> {
        self.bake().channels().collect()
    }
}

/// The ease the shipped effects use.
pub const DEFAULT_EASE: Ease = Ease::Out;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_effect_bakes_a_timeline_that_runs_for_its_own_time() {
        let effects = [
            Effect::FadeIn { secs: 0.3 },
            Effect::FadeOut { secs: 0.3 },
            Effect::Rise {
                dist: 8.0,
                secs: 0.3,
            },
            Effect::SlideIn {
                dir: Direction::Left,
                dist: 20.0,
                secs: 0.3,
            },
            Effect::PopIn {
                from: 0.8,
                secs: 0.3,
            },
            Effect::BlurIn {
                from: 4.0,
                secs: 0.3,
            },
            Effect::GlowRing { secs: 0.3 },
            Effect::Sweep { secs: 0.3 },
            Effect::Round {
                radius: 8.0,
                secs: 0.3,
            },
        ];
        for effect in effects {
            let tl = effect.bake();
            assert!(!tl.is_empty(), "{effect:?} drives something");
            assert_eq!(tl.duration(), 0.3, "{effect:?} runs for its time");
        }
    }

    #[test]
    fn a_fade_in_starts_invisible_and_ends_opaque() {
        let tl = Effect::FadeIn { secs: 1.0 }.bake();
        let (frame, _) = tl.sample(0.0);
        assert_eq!(frame.opacity, 0.0);
        let (frame, _) = tl.sample(1.0);
        assert_eq!(frame.opacity, 1.0);
    }

    #[test]
    fn a_glow_ring_lights_up() {
        let tl = Effect::GlowRing { secs: 1.0 }.bake();
        let (frame, _) = tl.sample(1.0);
        assert_eq!(frame.ring, 1.0);
        assert!(tl.channels().any(|c| c == Channel::Ring));
    }

    #[test]
    fn a_sweep_wipes_across() {
        let tl = Effect::Sweep { secs: 1.0 }.bake();
        let (frame, _) = tl.sample(0.0);
        assert_eq!(frame.sweep, 0.0);
        let (frame, _) = tl.sample(1.0);
        assert_eq!(frame.sweep, 1.0);
    }

    #[test]
    fn a_slide_comes_from_the_side_it_names() {
        let tl = Effect::SlideIn {
            dir: Direction::Right,
            dist: 20.0,
            secs: 1.0,
        }
        .bake();
        let (frame, _) = tl.sample(0.0);
        assert_eq!(frame.offset[0], 20.0);
    }

    #[test]
    fn an_effect_says_which_channels_it_drives() {
        let channels = Effect::PopIn {
            from: 0.5,
            secs: 0.3,
        }
        .channels();
        assert!(channels.contains(&Channel::Scale(crate::channel::Axis::X)));
        assert!(channels.contains(&Channel::Scale(crate::channel::Axis::Y)));
        assert!(!channels.contains(&Channel::Opacity));
    }
}
