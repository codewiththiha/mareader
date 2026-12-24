//! Online catalogs: the user's OPDS libraries and the built-in popular ones.

use serde::{Deserialize, Serialize};
use std::collections::HashSet;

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
    /// A short note on the catalog card; empty when none was given.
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
pub const POPULAR: [PopularCatalog; 5] = [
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
        assert_eq!(popular().len(), 5);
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
