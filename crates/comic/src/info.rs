//! `ComicInfo.xml` metadata: title, creator, manga direction, and bookmarks.

use mareader_pdf::OutlineEntry;
use roxmltree::{Document, Node};

pub(crate) const MAX_INFO_BYTES: u64 = 4 << 20;
const MAX_TEXT_CHARS: usize = 200;

/// Parsed metadata from an optional `ComicInfo.xml` sidecar inside the archive.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ComicInfo {
    pub series: Option<String>,
    pub number: Option<String>,
    pub count: Option<String>,
    pub title: Option<String>,
    pub author: Option<String>,
    pub right_to_left: bool,
    pub front_cover: Option<usize>,
    pub bookmarks: Vec<OutlineEntry>,
}

impl ComicInfo {
    /// Parses `ComicInfo.xml` bytes, ignoring unknown or malformed fields.
    pub(crate) fn parse(bytes: &[u8], page_count: usize) -> Self {
        if bytes.len() as u64 > MAX_INFO_BYTES {
            return Self::default();
        }
        let Ok(xml) = std::str::from_utf8(bytes) else {
            return Self::default();
        };
        let xml = xml.trim_start_matches('\u{feff}');
        let Ok(doc) = Document::parse(xml) else {
            return Self::default();
        };
        let root = doc.root_element();
        if !root.tag_name().name().eq_ignore_ascii_case("comicinfo") {
            return Self::default();
        }
        let title = child_text(root, "Title").or_else(|| series_title(root));
        let author = ["Writer", "Author", "Penciller", "Artist"]
            .into_iter()
            .find_map(|tag| child_text(root, tag));
        let right_to_left = child_text(root, "Manga").is_some_and(|m| {
            matches!(
                m.to_ascii_lowercase().as_str(),
                "yes" | "yesandrighttoleft" | "true"
            )
        });
        let (front_cover, bookmarks) = parse_pages(root, page_count);
        Self {
            series: child_text(root, "Series"),
            number: child_text(root, "Number"),
            count: child_text(root, "Count"),
            title,
            author,
            right_to_left,
            front_cover,
            bookmarks,
        }
    }

    /// Number of standalone leading pages before spreads pair interior pages.
    pub(crate) fn lead(&self) -> usize {
        usize::from(self.right_to_left || self.front_cover == Some(0))
    }
}

fn series_title(root: Node<'_, '_>) -> Option<String> {
    let series = child_text(root, "Series")?;
    match child_text(root, "Number") {
        Some(num) => Some(cap(&format!("{series} #{num}"))),
        None => Some(series),
    }
}

fn child_text(parent: Node<'_, '_>, name: &str) -> Option<String> {
    let node = parent
        .children()
        .find(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case(name))?;
    let text = node.text()?.trim();
    (!text.is_empty()).then(|| cap(text))
}

fn parse_pages(root: Node<'_, '_>, page_count: usize) -> (Option<usize>, Vec<OutlineEntry>) {
    let Some(pages) = root
        .children()
        .find(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case("pages"))
    else {
        return (None, Vec::new());
    };
    let mut front_cover = None;
    let mut bookmarks = Vec::new();
    for page in pages
        .children()
        .filter(|n| n.is_element() && n.tag_name().name().eq_ignore_ascii_case("page"))
    {
        let Some(idx) = attr_ci(page, "Image").and_then(|v| v.trim().parse::<usize>().ok()) else {
            continue;
        };
        if page_count > 0 && idx >= page_count {
            continue;
        }
        if front_cover.is_none()
            && attr_ci(page, "Type").is_some_and(|t| t.trim().eq_ignore_ascii_case("frontcover"))
        {
            front_cover = Some(idx);
        }
        if let Some(mark) = attr_ci(page, "Bookmark") {
            let title = cap(mark.trim());
            if !title.is_empty() {
                bookmarks.push(OutlineEntry {
                    title,
                    page: idx,
                    depth: 0,
                });
            }
        }
    }
    bookmarks.sort_by_key(|e| e.page);
    bookmarks.dedup_by(|a, b| a.page == b.page && a.title == b.title);
    (front_cover, bookmarks)
}

fn attr_ci<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    node.attributes()
        .find(|a| a.name().eq_ignore_ascii_case(name))
        .map(|a| a.value())
}

fn cap(s: &str) -> String {
    s.chars().take(MAX_TEXT_CHARS).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_manga_series_writer_cover_and_bookmarks() {
        let xml = br#"<?xml version="1.0"?>
        <ComicInfo>
          <Series>Lone Wolf</Series>
          <Number>3</Number>
          <Writer>Kazuo Koike</Writer>
          <Manga>YesAndRightToLeft</Manga>
          <Pages>
            <Page Image="0" Type="FrontCover" />
            <Page Image="0" Bookmark="Cover" />
            <Page Image="4" Bookmark="Act One" />
          </Pages>
        </ComicInfo>"#;
        let info = ComicInfo::parse(xml, 10);
        assert_eq!(info.title.as_deref(), Some("Lone Wolf #3"));
        assert_eq!(info.author.as_deref(), Some("Kazuo Koike"));
        assert!(info.right_to_left);
        assert_eq!(info.front_cover, Some(0));
        assert_eq!(info.lead(), 1);
        assert_eq!(info.bookmarks.len(), 2);
        assert_eq!(
            info.bookmarks.get(1).map(|b| (&*b.title, b.page)),
            Some(("Act One", 4))
        );
    }
}
