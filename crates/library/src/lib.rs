//! The library as data (L1): books, positions, pure rules; see
//! `docs/library.md`.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing
)]

mod absorb;
mod ai_pages;
mod ai_selections;
mod arrange;
mod book;
mod catalog_metadata;
mod clock;
pub mod conflict;
pub mod disk;
mod extra;
mod file_meta;
mod folder;
pub mod gate;
pub mod ground;
mod holding;
mod id;
mod key;
pub mod ledger;
mod legacy;
mod library;
mod link;
mod marks;
mod merge;
pub mod moves;
pub mod picks;
mod query;
mod records;
mod relink;
mod removal;
pub mod run;
pub mod screen;
mod shelves;
#[cfg_attr(target_arch = "wasm32", path = "store_none.rs")]
pub mod store;
mod study_words;
mod tracked;
mod tree;
mod view;
mod words;

pub use absorb::Absorbed;
pub use ai_pages::{AiPage, AiTask, NewAiPage, PageSpan};
pub use ai_selections::{AiSelection, NewAiSelection};
pub use arrange::Item;
pub use book::{
    Book, Design, FileStamp, Format, Location, Origin, Position, SpinePosition, State,
    display_title,
};
pub use catalog_metadata::{CatalogMetadata, series_index_number, series_index_text};
pub use clock::{Clock, Field, Stamp};
pub use conflict::{Arrival, Entry, Level, Placement};
pub use extra::Extra;
pub use file_meta::{Embedded, MetaField, carries, convertible, embedded, left_out, writable};
pub use folder::{
    Folder, Found, MIN_SIZE_MAX, MIN_SIZE_STEP, Mode, Options, Rungs, Tombstone, dir_of_rung,
    parent_key,
};
pub use holding::Holding;
pub use id::{
    AiPageId, AiSelectionId, BookId, ContentId, DeviceId, FolderId, LinkId, MarkId, ShelfId,
    SightingId, WordId,
};
pub use ledger::{Held, Recovered};
pub use library::{Dirty, Library, Measure, Opened};
pub use link::{Link, LinkTo};
pub use marks::{Gloss, Mark, MarkKind, NewMark, Pen, Spot, Style};
pub use merge::Merge;
pub use moves::{Departure, Move, MoveAsk, Moved};
pub use picks::{Pick, PickAction, Picks};
pub use query::{Hit, Query, SUGGEST_LIMIT, Suggestion, Target};
pub use records::{Changes, Kind, Row};
pub use relink::RelinkError;
pub use removal::{Data, Receipt, Removing};
pub use run::{Asked, Copied, Fold, Landed, MergeAsk, Plan, Planned};
pub use shelves::{Membership, NAME_MAX, Shelf, ShelfError, ShelfKind, ShelfRemoved, ShelfWatch};
pub use study_words::{
    Cap, CapMode, LearnedBy, MeaningBy, NewWord, RecallAnswer, RecallHistory, RecallSession,
    WordSighting, WordState, WordStatus,
};
pub use tree::Duplicated;
pub use view::{COLUMNS_MAX, COLUMNS_MIN, CoverFit, Home, Layout, SortKey, View, natural};
pub use words::{free_name, human_age, human_size, plural, same_name, stem};

#[cfg(test)]
mod tests;
