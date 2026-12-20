//! A pack: books, their files, and what the reader added to them (L4).
//!
//! Bytes in, bytes out: the caller owns the disk, so this crate stays as
//! `wasm32`-clean as its neighbours.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing
)]

mod manifest;
mod pack;
mod restore;
mod unpack;

pub use manifest::{EXTENSION, Extras, KIND, MANIFEST_NAME, Manifest, PackBook, VERSION};
pub use pack::{MAX_BOOKS, MAX_FILE, MAX_TOTAL, PackError, PackInput, pack};
pub use restore::{Restored, restore};
pub use unpack::{PackFile, Unpacked, is_pack_name, sniff, unpack};

#[cfg(test)]
mod tests;
