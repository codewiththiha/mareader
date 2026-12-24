//! OPDS 2.0 JSON-LD feed parsing.

use super::{Facet, Feed, Group, Link, NavItem, Publication, SeriesLink, shelf_link_ok};
use serde_json::Value;

const MAX_TEXT: usize = 4000;

/// Parses an OPDS 2.0 JSON feed; none when the root is not an object.
pub fn parse(body: &[u8]) -> Option<Feed> {
    let root: Value = serde_json::from_slice(body).ok()?;
    let _ = root.as_object()?;
    let mut feed = Feed::default();
    if let Some(meta) = get(&root, "metadata") {
        feed.title = text_of(get(meta, "title")).unwrap_or_default();
        feed.subtitle = text_of(get(meta, "subtitle")).unwrap_or_default();
    }
    feed.links = links_of(get(&root, "links"));
    feed.navigation = navs_of(get(&root, "navigation"));
    feed.publications = pubs_of(get(&root, "publications"));
    feed.groups = groups_of(get(&root, "groups"));
    feed.facets = facets_of(get(&root, "facets"));
    Some(feed)
}

/// Looks up a key on a JSON object value.
fn get<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    value.as_object().and_then(|obj| obj.get(key))
}

/// The text a value carries: a string, or a language map's first entry.
fn text_of(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) => Some(clean(text, MAX_TEXT)),
        Some(Value::Object(map)) => map
            .values()
            .find_map(|entry| match entry {
                Value::String(text) => Some(clean(text, MAX_TEXT)),
                _ => None,
            })
            .or_else(|| text_of(map.get("value"))),
        _ => None,
    }
}

/// Creator names from a string, object, or list of either.
fn names_of(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items.iter().flat_map(|item| names_of(Some(item))).collect(),
        Some(obj @ Value::Object(_)) => text_of(get(obj, "name"))
            .or_else(|| text_of(Some(obj)))
            .into_iter()
            .collect(),
        Some(Value::String(text)) => vec![clean(text, 200)],
        _ => Vec::new(),
    }
}

/// One link object as our link.
fn link_of(value: &Value) -> Option<Link> {
    let href = text_of(get(value, "href"))?;
    if href.is_empty() {
        return None;
    }
    Some(Link {
        href,
        rels: rels_of(get(value, "rel")),
        kind: text_of(get(value, "type")).unwrap_or_default(),
        title: text_of(get(value, "title")).unwrap_or_default(),
        templated: get(value, "templated")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

/// Relation tokens from a string or a list of strings.
fn rels_of(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(text)) => text.split_whitespace().map(str::to_owned).collect(),
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(|item| text_of(Some(item)))
            .flat_map(|text| {
                text.split_whitespace()
                    .map(str::to_owned)
                    .collect::<Vec<_>>()
            })
            .collect(),
        _ => Vec::new(),
    }
}

/// A links array, dropping entries without an href.
fn links_of(value: Option<&Value>) -> Vec<Link> {
    match value {
        Some(Value::Array(items)) => items.iter().filter_map(link_of).collect(),
        Some(single) => link_of(single).into_iter().collect(),
        None => Vec::new(),
    }
}

/// Navigation entries from a navigation array.
fn navs_of(value: Option<&Value>) -> Vec<NavItem> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|item| {
            let href = text_of(get(item, "href"))?;
            if href.is_empty()
                || !shelf_link_ok(&href, &text_of(get(item, "type")).unwrap_or_default())
            {
                return None;
            }
            Some(NavItem {
                title: text_of(get(item, "title")).unwrap_or_default(),
                summary: text_of(get(item, "summary")).unwrap_or_default(),
                href,
                kind: text_of(get(item, "type")).unwrap_or_default(),
                cover: cover_of(item),
                authors: names_of(get(item, "author")),
            })
        })
        .collect()
}

/// Publications from a publications array.
fn pubs_of(value: Option<&Value>) -> Vec<Publication> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items.iter().filter_map(publication_of).collect()
}

/// One publication object as our publication.
fn publication_of(value: &Value) -> Option<Publication> {
    let meta = get(value, "metadata")?;
    let title = text_of(get(meta, "title")).unwrap_or_default();
    let mut authors = names_of(get(meta, "author"));
    authors.extend(names_of(get(meta, "contributor")));
    let links = links_of(get(value, "links"));
    let cover = cover_of(value);
    Some(Publication {
        id: text_of(get(meta, "identifier")).unwrap_or_default(),
        title,
        subtitle: text_of(get(meta, "subtitle")).unwrap_or_default(),
        authors,
        summary: text_of(get(meta, "summary"))
            .or_else(|| text_of(get(meta, "description")))
            .unwrap_or_default(),
        published: text_of(get(meta, "published")).unwrap_or_default(),
        updated: text_of(get(meta, "modified"))
            .or_else(|| text_of(get(meta, "updated")))
            .unwrap_or_default(),
        language: text_of(get(meta, "language")).unwrap_or_default(),
        identifier: text_of(get(meta, "identifier")).unwrap_or_default(),
        publisher: text_of(get(meta, "publisher")).unwrap_or_default(),
        subjects: subjects_of(get(meta, "subject")),
        series: series_of(get(meta, "belongsTo")),
        links,
        cover,
    })
}

/// Subject names from a subject value.
fn subjects_of(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::Array(items)) => items
            .iter()
            .flat_map(|item| {
                text_of(get(item, "name"))
                    .or_else(|| text_of(Some(item)))
                    .into_iter()
                    .collect::<Vec<_>>()
            })
            .collect(),
        Some(single) => text_of(get(single, "name"))
            .or_else(|| text_of(Some(single)))
            .into_iter()
            .collect(),
        None => Vec::new(),
    }
}

/// The series named under belongsTo, when present.
fn series_of(belongs: Option<&Value>) -> Option<SeriesLink> {
    let series = get(belongs?, "series")?;
    let first = match series {
        Value::Array(items) => items.first()?,
        single => single,
    };
    match first {
        Value::String(name) => Some(SeriesLink {
            name: clean(name, 300),
            position: None,
        }),
        Value::Object(_) => {
            let name = clean(&text_of(get(first, "name"))?, 300);
            if name.is_empty() {
                return None;
            }
            Some(SeriesLink {
                name,
                position: position_of(get(first, "position")),
            })
        }
        _ => None,
    }
}

/// A series position as text: whole numbers without a fraction.
fn position_of(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::Number(number)) => number.as_f64().map(|n| {
            if n.fract() == 0.0 && n.abs() < 9_007_199_254_740_992.0 {
                format!("{}", n as i64)
            } else {
                n.to_string()
            }
        }),
        Some(Value::String(text)) => {
            let text = clean(text, 50);
            (!text.is_empty()).then_some(text)
        }
        _ => None,
    }
}

/// The cover href from a publication's images.
fn cover_of(value: &Value) -> Option<String> {
    let images = get(value, "images")?;
    let links = links_of(Some(images));
    links
        .iter()
        .find(|link| {
            link.rels
                .iter()
                .any(|rel| THUMB_HINTS.iter().any(|hint| rel.contains(hint)))
        })
        .or_else(|| links.first())
        .map(|link| link.href.clone())
}

const THUMB_HINTS: [&str; 2] = ["thumbnail", "image"];

/// Groups from a groups array.
fn groups_of(value: Option<&Value>) -> Vec<Group> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| Group {
            title: get(item, "metadata")
                .and_then(|meta| text_of(get(meta, "title")))
                .unwrap_or_default(),
            publications: pubs_of(get(item, "publications")),
            navigation: navs_of(get(item, "navigation")),
        })
        .collect()
}

/// Facets from a facets array.
fn facets_of(value: Option<&Value>) -> Vec<Facet> {
    let Some(Value::Array(items)) = value else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| {
            // The marked link's place in the raw array; kept links
            // follow it unless one carried no href at all.
            let active = get(item, "links")
                .and_then(Value::as_array)
                .and_then(|raw| {
                    raw.iter().position(|link| {
                        get(link, "properties")
                            .and_then(|props| get(props, "active"))
                            .and_then(Value::as_bool)
                            .unwrap_or(false)
                    })
                });
            Facet {
                title: get(item, "metadata")
                    .and_then(|meta| text_of(get(meta, "title")))
                    .unwrap_or_default(),
                links: links_of(get(item, "links")),
                active,
            }
        })
        .collect()
}

/// Trimmed text, capped by characters.
fn clean(text: &str, cap: usize) -> String {
    text.trim().chars().take(cap).collect()
}

#[cfg(test)]
mod tests {
    use super::super::parse_feed;

    /// Open Library's dialect: shelf navigation at the root, loose
    /// acquisition relations (open-access, borrow) on publications.
    #[test]
    fn open_library_flavoured_feed_parses() {
        let body = r#"{
          "@context": "http://readium.org/webpub-manifest/context.jsonld",
          "metadata": { "title": "Open Library" },
          "links": [
            { "href": "https://openlibrary.org/opds/", "type": "application/opds+json", "rel": "self" }
          ],
          "navigation": [
            { "href": "https://openlibrary.org/opds/search?sort=trending&category=crime-and-thrillers",
              "title": "Crime and thrillers", "type": "application/opds+json",
              "properties": { "code": "crime-and-thrillers" } }
          ],
          "facets": [
            { "metadata": { "title": "Language" },
              "links": [
                { "href": "https://openlibrary.org/opds/search?category=fantasy",
                  "title": "All", "type": "application/opds+json", "rel": "collection",
                  "properties": { "active": true } },
                { "href": "https://openlibrary.org/opds/search?category=fantasy&language=en",
                  "title": "English", "type": "application/opds+json", "rel": "collection" }
              ] }
          ],
          "publications": [
            {
              "metadata": {
                "title": "A Lone Book",
                "author": { "name": "Ann Author", "identifier": "OL1A" },
                "identifier": "OL1M",
                "language": "en",
                "subject": [{ "name": "Fiction" }]
              },
              "links": [
                { "href": "https://openlibrary.org/download/OL1M.epub",
                  "rel": "http://opds-spec.org/acquisition/open-access",
                  "type": "application/epub+zip" },
                { "href": "https://openlibrary.org/borrow/OL1M",
                  "rel": "http://opds-spec.org/acquisition/borrow",
                  "type": "text/html" }
              ],
              "images": [
                { "href": "https://covers.openlibrary.org/b/id/1-S.jpg",
                  "rel": "http://opds-spec.org/image/thumbnail", "type": "image/jpeg" }
              ]
            }
          ]
        }"#;
        let feed = parse_feed(body.as_bytes()).unwrap_or_default();
        assert_eq!(feed.title, "Open Library");
        assert_eq!(feed.navigation.len(), 1);
        assert_eq!(
            feed.navigation.first().map(|nav| nav.title.as_str()),
            Some("Crime and thrillers")
        );
        let pub_ = feed.publications.first().expect("one publication");
        assert_eq!(pub_.title, "A Lone Book");
        assert!(
            pub_.links
                .iter()
                .any(|link| link.rels.iter().any(|rel| rel.contains("open-access"))),
            "the open-access download survives: {:?}",
            pub_.links
        );
        let facet = feed.facets.first().expect("one facet group");
        assert_eq!(facet.title, "Language");
        assert_eq!(facet.active, Some(0), "the marked link is the choice");
        assert_eq!(facet.links.len(), 2);
    }

    #[test]
    fn opds2_feed_parses_navigation_and_publications() {
        let body = r#"{
          "@context": "http://readium.org/webpub-manifest/context.jsonld",
          "metadata": { "title": "Standard Ebooks", "numberOfItems": 2 },
          "links": [
            { "href": "/feeds/opds", "rel": "self", "type": "application/opds+json" },
            { "href": "/feeds/search{?query}", "rel": "search", "templated": true }
          ],
          "navigation": [
            { "href": "/feeds/new", "title": "New", "type": "application/opds+json" }
          ],
          "publications": [
            {
              "metadata": {
                "title": "The Wanderer",
                "author": [{ "name": "Jane Writer" }, "Second Name"],
                "belongsTo": { "series": [{ "name": "Wanderer Saga", "position": 2.5 }] },
                "subject": [{ "name": "Fantasy" }],
                "language": "en"
              },
              "links": [
                { "href": "/dl/1.epub", "rel": "http://opds-spec.org/acquisition",
                  "type": "application/epub+zip" }
              ],
              "images": [
                { "href": "/covers/1.jpg", "rel": "http://opds-spec.org/image/thumbnail",
                  "type": "image/jpeg" }
              ]
            }
          ]
        }"#;
        let feed = parse_feed(body.as_bytes()).unwrap_or_default();
        assert_eq!(feed.title, "Standard Ebooks");
        assert_eq!(feed.navigation.len(), 1);
        assert_eq!(feed.publications.len(), 1);
        let pub_ = feed.publications.first();
        assert_eq!(pub_.map(|p| p.authors.len()), Some(2));
        assert_eq!(
            pub_.and_then(|p| p.series.as_ref().map(|s| s.name.as_str())),
            Some("Wanderer Saga")
        );
        assert_eq!(
            pub_.and_then(|p| p.series.as_ref().and_then(|s| s.position.as_deref())),
            Some("2.5")
        );
        assert_eq!(pub_.and_then(|p| p.cover.as_deref()), Some("/covers/1.jpg"));
        assert_eq!(
            pub_.and_then(|p| p.download_link())
                .map(|l| l.href.as_str()),
            Some("/dl/1.epub")
        );
        assert!(feed.search_link().map(|l| l.templated).unwrap_or(false));
    }

    #[test]
    fn language_maps_and_whole_positions_read_plainly() {
        let body = r#"{
          "metadata": { "title": { "en": "Numbers" } },
          "publications": [{
            "metadata": {
              "title": "Second",
              "belongsTo": { "series": { "name": "Saga", "position": 2.0 } }
            },
            "links": []
          }]
        }"#;
        let feed = parse_feed(body.as_bytes()).unwrap_or_default();
        assert_eq!(feed.title, "Numbers");
        assert_eq!(
            feed.publications
                .first()
                .and_then(|p| p.series.as_ref())
                .and_then(|s| s.position.as_deref()),
            Some("2")
        );
    }
}
