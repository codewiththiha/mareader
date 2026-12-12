//! Keyframe motion for any shape or surface (L0).
//!
//! Pure: no toolkit, no clock, no threads. A timeline holds one track per
//! channel; sampling gives a frame of every channel at once.

#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing
)]

mod anchor;
mod channel;
mod curves;
mod ease;
mod effect;
mod follow;
mod frame;
mod geometry;
mod idle;
mod intro;
mod life;
mod outro;
mod recipe;
mod shape;
mod spring;
mod timeline;
mod track;
mod transform;

pub use anchor::Anchor;
pub use channel::{Axis, Channel, Channel4, Corner};
pub use curves::{
    Wave, ease_out, reveal, ring_envelope, smoothstep, span_prefix_share, stroke_sweep,
};
pub use ease::{Ease, Path};
pub use effect::{DEFAULT_EASE, Effect};
pub use follow::{BoolFollow, Follow, Mode};
pub use frame::{Frame, Mask};
pub use geometry::{Box2, Direction, Quad};
pub use idle::{DriftSpec, Idle, drift};
pub use intro::{
    Arrival, Curves, IntroSpec, intro_frame, outro_frame, outro_frame_from, outro_frame_with,
};
pub use life::{AUTO_OUTRO, DEFAULT_OUTRO, Life, reached};
pub use outro::{Exit, Fade, Outro, Reverse, exit_frame, fade_frame};
pub use recipe::Recipe;
pub use shape::{Rounding, Shape};
pub use spring::{Spring, SpringTuning};
pub use timeline::Timeline;
pub use track::{Key, Track};
pub use transform::Subject;

#[cfg(test)]
mod tests {
    /// The modules whose sampling runs on a frame.
    const EVALUATION: &[&str] = &[
        "curves.rs",
        "ease.rs",
        "follow.rs",
        "frame.rs",
        "idle.rs",
        "intro.rs",
        "life.rs",
        "outro.rs",
        "spring.rs",
        "timeline.rs",
        "track.rs",
    ];

    /// What would put a value on the heap.
    const HEAP: &[&str] = &[
        "vec![",
        "String::",
        "format!",
        ".to_string()",
        ".to_vec()",
        ".collect()",
        "Box::new",
        "Arc::new",
        "Rc::new",
    ];

    #[test]
    fn the_evaluation_path_allocates_nothing() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        for name in EVALUATION {
            let path = src.join(name);
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            assert!(!text.is_empty(), "{name}: the module must be there");
            let production = text.split("#[cfg(test)]").next().unwrap_or(&text);
            for needle in HEAP {
                assert!(
                    !production.contains(needle),
                    "{name}: {needle} would put a value on the heap"
                );
            }
        }
    }
}
