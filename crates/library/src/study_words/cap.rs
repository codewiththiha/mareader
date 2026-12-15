//! How many tries a word keeps, and which one goes past the cap.

use serde::{Deserialize, Serialize};

/// Which try a full word gives up when a new one comes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CapMode {
    /// The oldest try, whichever book it was met in.
    Oldest,
    /// The oldest try of the book holding the most, so the books even out and
    /// a word met once in a book is never emptied for one met often.
    #[default]
    Even,
}

impl CapMode {
    /// Both modes, in the order a setting lists them.
    pub const ALL: [Self; 2] = [Self::Even, Self::Oldest];

    pub fn label(self) -> &'static str {
        match self {
            Self::Oldest => "Oldest first",
            Self::Even => "Evenly, by book",
        }
    }
}

/// A word's cap: how many tries it keeps, and which go.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cap {
    /// Tries kept, one recall each, across every book.
    pub kept: usize,
    pub mode: CapMode,
}
