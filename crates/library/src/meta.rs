//! Which formats carry metadata in the file itself, and how much of it.

use crate::book::Format;

/// How much of a book's metadata lives in its own file.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Embedded {
    /// A full Dublin Core set: title, author, language, publisher, description.
    Full,
    /// Some fields, in whatever the format provides.
    Partial,
    /// Nothing: the file is its own bytes and has nowhere to keep a name.
    None,
}

impl Embedded {
    /// Whether the editor can write anything at all for this format.
    pub fn editable(self) -> bool {
        !matches!(self, Self::None)
    }

    /// Why a format cannot carry metadata, in the reader's words.
    pub fn reason(self) -> Option<&'static str> {
        match self {
            Self::Full | Self::Partial => None,
            Self::None => Some("this format has no metadata of its own"),
        }
    }
}

/// One of the five fields the editor offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetaField {
    Title,
    Author,
    Language,
    Publisher,
    Description,
}

impl MetaField {
    /// The field's name as the sheet says it.
    pub fn label(self) -> &'static str {
        match self {
            Self::Title => "Title",
            Self::Author => "Author",
            Self::Language => "Language",
            Self::Publisher => "Publisher",
            Self::Description => "Description",
        }
    }
}

/// Whether `format`'s writer can put `field` in the file.
///
/// A writer that exists is not the same as a format that could: a PDF's Info
/// dictionary has a `/Title` and an `/Author` and nowhere to put a language, and
/// a comic's `ComicInfo.xml` is written for a title and an author only.
pub fn carries(format: Format, field: MetaField) -> bool {
    match format {
        Format::Epub => true,
        Format::Pdf | Format::Cbz => matches!(field, MetaField::Title | MetaField::Author),
        Format::Cb7 | Format::Cbr | Format::Text | Format::Markdown => false,
    }
}

/// Whether an edit of `format` would be written into the file.
///
/// The sheet offers Save only when some field could actually change.
pub fn writable(format: Format) -> bool {
    embedded(format).editable()
}

/// The fields `format` has nowhere to keep, in the sheet's words.
pub fn left_out(format: Format) -> Vec<&'static str> {
    [
        MetaField::Title,
        MetaField::Author,
        MetaField::Language,
        MetaField::Publisher,
        MetaField::Description,
    ]
    .into_iter()
    .filter(|field| !carries(format, *field))
    .map(MetaField::label)
    .collect()
}

/// How much of `format`'s metadata lives in the file itself.
///
/// Text and Markdown carry no header; RAR and 7z cannot be rewritten. A text
/// book gains a full set only by becoming an EPUB.
pub fn embedded(format: Format) -> Embedded {
    match format {
        Format::Epub => Embedded::Full,
        Format::Pdf | Format::Cbz => Embedded::Partial,
        Format::Cb7 | Format::Cbr => Embedded::None,
        Format::Text | Format::Markdown => Embedded::None,
    }
}

/// Whether converting `format` to EPUB is the way to gain metadata.
pub fn convertible(format: Format) -> bool {
    matches!(format, Format::Text | Format::Markdown)
}

#[cfg(test)]
mod tests {
    use super::{Embedded, MetaField, carries, convertible, embedded, left_out, writable};
    use crate::book::Format;

    #[test]
    fn each_format_says_how_much_it_can_carry() {
        assert_eq!(embedded(Format::Epub), Embedded::Full);
        assert_eq!(embedded(Format::Pdf), Embedded::Partial);
        assert_eq!(embedded(Format::Cbz), Embedded::Partial);
        assert_eq!(embedded(Format::Cb7), Embedded::None);
        assert_eq!(embedded(Format::Cbr), Embedded::None);
        assert_eq!(embedded(Format::Text), Embedded::None);
        assert_eq!(embedded(Format::Markdown), Embedded::None);
    }

    #[test]
    fn each_format_keeps_only_what_its_writer_can_put_there() {
        for field in [
            MetaField::Title,
            MetaField::Author,
            MetaField::Language,
            MetaField::Publisher,
            MetaField::Description,
        ] {
            assert!(carries(Format::Epub, field));
            assert_eq!(
                carries(Format::Pdf, field),
                matches!(field, MetaField::Title | MetaField::Author)
            );
            assert_eq!(
                carries(Format::Cbz, field),
                matches!(field, MetaField::Title | MetaField::Author)
            );
            for none in [Format::Cb7, Format::Cbr, Format::Text, Format::Markdown] {
                assert!(!carries(none, field));
            }
        }
        assert_eq!(
            left_out(Format::Pdf),
            ["Language", "Publisher", "Description"]
        );
        assert!(left_out(Format::Epub).is_empty());
        assert_eq!(left_out(Format::Text).len(), 5);
        assert_eq!(MetaField::Description.label(), "Description");
    }

    #[test]
    fn a_writer_that_exists_is_what_makes_a_format_editable() {
        // A PDF's Info dictionary is written now, so PDF takes an edit.
        assert!(writable(Format::Pdf));
        assert!(writable(Format::Epub));
        assert!(writable(Format::Cbz));
        assert!(!writable(Format::Cb7));
        assert!(!writable(Format::Text));
    }

    #[test]
    fn only_text_gains_metadata_by_becoming_an_epub() {
        assert!(convertible(Format::Text));
        assert!(convertible(Format::Markdown));
        assert!(!convertible(Format::Epub));
        assert!(!convertible(Format::Pdf));
        assert!(Embedded::None.reason().is_some());
        assert!(Embedded::Full.reason().is_none());
        assert!(!Embedded::None.editable());
        assert!(Embedded::Partial.editable());
    }
}
