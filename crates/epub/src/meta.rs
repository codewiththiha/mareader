//! An EPUB's embedded Dublin Core metadata, read and rewritten in the file.

use std::io::{Cursor, Read, Seek};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use zip::ZipArchive;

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

/// The series a book belongs to, as its package names it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Series {
    pub name: String,
    /// The raw position text; callers parse and range-check it.
    pub index: Option<String>,
}

/// The largest package document a series scan reads.
const MAX_PACKAGE: u64 = 4 << 20;
/// The largest container document a series scan reads.
const MAX_CONTAINER: u64 = 1 << 20;
/// The longest series name kept from a hostile package.
const MAX_NAME_CHARS: usize = 200;

/// The series `bytes` names, or `None` when it names none.
pub fn read_series(bytes: &Arc<Vec<u8>>) -> Option<Series> {
    let read = || {
        let mut zip = ZipArchive::new(Cursor::new(bytes.as_slice())).ok()?;
        series_in_zip(&mut zip)
    };
    catch_unwind(AssertUnwindSafe(read)).ok().flatten()
}

/// The series the file at `path` names, streamed like [`describe_file`].
#[cfg(not(target_arch = "wasm32"))]
pub fn read_series_file(path: &std::path::Path) -> Option<Series> {
    let read = || {
        let mut zip = ZipArchive::new(std::fs::File::open(path).ok()?).ok()?;
        series_in_zip(&mut zip)
    };
    catch_unwind(AssertUnwindSafe(read)).ok().flatten()
}

fn series_in_zip<R: Read + Seek>(zip: &mut ZipArchive<R>) -> Option<Series> {
    let container = entry_bytes(zip, "META-INF/container.xml", MAX_CONTAINER)?;
    let opf = entry_bytes(zip, &rootfile_path(&container)?, MAX_PACKAGE)?;
    series_in_opf(&opf)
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

/// One archive entry's bytes, capped; oversized counts as unreadable.
fn entry_bytes<R: Read + Seek>(zip: &mut ZipArchive<R>, path: &str, cap: u64) -> Option<Vec<u8>> {
    let mut entry = zip.by_name(path).ok()?;
    if entry.size() > cap {
        return None;
    }
    let mut bytes = Vec::new();
    entry.by_ref().take(cap + 1).read_to_end(&mut bytes).ok()?;
    (bytes.len() as u64 <= cap).then_some(bytes)
}

/// The package path the container names.
fn rootfile_path(container: &[u8]) -> Option<String> {
    let mut reader = Reader::from_reader(container);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e) | Event::Empty(e)) if e.local_name().as_ref() == "rootfile" => {
                return clean_text(xml_attr(&e, "full-path"));
            }
            Ok(Event::Eof) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

/// One `<meta>` start tag awaiting its text.
struct Pending {
    id: Option<String>,
    property: Option<String>,
    refines: Option<String>,
    text: String,
}

/// The series an OPF package document names.
fn series_in_opf(xml: &[u8]) -> Option<Series> {
    let mut belongs: Vec<(Option<String>, String)> = Vec::new();
    let mut refinements: Vec<(String, String, String)> = Vec::new();
    let (mut legacy_name, mut legacy_index) = (None, None);
    let mut pending: Option<Pending> = None;
    let mut reader = Reader::from_reader(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) if e.local_name().as_ref() == "meta" => {
                pending = Some(Pending {
                    id: xml_attr(&e, "id")
                        .map(|v| v.trim().to_owned())
                        .filter(|v| !v.is_empty() && v.len() <= MAX_NAME_CHARS),
                    property: clean_text(xml_attr(&e, "property")),
                    refines: xml_attr(&e, "refines")
                        .map(|v| v.trim().trim_start_matches('#').to_owned())
                        .filter(|v| !v.is_empty() && v.len() <= MAX_NAME_CHARS),
                    text: String::new(),
                });
            }
            Ok(Event::Empty(e)) if e.local_name().as_ref() == "meta" => {
                match xml_attr(&e, "name").as_deref() {
                    Some("calibre:series") => legacy_name = clean_text(xml_attr(&e, "content")),
                    Some("calibre:series_index") => {
                        legacy_index = clean_text(xml_attr(&e, "content"))
                    }
                    _ => {}
                }
            }
            Ok(Event::Text(t)) => {
                if let Some(open) = &mut pending {
                    open.text.push_str(&xml_unescaped(&t));
                }
            }
            Ok(Event::End(e)) if e.local_name().as_ref() == "meta" => {
                finish_meta(pending.take(), &mut belongs, &mut refinements);
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
    finish_meta(pending.take(), &mut belongs, &mut refinements);
    pick_series(&belongs, &refinements).or_else(|| {
        legacy_name.map(|name| Series {
            name,
            index: legacy_index,
        })
    })
}

/// Files one finished `<meta>` into the lists the pick reads.
fn finish_meta(
    pending: Option<Pending>,
    belongs: &mut Vec<(Option<String>, String)>,
    refinements: &mut Vec<(String, String, String)>,
) {
    let Some(open) = pending else { return };
    let text = clean_text(Some(open.text.clone()));
    match (open.property.as_deref(), open.refines) {
        (Some("belongs-to-collection"), _) => {
            if let Some(name) = text {
                belongs.push((open.id, name));
            }
        }
        (Some(kind @ ("group-position" | "collection-type")), Some(target)) => {
            if let Some(value) = text {
                refinements.push((target, kind.to_owned(), value));
            }
        }
        _ => {}
    }
}

/// The typed series when there is one, else the first collection named.
fn pick_series(
    belongs: &[(Option<String>, String)],
    refinements: &[(String, String, String)],
) -> Option<Series> {
    let typed = |id: &Option<String>| match id {
        Some(id) => refinements.iter().any(|(target, kind, value)| {
            target == id && kind == "collection-type" && value == "series"
        }),
        None => false,
    };
    let position = |id: &Option<String>| match id {
        Some(id) => refinements
            .iter()
            .find(|(target, kind, _)| target == id && kind == "group-position")
            .map(|(_, _, value)| value.clone()),
        None => None,
    };
    let chosen = belongs
        .iter()
        .find(|(id, _)| typed(id))
        .or_else(|| belongs.first())?;
    Some(Series {
        name: chosen.1.clone(),
        index: position(&chosen.0),
    })
}

/// An attribute's unescaped value by local name.
pub fn xml_attr(e: &BytesStart, key: &str) -> Option<String> {
    let mut attributes = e.attributes();
    attributes.with_checks(false);
    let raw = attributes
        .flatten()
        .find(|a| a.key.local_name().as_ref() == key)?
        .value;
    let unescaped = quick_xml::escape::unescape(&raw).map(|v| v.into_owned());
    Some(unescaped.unwrap_or_else(|_| raw.into_owned()))
}

/// A text node's unescaped words.
pub fn xml_unescaped(text: &quick_xml::events::BytesText) -> String {
    let raw = text.to_owned().into_inner().into_owned();
    quick_xml::escape::unescape(&raw)
        .map(|v| v.into_owned())
        .unwrap_or_else(|_| raw)
}

/// Trimmed text, capped; blank means no value.
fn clean_text(value: Option<String>) -> Option<String> {
    let text = value?;
    let text = text.trim();
    (!text.is_empty()).then(|| text.chars().take(MAX_NAME_CHARS).collect())
}

#[cfg(test)]
mod tests {
    use super::{Meta, read_metadata, read_series, rewrite_metadata};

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

    fn opf(body: &str) -> Option<crate::Series> {
        super::series_in_opf(format!("<package>{body}</package>").as_bytes())
    }

    #[test]
    fn a_typed_series_carries_its_group_position() {
        let found = opf("<metadata><dc:title>T</dc:title>\
             <meta property=\"belongs-to-collection\" id=\"c1\">The Wanderer</meta>\
             <meta refines=\"#c1\" property=\"collection-type\">series</meta>\
             <meta refines=\"#c1\" property=\"group-position\">2.00</meta></metadata>");
        assert_eq!(
            found,
            Some(crate::Series {
                name: "The Wanderer".into(),
                index: Some("2.00".into()),
            })
        );
    }

    #[test]
    fn an_untyped_collection_still_counts_and_legacy_waits() {
        let found = opf(
            "<metadata><meta property=\"belongs-to-collection\" id=\"c1\">Plain</meta>\
             <meta refines=\"#c1\" property=\"group-position\">3</meta>\
             <meta name=\"calibre:series\" content=\"Legacy\"/></metadata>",
        );
        assert_eq!(found.map(|s| s.name), Some("Plain".into()));
        let legacy = opf(
            "<metadata><meta name=\"calibre:series\" content=\"Legacy\"/>\
             <meta name=\"calibre:series_index\" content=\"1.5\"/></metadata>",
        );
        assert_eq!(
            legacy,
            Some(crate::Series {
                name: "Legacy".into(),
                index: Some("1.5".into()),
            })
        );
    }

    #[test]
    fn a_plain_sample_and_junk_name_no_series() {
        let read = read_series(&std::sync::Arc::new(sample()));
        assert_eq!(read, None);
        assert_eq!(super::series_in_opf(b"not xml <<<"), None);
    }

    #[test]
    fn a_file_that_is_not_an_epub_is_refused_not_rewritten() {
        assert!(rewrite_metadata(b"not a zip", &Meta::default()).is_err());
    }
}
