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
    use super::{Embedded, convertible, embedded};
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
