//! CBZ, CB7, and CBR comic archives: sizing, block cache, and tiles (L2).
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing
)]

mod archive;
mod cb7;
mod cbr;
mod cbz;
mod comic;
mod exif;
mod info;
mod meta;
mod open;
mod order;
mod raster;
pub mod sample;

use std::path::Path;

pub use comic::{Comic, cover, describe, series_of, sniff};
#[cfg(not(target_arch = "wasm32"))]
pub use comic::{cover_file, describe_file, series_of_file, sniff_file};
pub use meta::{Meta, rewrite, supports_write};
pub use open::{OpenComic, OpenStep, PREVIEW_THRESHOLD};

/// Maximum archive entries inspected before rejecting a hostile container.
pub const MAX_ENTRIES: usize = 50_000;
/// Maximum uncompressed bytes read for a single comic image entry.
pub const MAX_ENTRY: u64 = 128 << 20;
/// Maximum width or height accepted when decoding a comic page image.
pub const MAX_IMAGE_SIDE: u32 = 32_768;
/// Maximum decoded pixel area accepted for one comic page image.
pub const MAX_IMAGE_PIXELS: u64 = 100_000_000;
/// Maximum 7z or RAR dictionary memory allowed per coder, in kibibytes.
pub const MAX_DICT_KB: usize = 128 * 1024;

/// Supported comic archive container kinds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Kind {
    Cbz,
    Cb7,
    Cbr,
}

impl Kind {
    /// Recognises a comic container from a file name extension.
    pub fn of_name(name: &str) -> Option<Self> {
        let ext = Path::new(name).extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "cbz" => Some(Self::Cbz),
            "cb7" => Some(Self::Cb7),
            "cbr" => Some(Self::Cbr),
            _ => None,
        }
    }
}

/// Why a comic archive could not be opened.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum OpenError {
    #[error("the file isn't a readable comic archive")]
    Invalid,
    #[error("the comic archive has no readable image pages")]
    NoPages,
    #[error("the comic archive is too large to open safely")]
    TooLarge,
    #[error("the comic archive is password-protected")]
    Encrypted,
    #[error("the comic archive uses an unsupported compression method")]
    Unsupported,
}

impl OpenError {
    /// Recovery hint shown in the reader toast.
    pub fn hint(&self) -> Option<&'static str> {
        match self {
            Self::Invalid => Some("Check that the file downloaded completely."),
            Self::Encrypted => Some("Save an unlocked copy without a password."),
            Self::Unsupported => {
                Some("Repack the archive with standard ZIP, 7-Zip LZMA2, or RAR compression.")
            }
            Self::NoPages | Self::TooLarge => None,
        }
    }
}
