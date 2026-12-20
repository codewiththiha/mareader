//! App-owned metadata that need not fit inside a book's file.

use serde::{Deserialize, Serialize};

use crate::clock::Stamp;

pub(crate) const CATALOG_METADATA_KEY: &str = "catalog_metadata";

#[derive(Serialize)]
struct StampedMetadata<'a> {
    #[serde(rename = "v")]
    value: &'a CatalogMetadata,
    #[serde(rename = "t")]
    stamp: String,
}

pub(crate) fn stamped_value(
    metadata: &CatalogMetadata,
    at: Stamp,
) -> Result<serde_json::Value, serde_json::Error> {
    serde_json::to_value(StampedMetadata {
        value: metadata,
        stamp: at.into(),
    })
}

/// Metadata kept with a library book, including fields its file cannot carry.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct CatalogMetadata {
    pub subtitle: Option<String>,
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub published: Option<String>,
    pub isbn: Option<String>,
    pub identifier: Option<String>,
    pub subjects: Vec<String>,
    pub tags: Vec<String>,
    pub description: Option<String>,
    pub series: Option<String>,
    pub series_index: Option<String>,
    pub series_total: Option<u32>,
    pub cover_image_url: Option<String>,
}

impl CatalogMetadata {
    /// Whether no app-owned fields have been set.
    pub fn is_empty(&self) -> bool {
        self.subtitle.is_none()
            && self.language.is_none()
            && self.publisher.is_none()
            && self.published.is_none()
            && self.isbn.is_none()
            && self.identifier.is_none()
            && self.subjects.is_empty()
            && self.tags.is_empty()
            && self.description.is_none()
            && self.series.is_none()
            && self.series_index.is_none()
            && self.series_total.is_none()
            && self.cover_image_url.is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::CatalogMetadata;
    use crate::tests::support::opened;
    use crate::{DeviceId, Format, Library, Merge};

    #[test]
    fn missing_fields_in_older_catalog_payloads_default_cleanly() {
        let parsed: Result<CatalogMetadata, _> = serde_json::from_str(r#"{"publisher":"House"}"#);
        assert!(parsed.is_ok_and(|meta| meta.publisher == Some("House".into())));
    }

    #[test]
    fn default_catalog_metadata_is_empty() {
        assert!(CatalogMetadata::default().is_empty());
    }

    #[test]
    fn catalog_metadata_is_optional_in_old_rows_and_survives_a_round_trip() {
        let mut library = Library::new(DeviceId(1));
        let id = library.record_open(opened("/book.epub", 10, Format::Epub, None), 1);
        let book = library.book(id).cloned();
        assert!(book.is_some_and(|book| book.catalog_metadata().is_empty()));
        let metadata = CatalogMetadata {
            publisher: Some("House".into()),
            tags: vec!["read".into()],
            ..CatalogMetadata::default()
        };
        assert!(library.set_catalog_metadata(
            id,
            "A Book",
            Some("Writer".into()),
            metadata.clone(),
            2
        ));
        let saved = library.book(id).cloned();
        assert!(
            saved
                .as_ref()
                .is_some_and(|book| book.catalog_metadata() == metadata)
        );
        let encoded = saved.and_then(|book| serde_json::to_string(&book).ok());
        let decoded = encoded.and_then(|json| serde_json::from_str::<crate::Book>(&json).ok());
        assert!(decoded.is_some_and(|book| book.catalog_metadata() == metadata));
    }

    #[test]
    fn catalog_metadata_merges_by_its_stamp_in_either_order() {
        let mut library = Library::new(DeviceId(1));
        let id = library.record_open(opened("/book.epub", 11, Format::Epub, None), 1);
        let first = CatalogMetadata {
            publisher: Some("First".into()),
            ..CatalogMetadata::default()
        };
        assert!(library.set_catalog_metadata(id, "A Book", None, first, 2));
        let old = library.book(id).cloned();
        let later = CatalogMetadata {
            publisher: Some("Later".into()),
            ..CatalogMetadata::default()
        };
        assert!(library.set_catalog_metadata(id, "A Book", None, later.clone(), 3));
        let new = library.book(id).cloned();
        let (Some(old), Some(new)) = (old, new) else {
            return;
        };
        let mut forward = old.clone();
        forward.merge(new.clone());
        let mut reverse = new;
        reverse.merge(old);
        assert_eq!(forward.catalog_metadata(), later);
        assert_eq!(forward.catalog_metadata(), reverse.catalog_metadata());
    }
}
