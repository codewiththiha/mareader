//! Bounded, draft-only Open Library search used by the catalog editor.

use super::{CatalogCandidate, CatalogQuery};

#[cfg(not(target_arch = "wasm32"))]
const MAX_RESPONSE: u64 = 384 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_COVER_BYTES: u64 = 16 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_RESULTS: usize = 5;
#[cfg(not(target_arch = "wasm32"))]
const FIELDS: &str = "key,title,subtitle,author_name,series,first_publish_year,publisher,language,isbn,subject,cover_i";

/// Searches Open Library with a capped response and isolated provider errors.
pub(super) fn search(query: &CatalogQuery) -> Result<Vec<CatalogCandidate>, String> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = query;
        Err("Catalog lookup is available in the desktop app only.".into())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        search_native(query)
    }
}

/// The first candidate's cover art as raw bytes, when a search finds one.
#[cfg(not(target_arch = "wasm32"))]
pub fn cover(query: &CatalogQuery) -> Option<Vec<u8>> {
    let found = search(query).ok()?;
    let url = found
        .iter()
        .find_map(|c| c.metadata.cover_image_url.clone())?;
    mareader_fetch::get_bytes(&url, MAX_COVER_BYTES, &[]).ok()
}

#[cfg(target_arch = "wasm32")]
pub fn cover(query: &CatalogQuery) -> Option<Vec<u8>> {
    let _ = query;
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn search_native(query: &CatalogQuery) -> Result<Vec<CatalogCandidate>, String> {
    if query.title.trim().is_empty()
        && query.author.trim().is_empty()
        && query.isbn.trim().is_empty()
    {
        return Err("Enter a title, author, or ISBN before searching.".into());
    }
    let mut params = Vec::new();
    add_param(&mut params, "title", &query.title);
    add_param(&mut params, "author", &query.author);
    add_param(&mut params, "isbn", &query.isbn);
    add_param(&mut params, "lang", &query.language);
    params.push(format!("limit={MAX_RESULTS}&fields={FIELDS}"));
    let url = format!("https://openlibrary.org/search.json?{}", params.join("&"));
    let body = mareader_fetch::get_text(&url, MAX_RESPONSE, &[("Accept", "application/json")])
        .map_err(|error| {
            if error.to_ascii_lowercase().contains("rate limit") {
                "Open Library is rate-limiting searches; try again later.".to_owned()
            } else {
                format!("Open Library lookup failed: {error}")
            }
        })?;
    parse_response(&body, query)
}

#[cfg(not(target_arch = "wasm32"))]
fn parse_response(body: &str, query: &CatalogQuery) -> Result<Vec<CatalogCandidate>, String> {
    let root: serde_json::Value = serde_json::from_str(body)
        .map_err(|_| "Open Library returned malformed data.".to_owned())?;
    let docs = root
        .get("docs")
        .and_then(serde_json::Value::as_array)
        .ok_or_else(|| "Open Library returned an unexpected response.".to_owned())?;
    let mut candidates = Vec::new();
    for doc in docs.iter().take(MAX_RESULTS) {
        let title = text(doc.get("title"));
        if title.is_empty() {
            continue;
        }
        let author = first_text(doc.get("author_name"));
        let isbns = texts(doc.get("isbn"));
        let asked_isbn = clean_isbn(&query.isbn);
        let isbn = isbns
            .iter()
            .find(|candidate| !asked_isbn.is_empty() && clean_isbn(candidate) == asked_isbn)
            .cloned()
            .or_else(|| isbns.into_iter().next());
        let cover_image_url = doc
            .get("cover_i")
            .and_then(serde_json::Value::as_i64)
            .filter(|id| *id > 0)
            .map(|id| format!("https://covers.openlibrary.org/b/id/{id}-L.jpg"));
        let metadata = mareader_library::CatalogMetadata {
            subtitle: optional_text(doc.get("subtitle")),
            series: first_text_opt(doc.get("series")),
            identifier: optional_text(doc.get("key")),
            publisher: first_text_opt(doc.get("publisher")),
            published: doc
                .get("first_publish_year")
                .and_then(serde_json::Value::as_i64)
                .map(|year| year.to_string()),
            language: first_text_opt(doc.get("language")).or_else(|| {
                non_empty(&query.language).map(|language| language.to_ascii_lowercase())
            }),
            isbn,
            subjects: texts(doc.get("subject")).into_iter().take(12).collect(),
            cover_image_url,
            ..mareader_library::CatalogMetadata::default()
        };
        let confidence = confidence(query, &title, author.as_deref(), &metadata);
        candidates.push(CatalogCandidate {
            provider: "Open Library".into(),
            confidence,
            title,
            author,
            metadata,
        });
    }
    candidates.sort_by_key(|candidate| std::cmp::Reverse(candidate.confidence));
    Ok(candidates)
}

#[cfg(not(target_arch = "wasm32"))]
fn add_param(params: &mut Vec<String>, key: &str, value: &str) {
    let value = value.trim();
    if value.is_empty() {
        return;
    }
    let encoded = value
        .bytes()
        .map(|byte| match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                char::from(byte).to_string()
            }
            other => format!("%{other:02X}"),
        })
        .collect::<String>();
    params.push(format!("{key}={encoded}"));
}

#[cfg(not(target_arch = "wasm32"))]
fn text(value: Option<&serde_json::Value>) -> String {
    value
        .and_then(serde_json::Value::as_str)
        .unwrap_or_default()
        .trim()
        .to_owned()
}

#[cfg(not(target_arch = "wasm32"))]
fn optional_text(value: Option<&serde_json::Value>) -> Option<String> {
    non_empty(&text(value))
}

#[cfg(not(target_arch = "wasm32"))]
fn non_empty(value: &str) -> Option<String> {
    let value = value.trim();
    (!value.is_empty()).then(|| value.to_owned())
}

#[cfg(not(target_arch = "wasm32"))]
fn texts(value: Option<&serde_json::Value>) -> Vec<String> {
    value
        .and_then(serde_json::Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn first_text(value: Option<&serde_json::Value>) -> Option<String> {
    texts(value).into_iter().next()
}

#[cfg(not(target_arch = "wasm32"))]
fn first_text_opt(value: Option<&serde_json::Value>) -> Option<String> {
    first_text(value)
}

#[cfg(not(target_arch = "wasm32"))]
fn clean_isbn(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_ascii_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(not(target_arch = "wasm32"))]
fn confidence(
    query: &CatalogQuery,
    title: &str,
    author: Option<&str>,
    metadata: &mareader_library::CatalogMetadata,
) -> u8 {
    let title = normalize(title);
    let asked_title = normalize(&query.title);
    let mut score = if asked_title.is_empty() {
        35
    } else if title == asked_title {
        65
    } else if title.contains(&asked_title) || asked_title.contains(&title) {
        47
    } else {
        20
    };
    let asked_author = normalize(&query.author);
    if let Some(author) = author.map(normalize).filter(|_| !asked_author.is_empty()) {
        score += if author == asked_author {
            20
        } else if author.contains(&asked_author) || asked_author.contains(&author) {
            12
        } else {
            0
        };
    }
    if let (Some(asked), Some(found)) = (non_empty(&query.isbn), metadata.isbn.as_deref()) {
        score += if clean_isbn(&asked) == clean_isbn(found) {
            30
        } else {
            0
        };
    }
    if metadata.cover_image_url.is_some() {
        score += 5;
    }
    score.min(100)
}

#[cfg(not(target_arch = "wasm32"))]
fn normalize(value: &str) -> String {
    value
        .chars()
        .filter(|ch| ch.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::{confidence, normalize, parse_response};
    use crate::library::CatalogQuery;
    use mareader_library::CatalogMetadata;

    #[test]
    fn confidence_is_deterministic_and_rewards_exact_isbn_and_title() {
        let query = CatalogQuery {
            title: "A Book".into(),
            author: "Writer".into(),
            isbn: "9780306406157".into(),
            language: String::new(),
        };
        let mut metadata = CatalogMetadata {
            isbn: Some("978-0-306-40615-7".into()),
            cover_image_url: Some("https://example.invalid/cover".into()),
            ..CatalogMetadata::default()
        };
        let exact = confidence(&query, "A Book", Some("Writer"), &metadata);
        assert_eq!(exact, 100);
        metadata.isbn = None;
        assert!(confidence(&query, "A Book", Some("Writer"), &metadata) < exact);
    }

    #[test]
    fn parses_capped_provider_fields_and_handles_bad_payloads() {
        let query = CatalogQuery {
            title: "The Raven".into(),
            author: "Poe".into(),
            isbn: String::new(),
            language: "en".into(),
        };
        let body = r#"{"docs":[{"key":"/works/OL123W","title":"The Raven","author_name":["Edgar Allan Poe"],"series":["Poems"],"first_publish_year":1845,"publisher":["House"],"isbn":["0123456789"],"subject":["Poetry"],"cover_i":42}] }"#;
        let result = parse_response(body, &query);
        assert!(result.as_ref().is_ok_and(|items| {
            items.len() == 1
                && items[0].title == "The Raven"
                && items[0].author.as_deref() == Some("Edgar Allan Poe")
                && items[0].metadata.publisher.as_deref() == Some("House")
                && items[0].metadata.series.as_deref() == Some("Poems")
                && items[0].metadata.identifier.as_deref() == Some("/works/OL123W")
                && items[0].metadata.published.as_deref() == Some("1845")
                && items[0].metadata.cover_image_url.as_deref()
                    == Some("https://covers.openlibrary.org/b/id/42-L.jpg")
        }));
        assert!(parse_response("not-json", &query).is_err());
        assert!(parse_response("{}", &query).is_err());
    }

    #[test]
    fn matching_normalization_ignores_punctuation_and_case() {
        assert_eq!(
            normalize("The Raven: A Poem!"),
            normalize("the raven a poem")
        );
    }
}
