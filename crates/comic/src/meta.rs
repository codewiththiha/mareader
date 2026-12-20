//! Writing `ComicInfo.xml` back into a CBZ, the comics world's own metadata.
//!
//! Only the fields the reader may edit are touched; a `Summary` or `Year`
//! already there is not ours to drop.

use std::io::{Cursor, Read as _, Write as _};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, DateTime, ZipArchive, ZipWriter};

use crate::{Kind, MAX_ENTRIES, MAX_ENTRY, OpenError};

/// The sidecar's name at an archive's root.
const INFO_NAME: &str = "ComicInfo.xml";
/// Everything one rewritten archive may hold.
const MAX_TOTAL: u64 = 8 << 30;

/// What a reader may edit in a comic archive.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Meta {
    pub title: Option<String>,
    pub author: Option<String>,
}

impl Meta {
    /// Nothing set: a save like this would change nothing.
    pub fn is_empty(&self) -> bool {
        self.title.is_none() && self.author.is_none()
    }
}

/// Whether a container can carry `ComicInfo.xml` at all: RAR and 7z cannot
/// be rewritten safely, so only CBZ is written.
pub fn supports_write(kind: Kind) -> bool {
    matches!(kind, Kind::Cbz)
}

/// Rewrites a CBZ with `meta`, keeping every page and every other element.
pub fn rewrite(bytes: &[u8], meta: &Meta) -> Result<Vec<u8>, OpenError> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).map_err(|_| OpenError::Invalid)?;
    let total = archive.len();
    if total > MAX_ENTRIES {
        return Err(OpenError::TooLarge);
    }
    let mut entries: Vec<(String, Vec<u8>)> = Vec::with_capacity(total);
    let mut info_at: Option<usize> = None;
    let mut held = 0u64;
    for index in 0..total {
        let mut file = archive.by_index(index).map_err(|_| OpenError::Invalid)?;
        if file.is_dir() {
            continue;
        }
        let Some(path) = file.enclosed_name() else {
            continue;
        };
        let name = path.to_string_lossy().into_owned();
        let mut content = Vec::new();
        let mut capped = (&mut file).take(MAX_ENTRY);
        capped
            .read_to_end(&mut content)
            .map_err(|_| OpenError::Invalid)?;
        held = held.saturating_add(u64::try_from(content.len()).unwrap_or(MAX_TOTAL));
        if held > MAX_TOTAL {
            return Err(OpenError::TooLarge);
        }
        if is_info(&name) {
            info_at = Some(entries.len());
        }
        entries.push((name, content));
    }
    let existing = info_at
        .and_then(|at| entries.get(at))
        .map(|(_, content)| content.as_slice());
    let written = sidecar(existing, meta);
    match info_at.and_then(|at| entries.get_mut(at)) {
        Some(entry) => entry.1 = written,
        // No sidecar yet: it takes its usual place at the top of the archive.
        None => entries.insert(0, (INFO_NAME.to_owned(), written)),
    }
    pack(entries)
}

/// Whether an entry is the sidecar, at any depth and in any case.
fn is_info(name: &str) -> bool {
    name.rsplit('/')
        .next()
        .is_some_and(|last| last.eq_ignore_ascii_case(INFO_NAME))
}

/// The sidecar with `meta` applied to what was there, or built from nothing.
fn sidecar(existing: Option<&[u8]>, meta: &Meta) -> Vec<u8> {
    let text = existing
        .and_then(|bytes| std::str::from_utf8(bytes).ok())
        .unwrap_or_default();
    let base = match text.trim().is_empty() {
        true => {
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<ComicInfo>\n</ComicInfo>\n".to_owned()
        }
        false => text.to_owned(),
    };
    let with_title = match cleaned(&meta.title) {
        Some(title) => set_element(&base, "Title", &title),
        None => base,
    };
    let text = match cleaned(&meta.author) {
        Some(author) => set_element(&with_title, "Writer", &author),
        None => with_title,
    };
    text.into_bytes()
}

fn cleaned(value: &Option<String>) -> Option<String> {
    value
        .as_deref()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(escape)
}

/// Replaces an element's text, or adds the element before the root's close.
fn set_element(xml: &str, tag: &str, value: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    if let Some(start) = xml.find(&open) {
        // The element's own `>` closes its opening tag, attributes or not.
        let after = xml.get(start + open.len()..).unwrap_or_default();
        if let Some(gap) = after.find('>') {
            let text_at = start + open.len() + gap + 1;
            let rest = xml.get(text_at..).unwrap_or_default();
            if let Some(end) = rest.find(&close) {
                let head = xml.get(..text_at).unwrap_or_default();
                let tail = xml.get(text_at + end..).unwrap_or_default();
                return format!("{head}{value}{tail}");
            }
        }
    }
    match xml.rfind("</ComicInfo>") {
        Some(at) => {
            let head = xml.get(..at).unwrap_or_default();
            let tail = xml.get(at..).unwrap_or_default();
            format!("{head}<{tag}>{value}</{tag}>\n{tail}")
        }
        None => format!("<ComicInfo><{tag}>{value}</{tag}></ComicInfo>"),
    }
}

/// XML text that cannot end an element early.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

/// The rewritten archive; entries keep their order, so pages keep theirs.
fn pack(entries: Vec<(String, Vec<u8>)>) -> Result<Vec<u8>, OpenError> {
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, content) in entries {
        let options = SimpleFileOptions::default()
            .compression_method(CompressionMethod::Stored)
            .last_modified_time(DateTime::default());
        zip.start_file(name, options)
            .map_err(|_| OpenError::Invalid)?;
        zip.write_all(&content).map_err(|_| OpenError::Invalid)?;
    }
    let written = zip.finish().map_err(|_| OpenError::Invalid)?;
    Ok(written.into_inner())
}

#[cfg(test)]
mod tests {
    use super::{Meta, escape, is_info, rewrite, set_element, supports_write};
    use crate::Kind;

    #[test]
    fn only_cbz_can_be_rewritten() {
        assert!(supports_write(Kind::Cbz));
        assert!(!supports_write(Kind::Cb7));
        assert!(!supports_write(Kind::Cbr));
        assert!(is_info("ComicInfo.xml"));
        assert!(is_info("comicinfo.XML"));
        assert!(!is_info("data/ComicInfo.xml.bak"));
    }

    #[test]
    fn an_element_is_replaced_in_place_or_added_before_the_close() {
        let one = set_element("<ComicInfo><Title>Old</Title></ComicInfo>", "Title", "New");
        assert_eq!(one, "<ComicInfo><Title>New</Title></ComicInfo>");
        let two = set_element("<ComicInfo><Title>Old</Title></ComicInfo>", "Writer", "A");
        assert_eq!(
            two,
            "<ComicInfo><Title>Old</Title><Writer>A</Writer>\n</ComicInfo>"
        );
        let bare = set_element("<ComicInfo/>", "Title", "T");
        assert!(bare.contains("<Title>T</Title>"));
    }

    #[test]
    fn text_that_could_end_an_element_early_is_escaped() {
        assert_eq!(escape("a & b <c>"), "a &amp; b &lt;c&gt;");
        let xml = set_element("<ComicInfo></ComicInfo>", "Title", &escape("<x>"));
        assert_eq!(xml, "<ComicInfo><Title>&lt;x&gt;</Title>\n</ComicInfo>");
    }

    #[test]
    fn a_rewritten_comic_keeps_its_pages_and_reads_back() {
        let source = crate::sample::cbz(3, "Sample");
        let meta = Meta {
            title: Some("Edited".to_owned()),
            author: Some("Someone".to_owned()),
        };
        let changed = rewrite(&source, &meta);
        assert!(changed.is_ok(), "the rewrite failed");
        let changed = changed.unwrap_or_default();
        let described = crate::describe(&std::sync::Arc::new(changed.clone()));
        assert_eq!(
            described,
            Some((Some("Edited".to_owned()), Some("Someone".to_owned())))
        );
        let reopened = crate::Comic::open(std::sync::Arc::new(changed));
        assert!(reopened.is_ok(), "the edited comic still opens");
    }
}
