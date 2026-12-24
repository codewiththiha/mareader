//! OPDS 1.x Atom feed parsing.

use super::{
    ACQ_REL, Facet, Feed, Group, Link, NavItem, Publication, SeriesLink, is_catalog_kind,
    is_feed_kind, shelf_link_ok,
};
use mareader_epub::xml_attr;
use mareader_epub::xml_unescaped;
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

const GROUP_REL: &str = "http://opds-spec.org/group";
const FACET_REL: &str = "http://opds-spec.org/facet";
const COVER_RELS: [&str; 3] = [
    "http://opds-spec.org/image",
    "http://opds-spec.org/cover",
    "x-stanza-cover-image",
];
const THUMB_RELS: [&str; 3] = [
    "http://opds-spec.org/image/thumbnail",
    "http://opds-spec.org/thumbnail",
    "x-stanza-cover-image-thumbnail",
];
const MAX_ENTRIES: usize = 1000;
const MAX_TEXT: usize = 4000;
/// XHTML blocks whose ends separate words in captured text.
const BLOCK_TAGS: [&str; 8] = ["p", "div", "li", "tr", "h1", "h2", "h3", "blockquote"];

/// What the parser is currently collecting text for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Capture {
    FeedTitle,
    FeedSubtitle,
    EntryTitle,
    EntrySubtitle,
    EntryId,
    EntrySummary,
    EntryPublished,
    EntryIssued,
    EntryCreator,
    EntrySubject,
    EntryUpdated,
    EntryLanguage,
    EntryIdentifier,
    EntryPublisher,
    EntrySeries,
    EntrySeriesIndex,
    AuthorName,
    FeedTotal,
    FeedPerPage,
    FeedStart,
}

/// One entry under construction.
#[derive(Default)]
struct Entry {
    id: String,
    title: String,
    subtitle: String,
    summary: String,
    published: String,
    issued: String,
    updated: String,
    language: String,
    identifier: String,
    series_name: String,
    series_index: String,
    authors: Vec<String>,
    publisher: String,
    subjects: Vec<String>,
    links: Vec<Link>,
    group: Option<(String, String)>,
}

/// A finished entry, before grouping.
enum Item {
    Publication(Box<Publication>),
    Navigation(NavItem),
}

/// Parses an Atom feed document; none when the root is not a feed.
/// The search template an OpenSearch description names, when it names a feed.
///
/// OPDS entries outrank plain Atom ones, and both outrank web pages.
pub fn osd_template(xml: &[u8]) -> Option<String> {
    let mut reader = Reader::from_reader(xml);
    let mut best: Option<(u8, String)> = None;
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                if e.local_name().as_ref() != "Url" {
                    continue;
                }
                let Some(template) = xml_attr(&e, "template") else {
                    continue;
                };
                if !template.contains('{') {
                    continue;
                }
                let kind = xml_attr(&e, "type").unwrap_or_default();
                let rank = if kind.contains("opds-catalog") {
                    2
                } else if kind.contains("atom") {
                    1
                } else {
                    0
                };
                if best.as_ref().is_none_or(|(held, _)| rank > *held) {
                    best = Some((rank, template));
                }
            }
            Ok(Event::Eof) => break,
            Ok(_) => {}
            Err(_) => break,
        }
    }
    best.map(|(_, template)| template)
}

pub fn parse(xml: &[u8]) -> Option<Feed> {
    let (saw_feed, feed) = parse_inner(xml);
    saw_feed.then_some(feed)
}

fn parse_inner(xml: &[u8]) -> (bool, Feed) {
    let mut saw_feed = false;
    let mut feed = Feed::default();
    let mut items: Vec<(Option<(String, String)>, Item)> = Vec::new();
    let mut facet_raw: Vec<(String, Link)> = Vec::new();
    let mut entry: Option<Entry> = None;
    let mut counters = (0u64, 0u64, 0u64);
    let mut in_author = false;
    let mut author_text = String::new();
    let mut capture: Option<Capture> = None;
    let mut capture_text = String::new();
    let mut capture_depth = 0usize;
    let mut reader = Reader::from_reader(xml);
    loop {
        match reader.read_event() {
            Ok(Event::Start(e)) => {
                let name = e.local_name().as_ref().to_owned();
                if capture.is_some() {
                    capture_depth += 1;
                    continue;
                }
                match name.as_str() {
                    "feed" => saw_feed = true,
                    "entry" if entry.is_none() => {
                        entry = Some(Entry::default());
                    }
                    "link" => {
                        take_link(&e, &mut entry, &mut feed, &mut facet_raw);
                    }
                    "author" | "contributor" if entry.is_some() => {
                        in_author = true;
                        author_text.clear();
                    }
                    "category" => {
                        let subject = category_subject(&e);
                        if subject.is_empty() && entry.is_some() {
                            capture = Some(Capture::EntrySubject);
                            capture_text.clear();
                            capture_depth = 0;
                        } else if let Some(builder) = entry.as_mut() {
                            push_subject(builder, subject);
                        }
                    }
                    "title" | "subtitle" | "id" | "summary" | "content" | "published"
                    | "issued" | "date" | "creator" | "subject" | "updated" | "language"
                    | "identifier" | "publisher" | "series" | "series_index" | "totalResults"
                    | "itemsPerPage" | "startIndex" | "name" => {
                        capture = capture_for(&name, entry.is_some(), in_author);
                        capture_text.clear();
                        capture_depth = 0;
                    }
                    _ => {}
                }
            }
            Ok(Event::Empty(e)) => {
                if capture.is_some() && e.local_name().as_ref() == "br" {
                    capture_text.push(' ');
                } else if e.local_name().as_ref() == "link" && capture.is_none() {
                    take_link(&e, &mut entry, &mut feed, &mut facet_raw);
                } else if e.local_name().as_ref() == "category"
                    && capture.is_none()
                    && let Some(builder) = entry.as_mut()
                {
                    push_subject(builder, category_subject(&e));
                }
            }
            Ok(Event::Text(text)) => {
                if capture.is_some() {
                    capture_text.push_str(&xml_unescaped(&text));
                } else if in_author {
                    author_text.push_str(&xml_unescaped(&text));
                }
            }
            Ok(Event::End(e)) => {
                let name = e.local_name().as_ref().to_owned();
                if capture.is_some() {
                    if capture_depth > 0 {
                        capture_depth -= 1;
                        if BLOCK_TAGS.contains(&name.as_str()) {
                            capture_text.push(' ');
                        }
                    } else {
                        apply_capture(
                            capture.take(),
                            std::mem::take(&mut capture_text),
                            &mut feed,
                            entry.as_mut(),
                            &mut counters,
                        );
                    }
                    continue;
                }
                match name.as_str() {
                    "author" | "contributor" if in_author => {
                        in_author = false;
                        if let Some(builder) = entry.as_mut() {
                            let text = clean(&author_text, 200);
                            if !text.is_empty() {
                                builder.authors.push(text);
                            }
                        }
                        author_text.clear();
                    }
                    "entry" => {
                        if let Some(builder) = entry.take()
                            && items.len() < MAX_ENTRIES
                            && let Some(item) = finish_entry(builder)
                        {
                            items.push(item);
                        }
                    }
                    _ => {}
                }
            }
            Ok(Event::Eof) | Err(_) => break,
            Ok(_) => {}
        }
    }
    if let Some(pages) = counters
        .2
        .checked_sub(1)
        .and_then(|at| at.checked_div(counters.1))
    {
        feed.page = (pages + 1) as u32;
    }
    feed.total = u32::try_from(counters.0).unwrap_or(u32::MAX);
    feed.per = u32::try_from(counters.1).unwrap_or(u32::MAX);
    fold_items(&mut feed, items);
    fold_facets(&mut feed, facet_raw);
    (saw_feed, feed)
}

/// A category element's subject name, from its label or term attribute.
fn category_subject(e: &BytesStart) -> String {
    let label = xml_attr(e, "label")
        .or_else(|| xml_attr(e, "term"))
        .unwrap_or_default();
    clean(&label, 200)
}

/// Adds one subject, keeping feed order and dropping repeats.
fn push_subject(builder: &mut Entry, subject: String) {
    if !subject.is_empty() && !builder.subjects.contains(&subject) {
        builder.subjects.push(subject);
    }
}

/// Routes one `<link>` into the entry being built or the feed itself.
fn take_link(
    e: &BytesStart,
    entry: &mut Option<Entry>,
    feed: &mut Feed,
    facet_raw: &mut Vec<(String, Link)>,
) {
    let Some((link, facet_group)) = link_and_facet(e) else {
        return;
    };
    match entry.as_mut() {
        Some(builder) => {
            if link.rels.iter().any(|rel| is_group_rel(rel)) {
                builder.group = Some((link.href.clone(), link.title.clone()));
            }
            builder.links.push(link);
        }
        None => {
            if link.rels.iter().any(|rel| rel.starts_with(FACET_REL)) {
                facet_raw.push((facet_group, link.clone()));
            }
            feed.links.push(link);
        }
    }
}

/// Which capture a start tag opens, given where it appeared.
fn capture_for(name: &str, in_entry: bool, in_author: bool) -> Option<Capture> {
    if in_author && name == "name" {
        return Some(Capture::AuthorName);
    }
    if in_entry {
        return match name {
            "title" => Some(Capture::EntryTitle),
            "subtitle" => Some(Capture::EntrySubtitle),
            "id" => Some(Capture::EntryId),
            "summary" | "content" => Some(Capture::EntrySummary),
            "published" => Some(Capture::EntryPublished),
            "issued" | "date" => Some(Capture::EntryIssued),
            "creator" => Some(Capture::EntryCreator),
            "subject" => Some(Capture::EntrySubject),
            "updated" => Some(Capture::EntryUpdated),
            "language" => Some(Capture::EntryLanguage),
            "identifier" => Some(Capture::EntryIdentifier),
            "publisher" => Some(Capture::EntryPublisher),
            "series" => Some(Capture::EntrySeries),
            "series_index" => Some(Capture::EntrySeriesIndex),
            _ => None,
        };
    }
    match name {
        "title" => Some(Capture::FeedTitle),
        "subtitle" => Some(Capture::FeedSubtitle),
        "totalResults" => Some(Capture::FeedTotal),
        "itemsPerPage" => Some(Capture::FeedPerPage),
        "startIndex" => Some(Capture::FeedStart),
        _ => None,
    }
}

/// Stores one finished text capture.
fn apply_capture(
    capture: Option<Capture>,
    text: String,
    feed: &mut Feed,
    entry: Option<&mut Entry>,
    counters: &mut (u64, u64, u64),
) {
    let Some(capture) = capture else { return };
    match capture {
        Capture::FeedTotal => counters.0 = text.trim().parse().unwrap_or(0),
        Capture::FeedPerPage => counters.1 = text.trim().parse().unwrap_or(0),
        Capture::FeedStart => counters.2 = text.trim().parse().unwrap_or(0),
        Capture::FeedTitle => feed.title = clean(&text, 500),
        Capture::FeedSubtitle => feed.subtitle = clean(&text, 500),
        Capture::AuthorName => {
            if let Some(builder) = entry {
                let name = clean(&text, 200);
                if !name.is_empty() {
                    builder.authors.push(name);
                }
            }
        }
        _ => {
            let Some(builder) = entry else { return };
            match capture {
                Capture::EntryTitle => builder.title = clean(&text, 500),
                Capture::EntrySubtitle => builder.subtitle = clean(&text, 300),
                Capture::EntryId => builder.id = clean(&text, 500),
                Capture::EntrySummary => {
                    if builder.summary.is_empty() {
                        builder.summary = clean(&text, MAX_TEXT);
                    }
                }
                Capture::EntryPublished => {
                    if builder.published.is_empty() {
                        builder.published = clean(&text, 100);
                    }
                }
                Capture::EntryIssued => {
                    if builder.issued.is_empty() {
                        builder.issued = clean(&text, 100);
                    }
                }
                Capture::EntryCreator => {
                    let name = clean(&text, 200);
                    if !name.is_empty() && !builder.authors.contains(&name) {
                        builder.authors.push(name);
                    }
                }
                Capture::EntrySubject => {
                    let subject = clean(&text, 200);
                    push_subject(builder, subject);
                }
                Capture::EntryUpdated => {
                    if builder.updated.is_empty() {
                        builder.updated = clean(&text, 100);
                    }
                }
                Capture::EntryLanguage => builder.language = clean(&text, 50),
                Capture::EntryIdentifier => builder.identifier = clean(&text, 200),
                Capture::EntryPublisher => builder.publisher = clean(&text, 200),
                Capture::EntrySeries => builder.series_name = clean(&text, 300),
                Capture::EntrySeriesIndex => builder.series_index = clean(&text, 50),
                _ => {}
            }
        }
    }
}

/// One `<link>` as our link, plus its facet-group attribute value.
fn link_and_facet(e: &BytesStart) -> Option<(Link, String)> {
    let href = xml_attr(e, "href")?;
    let rels: Vec<String> = xml_attr(e, "rel")
        .unwrap_or_default()
        .split_whitespace()
        .map(str::to_owned)
        .collect();
    let facet_group = xml_attr(e, "facetGroup").unwrap_or_default();
    let templated = href.contains('{');
    Some((
        Link {
            href,
            rels,
            kind: xml_attr(e, "type").unwrap_or_default(),
            title: xml_attr(e, "title").unwrap_or_default(),
            templated,
        },
        facet_group,
    ))
}

/// Whether a relation groups entries into a titled section.
fn is_group_rel(rel: &str) -> bool {
    rel == GROUP_REL || rel == "collection"
}

/// Whether any of a link's relations is among `rels`.
fn any_rel(link: &Link, rels: &[&str]) -> bool {
    link.rels.iter().any(|token| rels.contains(&token.as_str()))
}

/// Classifies one entry and builds its publication or navigation card.
fn finish_entry(builder: Entry) -> Option<(Option<(String, String)>, Item)> {
    let group = builder.group.clone();
    let has_acq = builder
        .links
        .iter()
        .any(|link| link.rel_starts(ACQ_REL) || link.has_rel("preview"));
    let strict_nav = builder
        .links
        .iter()
        .find(|link| is_catalog_kind(&link.kind) && !link.href.is_empty());
    let cover_link = builder
        .links
        .iter()
        .find(|link| any_rel(link, &COVER_RELS))
        .or_else(|| builder.links.iter().find(|link| any_rel(link, &THUMB_RELS)));
    let has_cover = cover_link.is_some();
    // Covered, with no strict shelf link: a book behind its page link.
    let is_pub = has_acq || (has_cover && strict_nav.is_none());
    if is_pub {
        let cover = cover_link.map(|link| link.href.clone());
        let series = (!builder.series_name.is_empty()).then(|| SeriesLink {
            name: builder.series_name.clone(),
            position: (!builder.series_index.is_empty()).then(|| builder.series_index.clone()),
        });
        let published = if builder.issued.is_empty() {
            builder.published.clone()
        } else {
            builder.issued.clone()
        };
        return Some((
            group,
            Item::Publication(Box::new(Publication {
                id: builder.id,
                title: builder.title,
                subtitle: builder.subtitle,
                authors: builder.authors,
                summary: builder.summary,
                published,
                updated: builder.updated,
                language: builder.language,
                identifier: builder.identifier,
                publisher: builder.publisher,
                subjects: builder.subjects,
                series,
                links: builder.links,
                cover,
            })),
        ));
    }
    let nav_link = strict_nav
        .or_else(|| {
            builder
                .links
                .iter()
                .find(|link| is_feed_kind(&link.kind) && !link.href.is_empty())
        })
        .or_else(|| {
            builder
                .links
                .iter()
                .find(|link| !link.href.is_empty() && link.kind.trim().is_empty())
        })?;
    if !shelf_link_ok(&nav_link.href, &nav_link.kind) {
        return None;
    }
    Some((
        group,
        Item::Navigation(NavItem {
            title: builder.title,
            summary: builder.summary,
            href: nav_link.href.clone(),
            kind: nav_link.kind.clone(),
            cover: cover_link.map(|link| link.href.clone()),
            authors: builder.authors,
        }),
    ))
}

/// Splits items into top-level lists and titled groups.
fn fold_items(feed: &mut Feed, items: Vec<(Option<(String, String)>, Item)>) {
    let mut order: Vec<String> = Vec::new();
    for (group, item) in items {
        match group {
            None => push_item(&mut feed.navigation, &mut feed.publications, item),
            Some((key, title)) => {
                let at = match order.iter().position(|known| known == &key) {
                    Some(at) => at,
                    None => {
                        order.push(key.clone());
                        feed.groups.push(Group {
                            title,
                            ..Group::default()
                        });
                        order.len() - 1
                    }
                };
                if let Some(group) = feed.groups.get_mut(at) {
                    push_item(&mut group.navigation, &mut group.publications, item);
                }
            }
        }
    }
}

/// Appends one item to a navigation/publication pair.
fn push_item(navigation: &mut Vec<NavItem>, publications: &mut Vec<Publication>, item: Item) {
    match item {
        Item::Publication(publication) => publications.push(*publication),
        Item::Navigation(nav) => navigation.push(nav),
    }
}

/// Groups raw facet links under their facet-group headings.
fn fold_facets(feed: &mut Feed, facet_raw: Vec<(String, Link)>) {
    let mut groups: Vec<(String, Vec<Link>)> = Vec::new();
    for (key, link) in facet_raw {
        match groups.iter_mut().find(|(known, _)| known == &key) {
            Some((_, links)) => links.push(link),
            None => groups.push((key, vec![link])),
        }
    }
    feed.facets = groups
        .into_iter()
        .map(|(title, links)| Facet {
            title,
            links,
            active: None,
        })
        .collect();
}

/// Trimmed text, capped by characters.
fn clean(text: &str, cap: usize) -> String {
    let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    flat.chars().take(cap).collect()
}

#[cfg(test)]
mod tests {
    use super::super::parse_feed;

    #[test]
    fn first_page_falls_back_to_the_start_link() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:opensearch="http://a9.com/-/spec/opensearch/1.1/">
            <link rel="start" href="/ebooks.opds/"/>
            <link rel="next" href="/ebooks/search.opds/?start_index=26"/>
            <opensearch:totalResults>51</opensearch:totalResults>
            <opensearch:itemsPerPage>25</opensearch:itemsPerPage>
            <opensearch:startIndex>1</opensearch:startIndex>
            </feed>"#;
        let feed = parse_feed(xml.as_bytes()).expect("feed");
        let here = "https://www.gutenberg.org/ebooks/search.opds/?sort_order=downloads";
        assert_eq!(feed.first_href(here).as_deref(), Some("/ebooks.opds/"));
        assert_eq!(feed.prev_href(here), None);
        assert_eq!(
            feed.last_href(here).as_deref(),
            Some(
                "https://www.gutenberg.org/ebooks/search.opds/?sort_order=downloads&start_index=50"
            )
        );
    }

    #[test]
    fn later_pages_offer_first_previous_and_derived_last() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:opensearch="http://a9.com/-/spec/opensearch/1.1/">
            <link rel="start" href="/ebooks.opds/"/>
            <link rel="first" href="/ebooks/search.opds/?sort_order=downloads"/>
            <link rel="previous" href="/ebooks/search.opds/?sort_order=downloads"/>
            <link rel="next" href="/ebooks/search.opds/?sort_order=downloads&amp;start_index=51"/>
            <opensearch:totalResults>51</opensearch:totalResults>
            <opensearch:itemsPerPage>25</opensearch:itemsPerPage>
            <opensearch:startIndex>26</opensearch:startIndex>
            </feed>"#;
        let feed = parse_feed(xml.as_bytes()).expect("feed");
        let here =
            "https://www.gutenberg.org/ebooks/search.opds/?sort_order=downloads&start_index=26";
        assert_eq!(
            feed.first_href(here).as_deref(),
            Some("/ebooks/search.opds/?sort_order=downloads")
        );
        assert_eq!(
            feed.prev_href(here).as_deref(),
            Some("/ebooks/search.opds/?sort_order=downloads")
        );
        assert_eq!(
            feed.last_href(here).as_deref(),
            Some(
                "https://www.gutenberg.org/ebooks/search.opds/?sort_order=downloads&start_index=50"
            )
        );
    }

    #[test]
    fn missing_ways_are_derived_from_the_page_shape() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <link rel="next" href="https://manybooks.net/opds/index.php?n=20"/>
            </feed>"#;
        let feed = parse_feed(xml.as_bytes()).expect("feed");
        let here = "https://manybooks.net/opds/index.php?n=10";
        assert_eq!(
            feed.prev_href(here).as_deref(),
            Some("https://manybooks.net/opds/index.php?n=0")
        );
        assert_eq!(
            feed.first_href(here).as_deref(),
            Some("https://manybooks.net/opds/index.php?n=0")
        );
        assert_eq!(feed.last_href(here), None);
    }

    #[test]
    fn unrelated_links_are_not_shelves() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <entry>
              <title>Follow new books on Facebook</title>
              <summary>Like and follow to see our new books in your feed.</summary>
              <link href="https://www.facebook.com/example"/>
            </entry>
            <entry>
              <title>Follow the blog</title>
              <link type="text/html" href="https://example.org/blog"/>
            </entry>
            <entry>
              <title>Shelf</title>
              <link href="/opds/shelf"/>
            </entry>
            <entry>
              <title>Popular</title>
              <link rel="subsection" type="application/atom+xml;profile=opds-catalog" href="/ebooks/popular"/>
            </entry>
            </feed>"#;
        let feed = parse_feed(xml.as_bytes()).unwrap_or_default();
        let titles: Vec<&str> = feed.navigation.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["Shelf", "Popular"]);
    }

    #[test]
    fn entry_publisher_and_subtitle_are_captured() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:dcterms="http://purl.org/dc/terms/"><entry>
            <title>Emma</title>
            <dcterms:subtitle>A Novel</dcterms:subtitle>
            <dcterms:publisher>John Murray</dcterms:publisher>
            <dcterms:language>en</dcterms:language>
            <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="https://example.org/emma.epub"/>
            </entry></feed>"#;
        let feed = parse_feed(xml.as_bytes()).expect("feed");
        let pub_ = feed.publications.first().expect("publication");
        assert_eq!(pub_.publisher, "John Murray");
        assert_eq!(pub_.subtitle, "A Novel");
        assert_eq!(pub_.language, "en");
    }

    #[test]
    fn xhtml_summary_words_stay_apart_across_blocks() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom"><entry>
            <title>Kreutzer</title>
            <content type="xhtml"><div xmlns="http://www.w3.org/1999/xhtml"><strong>Subtitle: </strong><br/><p>Translated by Benjamin R. Tucker.</p><br/><strong>Published:</strong> 1889<br/><strong>Language</strong>: en</div></content>
            <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="https://manybooks.net/files/epub-6938.epub"/>
            </entry></feed>"#;
        let feed = parse_feed(xml.as_bytes()).expect("feed");
        let pub_ = feed.publications.first().expect("publication");
        assert_eq!(
            pub_.summary,
            "Subtitle: Translated by Benjamin R. Tucker. Published: 1889 Language: en"
        );
    }

    #[test]
    fn atom_navigation_feed_with_search() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <title>Project Gutenberg</title>
            <link rel="self" href="/ebooks.opds/"/>
            <link rel="search" type="application/opensearchdescription+xml"
                  href="/opds/search{?query}"/>
            <entry>
              <title>Popular</title>
              <link rel="subsection" type="application/atom+xml;profile=opds-catalog"
                    href="/ebooks/popular"/>
            </entry>
            <entry>
              <title>Latest</title>
              <summary>Our latest releases.</summary>
              <link rel="subsection" type="application/atom+xml;profile=opds-catalog"
                    href="/ebooks/latest"/>
            </entry>
        </feed>"#;
        let feed = parse_feed(xml.as_bytes()).unwrap_or_default();
        assert_eq!(feed.title, "Project Gutenberg");
        let titles: Vec<&str> = feed.navigation.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["Popular", "Latest"]);
        assert_eq!(
            feed.navigation.first().map(|n| n.summary.as_str()),
            Some("")
        );
        assert_eq!(
            feed.navigation.get(1).map(|n| n.summary.as_str()),
            Some("Our latest releases.")
        );
        assert!(feed.search_link().is_some());
    }

    #[test]
    fn atom_publication_feed_with_series_and_paging() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom"
            xmlns:calibre="http://calibre.kovidgoyal.net/2009/metadata">
            <title>Library</title>
            <link rel="next" href="/opds?page=2"/>
            <link rel="http://opds-spec.org/facet" opds:facetGroup="Language"
                  xmlns:opds="http://opds-spec.org/2010/catalog"
                  href="/opds?lang=en" title="English"/>
            <entry>
              <id>urn:1</id>
              <title>Second Book</title>
              <author><name>Jane Writer</name></author>
              <calibre:series>Wanderer</calibre:series>
              <calibre:series_index>2</calibre:series_index>
              <link rel="http://opds-spec.org/image" type="image/jpeg" href="/covers/1.jpg"/>
              <link rel="http://opds-spec.org/acquisition" type="application/epub+zip"
                    href="/get/epub/1"/>
            </entry>
            <entry>
              <id>urn:2</id>
              <title>Loose Tale</title>
              <link rel="http://opds-spec.org/thumbnail" type="image/jpeg" href="/covers/2.jpg"/>
            </entry>
        </feed>"#;
        let feed = parse_feed(xml.as_bytes()).unwrap_or_default();
        assert!(feed.next_link().is_some());
        assert_eq!(feed.publications.len(), 2);
        let first = feed.publications.first();
        assert_eq!(first.map(|p| p.title.as_str()), Some("Second Book"));
        assert_eq!(
            first.and_then(|p| p.authors.first()).map(|a| a.as_str()),
            Some("Jane Writer")
        );
        assert_eq!(
            first.and_then(|p| p.series.as_ref().map(|s| s.name.as_str())),
            Some("Wanderer")
        );
        assert_eq!(
            first.and_then(|p| p.series.as_ref().and_then(|s| s.position.as_deref())),
            Some("2")
        );
        assert_eq!(
            first.and_then(|p| p.cover.as_deref()),
            Some("/covers/1.jpg")
        );
        assert_eq!(
            first
                .and_then(|p| p.download_link())
                .map(|l| l.href.as_str()),
            Some("/get/epub/1")
        );
        assert_eq!(feed.facets.len(), 1);
        assert_eq!(
            feed.facets.first().map(|f| f.title.as_str()),
            Some("Language")
        );
    }

    #[test]
    fn atom_grouped_entries_split_into_groups() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <title>Mixed</title>
            <entry>
              <title>By Author</title>
              <link rel="http://opds-spec.org/group" title="Authors" href="/authors"/>
              <link rel="subsection" type="application/atom+xml;profile=opds-catalog" href="/a"/>
            </entry>
            <entry>
              <title>Plain Book</title>
              <link rel="http://opds-spec.org/acquisition" type="application/pdf" href="/b.pdf"/>
            </entry>
        </feed>"#;
        let feed = parse_feed(xml.as_bytes()).unwrap_or_default();
        assert_eq!(feed.groups.len(), 1);
        assert_eq!(
            feed.groups.first().map(|g| g.title.as_str()),
            Some("Authors")
        );
        assert_eq!(feed.groups.first().map(|g| g.navigation.len()), Some(1));
        assert_eq!(feed.publications.len(), 1);
    }

    #[test]
    fn issued_dates_and_empty_categories_parse() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:dc="http://purl.org/dc/terms/">
            <entry>
              <title>Everybody’s Illustrated Book of Puzzles</title>
              <id>urn:fireside:games-ia-everybodysillust00lemoiala</id>
              <updated>2026-12-24T07:39:08.719Z</updated>
              <author><name>Don Lemon</name></author>
              <dc:language>English</dc:language>
              <dc:issued>1890</dc:issued>
              <category term="puzzle" label="puzzle"/>
              <category term="Classic puzzle books" label="Classic puzzle books"/>
              <summary type="text">794 Victorian puzzles.</summary>
              <link rel="http://opds-spec.org/acquisition/open-access" href="https://firesidefolio.com/opds/catalog/get/games-ia-everybodysillust00lemoiala/pdf" type="application/pdf" title="PDF"/>
            </entry>
        </feed>"#;
        let feed = parse_feed(xml.as_bytes()).expect("feed");
        assert_eq!(feed.publications.len(), 1);
        let book = &feed.publications[0];
        assert_eq!(book.title, "Everybody’s Illustrated Book of Puzzles");
        assert_eq!(book.authors, ["Don Lemon"]);
        assert_eq!(book.language, "English");
        assert_eq!(book.published, "1890");
        assert_eq!(book.subjects, ["puzzle", "Classic puzzle books"]);
        assert_eq!(book.summary, "794 Victorian puzzles.");
    }

    #[test]
    fn creator_date_and_text_subjects_parse() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:dc="http://purl.org/dc/terms/">
            <entry>
              <title>Calibre Book</title>
              <id>urn:uuid:calibre-book</id>
              <updated>2024-06-01T00:00:00Z</updated>
              <published>2020-05-05T00:00:00Z</published>
              <dc:creator>Jane Author</dc:creator>
              <dc:date>1813-01-28</dc:date>
              <category>Science Fiction</category>
              <dc:subject>Classic</dc:subject>
              <category term="Classic" label="Classic"/>
              <summary>A calibre-shaped entry.</summary>
              <link rel="http://opds-spec.org/acquisition" type="application/epub+zip" href="/get/1/epub"/>
            </entry>
        </feed>"#;
        let feed = parse_feed(xml.as_bytes()).expect("feed");
        assert_eq!(feed.publications.len(), 1);
        let book = &feed.publications[0];
        assert_eq!(book.authors, ["Jane Author"]);
        assert_eq!(book.published, "1813-01-28");
        assert_eq!(book.subjects, ["Science Fiction", "Classic"]);
    }

    #[test]
    fn manybooks_root_and_books_parse() {
        let root = r#"<feed xmlns="http://www.w3.org/2005/Atom">
            <title>ManyBooks.net</title>
            <entry>
              <title>New Titles</title>
              <id>urn:manybooks:1</id>
              <content type="text">Recently Added books</content>
              <link type="application/atom+xml" href="https://manybooks.net/opds/new_titles"/>
            </entry>
            <entry>
              <title>Authors</title>
              <id>urn:manybooks:2</id>
              <link type="application/atom+xml" href="https://manybooks.net/opds/authors"/>
            </entry>
        </feed>"#;
        let feed = parse_feed(root.as_bytes()).unwrap_or_default();
        let titles: Vec<&str> = feed.navigation.iter().map(|n| n.title.as_str()).collect();
        assert_eq!(titles, ["New Titles", "Authors"]);
        assert_eq!(
            feed.navigation.first().map(|n| n.href.as_str()),
            Some("https://manybooks.net/opds/new_titles")
        );
        let books = r#"<feed xmlns="http://www.w3.org/2005/Atom" xmlns:dc="http://purl.org/dc/elements/1.1/">
            <title>New Titles</title>
            <link rel="next" type="application/atom+xml" href="https://manybooks.net/opds/new_titles?n=10"/>
            <entry>
              <title type="text/xhtml"><div xmlns="http://www.w3.org/1999/xhtml">Evangeline</div></title>
              <content type="text"/>
              <id>urn:manybooks:3</id>
              <author><name>Eric Bush</name></author>
              <link type="application/atom+xml" title="Evangeline"
                    href="https://manybooks.net/opds/title_detail/400865"/>
              <link rel="http://opds-spec.org/thumbnail" type="image/jpeg"
                    href="https://manybooks.net/covers/evangeline.jpg"/>
            </entry>
        </feed>"#;
        let feed = parse_feed(books.as_bytes()).unwrap_or_default();
        assert_eq!(feed.publications.len(), 1);
        let book = feed.publications.first();
        assert_eq!(book.map(|p| p.title.as_str()), Some("Evangeline"));
        assert_eq!(
            book.and_then(|p| p.cover.as_deref()),
            Some("https://manybooks.net/covers/evangeline.jpg")
        );
        assert_eq!(
            book.and_then(|p| p.catalog_link()).map(|l| l.href.as_str()),
            Some("https://manybooks.net/opds/title_detail/400865")
        );
        assert!(feed.next_link().is_some());
    }

    #[test]
    fn work_entries_keep_covers_and_pages_count() {
        let xml = r#"<feed xmlns="http://www.w3.org/2005/Atom"
            xmlns:opensearch="http://a9.com/-/spec/opensearch/1.1/">
            <title>Popular</title>
            <opensearch:totalResults>75</opensearch:totalResults>
            <opensearch:itemsPerPage>25</opensearch:itemsPerPage>
            <opensearch:startIndex>51</opensearch:startIndex>
            <link rel="previous" href="/ebooks/search.opds?start_index=26"/>
            <link rel="next" href="/ebooks/search.opds?start_index=76"/>
            <entry>
              <title>Pride and Prejudice</title>
              <id>https://www.gutenberg.org/ebooks/1342.opds</id>
              <author><name>Austen, Jane</name></author>
              <link type="application/atom+xml;profile=opds-catalog" rel="subsection"
                    href="/ebooks/1342.opds"/>
              <link type="image/jpeg" rel="http://opds-spec.org/image/thumbnail"
                    href="https://www.gutenberg.org/cache/epub/1342/pg1342.cover.small.jpg"/>
            </entry>
            <entry>
              <title>Edition Two</title>
              <author><name>Austen, Jane</name></author>
              <link type="application/epub+zip"
                    rel="http://opds-spec.org/acquisition http://opds-spec.org/acquisition/open-access"
                    title="EPUB3 (e-readers)" href="https://www.gutenberg.org/ebooks/1342.epub.images"/>
              <link type="image/jpeg" rel="http://opds-spec.org/image"
                    href="https://www.gutenberg.org/cache/epub/1342/pg1342.cover.medium.jpg"/>
            </entry>
        </feed>"#;
        let feed = parse_feed(xml.as_bytes()).unwrap_or_default();
        assert_eq!(feed.page, 3);
        assert!(feed.prev_link().is_some());
        assert_eq!(feed.navigation.len(), 1);
        let work = feed.navigation.first();
        assert_eq!(
            work.and_then(|n| n.cover.as_deref()),
            Some("https://www.gutenberg.org/cache/epub/1342/pg1342.cover.small.jpg")
        );
        assert_eq!(
            work.and_then(|n| n.authors.first()).map(|a| a.as_str()),
            Some("Austen, Jane")
        );
        let edition = feed.publications.first();
        assert_eq!(edition.map(|p| p.formats().len()), Some(1));
        assert_eq!(
            edition
                .and_then(|p| p.download_link())
                .map(|l| l.href.as_str()),
            Some("https://www.gutenberg.org/ebooks/1342.epub.images")
        );
    }
}
