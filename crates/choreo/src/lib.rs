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
mod recipe;
mod shape;
mod timeline;
mod track;
mod transform;

pub use anchor::Anchor;
pub use channel::{Axis, Channel, Channel4, Corner};
pub use curves::{ease_out, ring_envelope, smoothstep, span_prefix_share, stroke_sweep};
pub use ease::Ease;
pub use effect::{DEFAULT_EASE, Effect};
pub use follow::{Follow, Mode};
pub use frame::{Frame, Mask};
pub use geometry::{Box2, Direction, Quad};
pub use idle::{DriftSpec, Idle, drift};
pub use intro::{IntroSpec, intro_frame};
pub use life::Life;
pub use recipe::Recipe;
pub use shape::{Rounding, Shape};
pub use timeline::Timeline;
pub use track::{Key, Track};
pub use transform::Subject;
