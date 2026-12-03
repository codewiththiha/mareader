//! Keyframe motion for any shape or surface (L0).
//!
//! Pure: no toolkit, no clock, no threads. Every entry point takes the time
//! to sample at, so the engine stays wasm-clean and testable.
//!
//! A timeline holds one track per channel; a track holds keys; sampling gives
//! a frame of every channel at once. The front end decides what a channel
//! means for its own surface, so the same motion drives a card, a chip or a
//! page.
//!
//! Three things sit on top of the timeline:
//!
//! - a [`Recipe`], which builds a timeline of one's own, and the
//!   [`Effect`]s that ship ready-made;
//! - a [`Life`], which plays an entrance, an idle and an exit, each optional;
//! - a [`Follow`], which chases a target and can be given a new one while it
//!   is still moving.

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
mod ease;
mod effect;
mod follow;
mod frame;
mod geometry;
mod idle;
mod intro;
mod recipe;
mod shape;
mod timeline;
mod track;
mod transform;

pub use anchor::Anchor;
pub use channel::{Axis, Channel, Channel4, Corner};
pub use ease::Ease;
pub use effect::{Effect, DEFAULT_EASE};
pub use follow::{Follow, Mode};
pub use frame::{Frame, Mask};
pub use geometry::{Box2, Direction, Quad};
pub use idle::{drift, DriftSpec, Idle};
pub use intro::{intro_frame, IntroSpec};
pub use recipe::Recipe;
pub use shape::{Rounding, Shape};
pub use timeline::Timeline;
pub use track::{Key, Track};
pub use transform::Subject;
