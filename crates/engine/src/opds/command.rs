//! What scripts and buttons ask the online catalogs to do.

use mareader_settings::Catalog;

use super::PublicationMeta;

/// One online-library act.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Saves a new catalog.
    AddCatalog(Catalog),
    /// Saves changes to the catalog this one names.
    EditCatalog(Catalog),
    /// Removes the catalog with this id.
    RemoveCatalog(String),
    /// Switches one catalog's automatic downloads.
    SetAutoDownload {
        /// Catalog to switch.
        id: String,
        /// Whether it should download on its own.
        on: bool,
    },
    /// Adds the built-in catalog with this preset id.
    AddPopular(String),
    /// Puts the catalogs in this order, by id.
    ReorderCatalogs(Vec<String>),
    /// Checks one catalog for new publications now.
    SyncNow(String),
    /// Opens the online library sheet.
    ShowCatalogs,
    /// Opens one catalog's shelves.
    Browse(String),
    /// Opens one feed address inside the catalog being browsed.
    OpenUrl {
        /// Absolute or relative feed address.
        url: String,
    },
    /// Searches the whole catalog being browsed for this text.
    Search(String),
    /// Opens one publication's page inside the feed being browsed.
    OpenPublication {
        /// Stable entry identity in the open feed.
        key: String,
    },
    /// Fetches one feed into the session cache.
    FetchFeed {
        /// The catalog whose credentials may be needed.
        catalog: Catalog,
        /// Absolute feed address to read.
        url: String,
    },
    /// Downloads one publication into the library.
    Download {
        /// Catalog the publication came from.
        catalog: String,
        /// Stable entry identity.
        key: String,
        /// Display title.
        title: String,
        /// Absolute download address.
        url: String,
        /// Media type the feed gave the link, when it gave one.
        kind: String,
        /// The record the feed advertises for this publication.
        meta: Box<PublicationMeta>,
        /// Last-change text, when the feed gave one.
        updated: String,
    },
    /// Cancels one publication download, by its pill's cross.
    CancelDownload {
        /// Catalog the publication came from.
        id: String,
        /// Stable entry identity.
        key: String,
    },
    /// Cancels every download still going.
    CancelDownloads,
}
