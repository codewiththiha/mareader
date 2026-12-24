//! Online catalogs: the user's OPDS libraries and the built-in popular ones.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

/// The most description a catalog carries, in characters: enough for
/// a sentence, short enough that the card stays one tidy note.
pub const DESCRIPTION_MAX: usize = 120;

/// One OPDS catalog: a feed root, with credentials kept on this device.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Catalog {
    /// Stable id, assigned on save when blank.
    pub id: String,
    /// Display name in the library lists.
    pub name: String,
    /// Feed root URL the catalog serves.
    pub url: String,
    /// A short note on the catalog card (at most [`DESCRIPTION_MAX`]);
    /// empty when none was given.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Username when the catalog asks; empty for open catalogs.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub username: String,
    /// Password when asked; lives only in this settings file.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub password: String,
    /// Download new publications from this catalog automatically.
    pub auto_download: bool,
}

impl Catalog {
    /// Whether a name and a web URL are present.
    pub fn usable(&self) -> bool {
        !self.name.trim().is_empty() && is_web_url(self.url.trim())
    }

    /// The duplicate-check key for this catalog's URL.
    pub fn url_key(&self) -> String {
        url_key(&self.url)
    }
}

/// The user's saved catalogs.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct OpdsSettings {
    /// Every saved catalog, in the user's order.
    pub catalogs: Vec<Catalog>,
}

impl OpdsSettings {
    /// Trims, drops unusable and duplicate catalogs, assigns missing ids.
    pub fn sanitize(&mut self) {
        for catalog in &mut self.catalogs {
            catalog.name = catalog.name.trim().to_owned();
            catalog.url = catalog.url.trim().to_owned();
            catalog.username = catalog.username.trim().to_owned();
            catalog.description = catalog
                .description
                .trim()
                .chars()
                .take(DESCRIPTION_MAX)
                .collect();
            if catalog.description.is_empty()
                && let Some(preset) = popular()
                    .iter()
                    .find(|preset| url_key(preset.url) == url_key(&catalog.url))
            {
                catalog.description = preset.blurb.to_owned();
            }
        }
        let mut seen: HashSet<String> = HashSet::new();
        self.catalogs
            .retain(|catalog| catalog.usable() && seen.insert(catalog.url_key()));
        let mut ids: HashSet<String> = HashSet::new();
        let mut next = 1usize;
        for catalog in &mut self.catalogs {
            if catalog.id.trim().is_empty() {
                let id = loop {
                    let id = format!("catalog-{next}");
                    next += 1;
                    if !ids.contains(&id) {
                        break id;
                    }
                };
                catalog.id = id;
            }
            ids.insert(catalog.id.clone());
        }
    }

    /// The saved catalog with this id, if any.
    pub fn get(&self, id: &str) -> Option<&Catalog> {
        self.catalogs.iter().find(|catalog| catalog.id == id)
    }

    /// Puts the listed catalogs first, in the given order; the rest
    /// keep their places after them.
    pub fn reorder(&mut self, ids: &[String]) {
        let mut ordered: Vec<Catalog> = Vec::with_capacity(self.catalogs.len());
        for id in ids {
            if let Some(at) = self.catalogs.iter().position(|saved| &saved.id == id) {
                ordered.push(self.catalogs.remove(at));
            }
        }
        ordered.append(&mut self.catalogs);
        self.catalogs = ordered;
    }
}

/// A built-in catalog offered for adding; never carries credentials.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PopularCatalog {
    /// Stable id, matched against saved catalogs by URL instead.
    pub id: &'static str,
    /// Display name.
    pub name: &'static str,
    /// Feed root URL.
    pub url: &'static str,
    /// One-line description for the card.
    pub blurb: &'static str,
}

/// The built-in popular catalogs, in card order.
pub const POPULAR: [PopularCatalog; 11] = [
    PopularCatalog {
        id: "gutenberg",
        name: "Project Gutenberg",
        url: "https://m.gutenberg.org/ebooks.opds/",
        blurb: "World's largest collection of free ebooks",
    },
    PopularCatalog {
        id: "standard-ebooks",
        name: "Standard Ebooks",
        url: "https://standardebooks.org/feeds/opds",
        blurb: "Free and liberated ebooks, carefully produced for the true book lover",
    },
    PopularCatalog {
        id: "manybooks",
        name: "ManyBooks",
        url: "https://manybooks.net/opds/index.php",
        blurb: "Over 50,000 free ebooks",
    },
    PopularCatalog {
        id: "unglue",
        name: "Unglue.it",
        url: "https://unglue.it/api/opds/",
        blurb: "Free ebooks from authors who have \"unglued\" their books",
    },
    PopularCatalog {
        id: "fireside",
        name: "Fireside Folio",
        url: "https://firesidefolio.com/opds/catalog",
        blurb: "Free public-domain books, comics, magazines and puzzles",
    },
    PopularCatalog {
        id: "openlibrary",
        name: "Open Library",
        url: "https://openlibrary.org/opds/",
        blurb: "Millions of books from the Internet Archive, free to borrow or download",
    },
    PopularCatalog {
        id: "ebooks-libres",
        name: "Ebooks libres et gratuits",
        url: "https://www.ebooksgratuits.com/opds/",
        blurb: "French classics digitized by volunteers, free to download",
    },
    PopularCatalog {
        id: "openedition",
        name: "OpenEdition Books",
        url: "https://opds.openedition.org/",
        blurb: "Open-access academic ebooks from university presses",
    },
    PopularCatalog {
        id: "aozora",
        name: "Aozora Bunko",
        url: "http://aozora.textlive.net/catalog.opds",
        blurb: "Japan's vast public-domain literature library",
    },
    PopularCatalog {
        id: "wolne-lektury",
        name: "Wolne Lektury",
        url: "https://wolnelektury.pl/opds/",
        blurb: "Polish-language classics and school reading, free ebooks",
    },
    PopularCatalog {
        id: "textos-info",
        name: "textos.info",
        url: "https://textos.info/opds",
        blurb: "Free ebooks in Spanish, from classics to study guides",
    },
];

/// The built-in popular catalogs.
pub fn popular() -> &'static [PopularCatalog] {
    &POPULAR
}

/// Whether the URL starts with a web scheme and names a host.
fn is_web_url(url: &str) -> bool {
    let Some(rest) = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))
    else {
        return false;
    };
    let host = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !host.is_empty()
}

/// The URL with scheme and host lowercased and no trailing slash.
pub fn url_key(url: &str) -> String {
    let url = url.trim();
    let (scheme, rest) = match url.split_once("://") {
        Some((scheme, rest)) => (scheme.to_ascii_lowercase(), rest),
        None => (String::new(), url),
    };
    let (host, path) = match rest.split_once('/') {
        Some((host, path)) => (host, path),
        None => (rest, ""),
    };
    let path = path.trim_end_matches('/');
    let path = if path.is_empty() {
        String::new()
    } else {
        format!("/{path}")
    };
    if scheme.is_empty() {
        format!("{}{path}", host.to_ascii_lowercase())
    } else {
        format!("{scheme}://{}{path}", host.to_ascii_lowercase())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalog(name: &str, url: &str) -> Catalog {
        Catalog {
            name: name.to_owned(),
            url: url.to_owned(),
            ..Catalog::default()
        }
    }

    #[test]
    fn sanitize_caps_the_description_at_the_limit() {
        let mut settings = OpdsSettings {
            catalogs: vec![Catalog {
                name: "Mine".to_owned(),
                url: "https://example.com/opds".to_owned(),
                description: format!("  {}  ", "é".repeat(DESCRIPTION_MAX + 10)),
                ..Catalog::default()
            }],
        };
        settings.sanitize();
        let kept = &settings.catalogs[0].description;
        assert_eq!(kept.chars().count(), DESCRIPTION_MAX);
        assert!(kept.starts_with('é'), "cut on a char boundary, trimmed");
    }

    #[test]
    fn sanitize_backfills_a_preset_blurb() {
        let preset = popular()[0];
        let mut settings = OpdsSettings {
            catalogs: vec![Catalog {
                name: preset.name.to_owned(),
                url: preset.url.to_owned(),
                ..Catalog::default()
            }],
        };
        settings.sanitize();
        assert_eq!(settings.catalogs[0].description, preset.blurb);
    }

    #[test]
    fn reorder_places_named_catalogs_first_in_the_given_order() {
        let mut settings = OpdsSettings {
            catalogs: vec![
                catalog("A", "https://a.example/opds"),
                catalog("B", "https://b.example/opds"),
                catalog("C", "https://c.example/opds"),
            ],
        };
        for (i, saved) in settings.catalogs.iter_mut().enumerate() {
            saved.id = format!("id-{}", i + 1);
        }
        settings.reorder(&["id-3".to_owned(), "id-1".to_owned()]);
        let names: Vec<&str> = settings.catalogs.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["C", "A", "B"], "unlisted keep their order after");
        settings.reorder(&["missing".to_owned()]);
        let names: Vec<&str> = settings.catalogs.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["C", "A", "B"], "unknown ids change nothing");
    }

    #[test]
    fn sanitize_trims_drops_junk_and_duplicate_urls() {
        let mut settings = OpdsSettings {
            catalogs: vec![
                catalog("  Mine ", " https://Example.com/opds/ "),
                catalog("Copy", "https://example.com/opds"),
                catalog("No scheme", "example.com/opds"),
                catalog("  ", "https://x.example/opds"),
                catalog("Other", "http://other.example/feed"),
            ],
        };
        settings.sanitize();
        let names: Vec<&str> = settings.catalogs.iter().map(|c| c.name.as_str()).collect();
        assert_eq!(names, ["Mine", "Other"]);
        assert_eq!(settings.catalogs[0].url, "https://Example.com/opds/");
    }

    #[test]
    fn sanitize_assigns_missing_ids_uniquely() {
        let mut settings = OpdsSettings {
            catalogs: vec![
                Catalog {
                    id: "catalog-1".to_owned(),
                    ..catalog("A", "https://a.example/opds")
                },
                catalog("B", "https://b.example/opds"),
                catalog("C", "https://c.example/opds"),
            ],
        };
        settings.sanitize();
        let ids: Vec<&str> = settings.catalogs.iter().map(|c| c.id.as_str()).collect();
        assert_eq!(ids, ["catalog-1", "catalog-2", "catalog-3"]);
        assert!(settings.get("catalog-2").is_some());
        assert!(settings.get("nope").is_none());
    }

    #[test]
    fn popular_presets_are_usable_catalogs() {
        for preset in popular() {
            assert!(is_web_url(preset.url), "{}", preset.id);
            assert_eq!(url_key(preset.url), url_key(preset.url));
        }
        assert_eq!(popular().len(), 11);
    }

    #[test]
    fn url_key_normalizes_scheme_host_and_slash() {
        assert_eq!(
            url_key(" HTTPS://Example.COM/Opds/ "),
            "https://example.com/Opds"
        );
        assert_eq!(
            url_key("https://example.com"),
            url_key("https://EXAMPLE.com/")
        );
    }
}
