//! Keyframe motion for any shape or surface (L0).
//!
//! Pure: no toolkit, no clock, no threads. Every entry point takes the time
//! to sample at, so the engine stays wasm-clean and testable.
//!
//! A timeline holds one track per channel; a track holds keys; sampling gives
//! a frame of every channel at once. The front end decides what a channel
//! means for its own surface, so the same motion drives a card, a chip or a
//! page.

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
mod frame;
mod geometry;
mod shape;
mod timeline;
mod track;
mod transform;

pub use anchor::Anchor;
pub use channel::{Axis, Channel, Channel4, Corner};
pub use ease::Ease;
pub use frame::{Frame, Mask};
pub use geometry::{Box2, Quad};
pub use shape::{Rounding, Shape};
pub use timeline::Timeline;
pub use track::{Key, Track};
pub use transform::Subject;
