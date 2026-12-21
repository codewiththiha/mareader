//! An EPUB's embedded Dublin Core metadata, read and rewritten in the file.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use rbook::Epub;
use rbook::epub::metadata::DetachedEpubMetaEntry;

use crate::OpenError;
use crate::guard;

/// The metadata a reader may edit, as the book itself carries it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub title: Option<String>,
    pub author: Option<String>,
    pub language: Option<String>,
    pub publisher: Option<String>,
    pub description: Option<String>,
}

impl Meta {
    /// Nothing set: a save like this would change nothing.
    pub fn is_empty(&self) -> bool {
        self.title.is_none()
            && self.author.is_none()
            && self.language.is_none()
            && self.publisher.is_none()
            && self.description.is_none()
    }
}

/// A book's own metadata, as written; `None` when it cannot be read at all.
pub fn read_metadata(bytes: &Arc<Vec<u8>>) -> Option<Meta> {
    let read = || {
        let epub = guard::open(bytes).ok()?;
        Some(of(&epub))
    };
    catch_unwind(AssertUnwindSafe(read)).ok().flatten()
}

/// Rewrites `meta`'s fields in the book, keeping everything else as it was.
///
/// A blank value clears that field; a blank title is ignored, because an EPUB
/// without a title is not a valid book.
pub fn rewrite_metadata(bytes: &[u8], meta: &Meta) -> Result<Vec<u8>, OpenError> {
    if bytes.len() as u64 > guard::MAX_TOTAL {
        return Err(OpenError::TooLarge);
    }
    let written = catch_unwind(AssertUnwindSafe(|| write(bytes, meta)));
    match written {
        Ok(result) => result,
        Err(_) => Err(OpenError::Invalid),
    }
}

fn write(bytes: &[u8], meta: &Meta) -> Result<Vec<u8>, OpenError> {
    let source = Arc::new(bytes.to_vec());
    let mut epub = guard::open(&source)?;
    let title = intent(&meta.title, true);
    let author = intent(&meta.author, false);
    let language = intent(&meta.language, false);
    let publisher = intent(&meta.publisher, false);
    let description = intent(&meta.description, false);
    {
        let mut metadata = epub.metadata_mut();
        // A field nobody asked about keeps whatever the book already said.
        metadata.retain(|entry| match entry.property().as_str() {
            "dc:title" => matches!(title, Intent::Leave),
            "dc:creator" => matches!(author, Intent::Leave),
            "dc:language" => matches!(language, Intent::Leave),
            "dc:publisher" => matches!(publisher, Intent::Leave),
            "dc:description" => matches!(description, Intent::Leave),
            _ => true,
        });
        if let Intent::Set(text) = title {
            metadata.push(DetachedEpubMetaEntry::title(text).into_any());
        }
        if let Intent::Set(text) = author {
            metadata.push(DetachedEpubMetaEntry::creator(text).role("aut").into_any());
        }
        if let Intent::Set(text) = language {
            metadata.push(DetachedEpubMetaEntry::language(text).into_any());
        }
        if let Intent::Set(text) = publisher {
            metadata.push(DetachedEpubMetaEntry::publisher(text).into_any());
        }
        if let Intent::Set(text) = description {
            metadata.push(DetachedEpubMetaEntry::description(text).into_any());
        }
    }
    epub.write()
        .keep_orphans(true)
        .to_vec()
        .map_err(|_| OpenError::Invalid)
}

/// What the reader asked of one field.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Intent<'a> {
    /// Not mentioned: the book's own value stays.
    Leave,
    /// Blank on purpose: the entries go.
    Clear,
    /// Replace the entries with this text.
    Set(&'a str),
}

/// A field's intent; `required` ignores a blank rather than lose it.
fn intent(value: &Option<String>, required: bool) -> Intent<'_> {
    match value.as_deref() {
        None => Intent::Leave,
        Some(text) => match text.trim() {
            "" if required => Intent::Leave,
            "" => Intent::Clear,
            text => Intent::Set(text),
        },
    }
}

/// A field's text, trimmed; blank means "no value", never a space.
fn clean(value: Option<&str>) -> Option<&str> {
    value.map(str::trim).filter(|text| !text.is_empty())
}

/// The five fields, each the first entry that names it.
fn of(epub: &Epub) -> Meta {
    let mut meta = Meta::default();
    for entry in epub.metadata().iter() {
        let value = clean(Some(entry.value())).map(str::to_owned);
        match entry.property().as_str() {
            "dc:title" if meta.title.is_none() => meta.title = value,
            "dc:creator" if meta.author.is_none() => meta.author = value,
            "dc:language" if meta.language.is_none() => meta.language = value,
            "dc:publisher" if meta.publisher.is_none() => meta.publisher = value,
            "dc:description" if meta.description.is_none() => meta.description = value,
            _ => {}
        }
    }
    meta
}

#[cfg(test)]
mod tests {
    use super::{Meta, read_metadata, rewrite_metadata};

    fn sample() -> Vec<u8> {
        crate::sample::epub(2, "Original")
    }

    fn text(value: Option<&str>) -> Option<String> {
        value.map(str::to_owned)
    }

    #[test]
    fn a_rewritten_book_reads_back_with_its_new_metadata() {
        let source = sample();
        let meta = Meta {
            title: text(Some("Edited title")),
            author: text(Some("New author")),
            language: text(Some("fr")),
            publisher: text(Some("A press")),
            description: text(Some("A description")),
        };
        let changed = rewrite_metadata(&source, &meta);
        assert!(changed.is_ok(), "the metadata rewrite failed");
        let changed = changed.unwrap_or_default();
        assert!(
            changed.starts_with(b"PK"),
            "the result is still an EPUB zip"
        );
        let read = read_metadata(&std::sync::Arc::new(changed.clone()));
        assert_eq!(read.clone().map(|m| m.title), Some(meta.title.clone()));
        assert_eq!(read.clone().map(|m| m.author), Some(meta.author.clone()));
        assert_eq!(
            read.clone().map(|m| m.language),
            Some(meta.language.clone())
        );
        assert_eq!(
            read.clone().map(|m| m.publisher),
            Some(meta.publisher.clone())
        );
        assert_eq!(read.map(|m| m.description), Some(meta.description.clone()));
        let book = crate::Book::open(
            std::sync::Arc::new(changed),
            &mareader_reflow::Typography::default(),
        );
        assert!(book.is_ok(), "the edited book still opens");
    }

    #[test]
    fn a_blank_author_clears_it_and_a_blank_title_does_not() {
        let source = sample();
        let cleared = Meta {
            title: text(Some("   ")),
            author: text(Some("  ")),
            ..Meta::default()
        };
        let changed = rewrite_metadata(&source, &cleared).unwrap_or_default();
        let read = read_metadata(&std::sync::Arc::new(changed));
        assert_eq!(
            read.clone().map(|m| m.title),
            Some(text(Some("Original"))),
            "a blank title keeps the book's own"
        );
        assert_eq!(
            read.map(|m| m.author),
            Some(None),
            "a blank author clears it"
        );
    }

    #[test]
    fn nothing_set_changes_nothing() {
        assert!(Meta::default().is_empty());
        let source = sample();
        let read = read_metadata(&std::sync::Arc::new(source));
        assert_eq!(read.map(|m| m.title), Some(text(Some("Original"))));
    }

    #[test]
    fn a_file_that_is_not_an_epub_is_refused_not_rewritten() {
        assert!(rewrite_metadata(b"not a zip", &Meta::default()).is_err());
    }
}
