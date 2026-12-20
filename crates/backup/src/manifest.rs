//! What a pack says about itself, and which books it holds.
//!
//! The book-side data is the library's own types, so a pack cannot drift from
//! what the library keeps: [`Mark`], [`AiPage`], [`AiSelection`], [`Position`].

use mareader_library::{AiPage, AiSelection, ContentId, Format, Mark, Position};
use serde::{Deserialize, Serialize};

/// The manifest's file name inside the archive.
pub const MANIFEST_NAME: &str = "mareader.json";
/// The extension a pack's file carries.
pub const EXTENSION: &str = "mrbk";
/// The `kind` every manifest carries; anything else is not a pack.
pub const KIND: &str = "mareader.backup";
/// The manifest shape this build writes and the oldest it reads.
pub const VERSION: u32 = 1;

/// A pack's table of contents.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Manifest {
    /// Always [`KIND`]; the test that tells a pack from any other zip.
    pub kind: String,
    /// [`VERSION`] as written.
    pub version: u32,
    /// When the pack was written, in wall milliseconds.
    #[serde(default)]
    pub created_ms: u64,
    /// The app that wrote it, for a bug report to name it.
    #[serde(default)]
    pub app: String,
    pub books: Vec<PackBook>,
}

impl Manifest {
    /// A manifest for `books`, written now, at this version.
    pub fn new(books: Vec<PackBook>, created_ms: u64) -> Self {
        Self {
            kind: KIND.to_owned(),
            version: VERSION,
            created_ms,
            app: format!("mareader {}", env!("CARGO_PKG_VERSION")),
            books,
        }
    }

    /// Whether this is a pack this build can read.
    pub fn readable(&self) -> bool {
        self.kind == KIND && self.version <= VERSION
    }
}

/// One book in a pack: which content, which file, and what else came along.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackBook {
    /// The file's content, so a restored pack meets the right library row.
    pub content: ContentId,
    pub format: Format,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    /// The shelves it sat on, outermost first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shelves: Vec<String>,
    /// Its entry inside the archive; [`pack`](crate::pack) sets this.
    pub file: String,
    /// The file's length, so a short archive is caught before it half-lands.
    pub size: u64,
    /// Only what the reader asked to carry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extras: Option<Extras>,
}

/// Everything about a book that is not in its file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Extras {
    /// Highlights, notes, bookmarks and explained words, in one list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<Mark>,
    /// Pages the AI summarized, translated or simplified.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ai_pages: Vec<AiPage>,
    /// Answers saved beside their selection.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ai_selections: Vec<AiSelection>,
    /// Where the reader had got to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<Position>,
}

impl Extras {
    /// Nothing ticked, nothing to carry.
    pub fn is_empty(&self) -> bool {
        self.marks.is_empty()
            && self.ai_pages.is_empty()
            && self.ai_selections.is_empty()
            && self.place.is_none()
    }
}
