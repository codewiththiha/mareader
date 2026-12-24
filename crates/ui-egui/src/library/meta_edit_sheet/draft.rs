//! The editor draft: texts and locks, holding no egui types.

use std::collections::{BTreeMap, BTreeSet};

use mareader_engine::backup::Fields;
use mareader_engine::command::Command;
use mareader_engine::library::{Action, BookAction, CatalogCandidate, CatalogQuery};
use mareader_library::{BookId, CatalogMetadata};

use crate::ui_command::Sent;

/// The names locks go by, in the sheet's own order.
pub(super) const FIELDS: &[&str] = &[
    "title",
    "author",
    "subtitle",
    "series",
    "series_index",
    "series_total",
    "publisher",
    "published",
    "language",
    "isbn",
    "identifier",
    "subjects",
    "tags",
    "description",
    "cover_image_url",
];

/// One editor draft: the texts, their locks, and what the file last said.
#[derive(Clone)]
pub(super) struct Draft {
    pub(super) title: String,
    pub(super) author: String,
    pub(super) language: String,
    pub(super) publisher: String,
    pub(super) description: String,
    pub(super) series_index: String,
    pub(super) series_total: String,
    pub(super) metadata: CatalogMetadata,
    pub(super) locked: BTreeSet<String>,
    seed: Fields,
}

/// Takes this one out of the drawing; what is left is the lock's.
pub(super) fn toggler(set: &mut BTreeSet<String>, key: &str) {
    if !set.remove(key) {
        set.insert(key.to_owned());
    }
}

/// "Lock" is what the control will do; "Unlock", what it will undo.
pub(super) fn word(locked: bool) -> &'static str {
    match locked {
        true => "Unlock",
        false => "Lock",
    }
}

/// The editor's seeds: file fields where they say something, else the record.
pub(super) fn draft_from(
    name: &str,
    author: Option<&str>,
    fields: &Fields,
    metadata: &CatalogMetadata,
) -> Draft {
    let pick = |file: &Option<String>, app: &Option<String>| {
        file.clone().or_else(|| app.clone()).unwrap_or_default()
    };
    Draft {
        title: fields.title.clone().unwrap_or_else(|| name.to_owned()),
        author: fields
            .author
            .clone()
            .unwrap_or_else(|| author.unwrap_or_default().to_owned()),
        language: pick(&fields.language, &metadata.language),
        publisher: pick(&fields.publisher, &metadata.publisher),
        description: pick(&fields.description, &metadata.description),
        series_index: metadata.series_index.clone().unwrap_or_default(),
        series_total: metadata
            .series_total
            .map(|total| total.to_string())
            .unwrap_or_default(),
        metadata: metadata.clone(),
        locked: BTreeSet::new(),
        seed: fields.clone(),
    }
}

impl Draft {
    /// Fresh file words land without undoing typing: a text still
    /// showing its seed's words takes the file's; the seed moves too.
    pub(super) fn absorb(&mut self, fields: &Fields, name: &str, author: Option<&str>) {
        if *fields == self.seed {
            return;
        }
        let before = draft_from(name, author, &self.seed, &self.metadata);
        let fresh = draft_from(name, author, fields, &self.metadata);
        if self.title == before.title {
            self.title = fresh.title;
        }
        if self.author == before.author {
            self.author = fresh.author;
        }
        if self.language == before.language {
            self.language = fresh.language;
        }
        if self.publisher == before.publisher {
            self.publisher = fresh.publisher;
        }
        if self.description == before.description {
            self.description = fresh.description;
        }
        self.seed = fields.clone();
    }
}

/// The catalog's asking price: what a search runs on.
pub(super) fn draft_query(draft: &Draft) -> CatalogQuery {
    CatalogQuery {
        title: draft.title.clone(),
        author: draft.author.clone(),
        isbn: draft.metadata.isbn.clone().unwrap_or_default(),
        language: draft.language.clone(),
    }
}

/// The one save: file fields into the file, everything into the library.
pub(super) fn save_draft(book: BookId, draft: &Draft) -> Sent {
    let mut metadata = draft.metadata.clone();
    metadata.language = non_empty(draft.language.clone());
    metadata.publisher = non_empty(draft.publisher.clone());
    metadata.description = non_empty(draft.description.clone());
    metadata.series_index = non_empty(draft.series_index.clone());
    metadata.series_total = draft.series_total.trim().parse::<u32>().ok();
    metadata.subjects = unique_values(&split_values(&metadata.subjects.join(", ")));
    metadata.tags = unique_values(&split_values(&metadata.tags.join(", ")));
    let delta = |now: &str, seed: &Option<String>| {
        let was = seed.clone().unwrap_or_default();
        (now.trim() != was.trim()).then(|| now.to_owned())
    };
    let fields = Fields {
        title: delta(&draft.title, &draft.seed.title),
        author: delta(&draft.author, &draft.seed.author),
        language: delta(&draft.language, &draft.seed.language),
        publisher: delta(&draft.publisher, &draft.seed.publisher),
        description: delta(&draft.description, &draft.seed.description),
    };
    Sent::Engine(Command::Library(Action::Book(BookAction::SaveMetaEdit {
        book,
        title: draft.title.trim().to_owned(),
        author: non_empty(draft.author.clone()),
        fields,
        metadata: Box::new(metadata),
    })))
}

/// A merge plan: field labels a merge would change, unlocked then locked.
pub(super) type MergePlan = (Vec<&'static str>, Vec<&'static str>);

/// Fields a merge would write, split unlocked vs locked.
pub(super) fn merge_changes(draft: &Draft, candidate: &CatalogCandidate) -> MergePlan {
    let mut plan = (Vec::new(), Vec::new());
    let mut offer = |key: &str, label: &'static str, changed: bool| {
        if changed {
            match draft.locked.contains(key) {
                true => plan.1.push(label),
                false => plan.0.push(label),
            }
        }
    };
    let opt = |source: &Option<String>, target: &Option<String>| {
        source.as_deref().is_some_and(|s| !s.trim().is_empty()) && source != target
    };
    let text = |source: &Option<String>, target: &str| {
        source.as_deref().is_some_and(|s| !s.trim().is_empty()) && source.as_deref() != Some(target)
    };
    let meta = &candidate.metadata;
    offer(
        "title",
        "Title",
        !candidate.title.trim().is_empty() && candidate.title != draft.title,
    );
    if let Some(author) = &candidate.author {
        offer(
            "author",
            "Author",
            !author.trim().is_empty() && *author != draft.author,
        );
    }
    offer(
        "subtitle",
        "Subtitle",
        opt(&meta.subtitle, &draft.metadata.subtitle),
    );
    offer(
        "series",
        "Series",
        opt(&meta.series, &draft.metadata.series),
    );
    offer(
        "publisher",
        "Publisher",
        text(&meta.publisher, &draft.publisher),
    );
    offer(
        "published",
        "Date",
        opt(&meta.published, &draft.metadata.published),
    );
    offer(
        "language",
        "Language",
        text(&meta.language, &draft.language),
    );
    offer("isbn", "ISBN", opt(&meta.isbn, &draft.metadata.isbn));
    offer(
        "identifier",
        "Identifier",
        opt(&meta.identifier, &draft.metadata.identifier),
    );
    offer(
        "description",
        "Description",
        opt(&meta.description, &draft.metadata.description),
    );
    offer(
        "cover",
        "Cover",
        opt(&meta.cover_image_url, &draft.metadata.cover_image_url),
    );
    offer(
        "subjects",
        "Subjects",
        !meta.subjects.is_empty() && meta.subjects != draft.metadata.subjects,
    );
    offer(
        "tags",
        "Tags",
        !meta.tags.is_empty() && meta.tags != draft.metadata.tags,
    );
    plan
}

pub(super) fn merge_candidate(draft: &mut Draft, candidate: &CatalogCandidate) {
    if !draft.locked.contains("title") && !candidate.title.trim().is_empty() {
        draft.title = candidate.title.clone();
    }
    if !draft.locked.contains("author")
        && let Some(author) = &candidate.author
        && !author.trim().is_empty()
    {
        draft.author = author.clone();
    }
    merge_option(
        &mut draft.metadata.subtitle,
        &candidate.metadata.subtitle,
        "subtitle",
        &draft.locked,
    );
    merge_option(
        &mut draft.metadata.series,
        &candidate.metadata.series,
        "series",
        &draft.locked,
    );
    merge_text(
        &mut draft.publisher,
        &candidate.metadata.publisher,
        "publisher",
        &draft.locked,
    );
    merge_option(
        &mut draft.metadata.published,
        &candidate.metadata.published,
        "published",
        &draft.locked,
    );
    merge_text(
        &mut draft.language,
        &candidate.metadata.language,
        "language",
        &draft.locked,
    );
    merge_option(
        &mut draft.metadata.isbn,
        &candidate.metadata.isbn,
        "isbn",
        &draft.locked,
    );
    merge_option(
        &mut draft.metadata.identifier,
        &candidate.metadata.identifier,
        "identifier",
        &draft.locked,
    );
    merge_text(
        &mut draft.description,
        &candidate.metadata.description,
        "description",
        &draft.locked,
    );
    merge_option(
        &mut draft.metadata.cover_image_url,
        &candidate.metadata.cover_image_url,
        "cover_image_url",
        &draft.locked,
    );
    if !draft.locked.contains("subjects") && !candidate.metadata.subjects.is_empty() {
        draft.metadata.subjects = candidate.metadata.subjects.clone();
    }
    if !draft.locked.contains("tags") && !candidate.metadata.tags.is_empty() {
        draft.metadata.tags = candidate.metadata.tags.clone();
    }
}

fn merge_option(
    target: &mut Option<String>,
    source: &Option<String>,
    key: &str,
    locked: &BTreeSet<String>,
) {
    if !locked.contains(key)
        && let Some(source) = source.as_ref().filter(|value| !value.trim().is_empty())
    {
        *target = Some(source.as_str().to_owned());
    }
}

fn merge_text(target: &mut String, source: &Option<String>, key: &str, locked: &BTreeSet<String>) {
    if !locked.contains(key)
        && let Some(source) = source.as_ref().filter(|value| !value.trim().is_empty())
    {
        *target = source.as_str().to_owned();
    }
}

pub(super) fn non_empty(value: String) -> Option<String> {
    (!value.trim().is_empty()).then(|| value.trim().to_owned())
}

fn unique_values(values: &[String]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    values
        .iter()
        .map(|value| value.trim())
        .filter(|value| !value.is_empty())
        .filter(|value| seen.insert(value.to_lowercase()))
        .map(str::to_owned)
        .collect()
}

fn split_values(value: &str) -> Vec<String> {
    if value.trim().is_empty() {
        return Vec::new();
    }
    value
        .split([',', ';', '，', '、'])
        .map(|part| part.trim().to_owned())
        .collect()
}

/// The typing-friendly twin: keeps an empty tail so commas stand still.
pub(super) fn split_loose(value: &str) -> Vec<String> {
    value
        .split([',', ';', '，', '、'])
        .map(|part| part.trim().to_owned())
        .collect()
}

pub(super) fn validate(draft: &Draft) -> BTreeMap<String, String> {
    let mut errors = BTreeMap::new();
    if draft.title.trim().is_empty() {
        errors.insert("title".into(), "Title is required.".into());
    }
    if draft.author.trim().is_empty() {
        errors.insert("author".into(), "Author is required.".into());
    }
    if let Some(isbn) = draft.metadata.isbn.as_ref()
        && !isbn.trim().is_empty()
        && !valid_isbn(isbn)
    {
        errors.insert("isbn".into(), "Enter a valid ISBN-10 or ISBN-13.".into());
    }
    if let Some(date) = draft.metadata.published.as_ref()
        && !date.trim().is_empty()
        && !valid_date(date)
    {
        errors.insert(
            "published".into(),
            "Use YYYY, YYYY-MM, or YYYY-MM-DD.".into(),
        );
    }
    if !draft.language.trim().is_empty() && !valid_language(&draft.language) {
        errors.insert(
            "language".into(),
            "Use a language code such as en or zh-CN.".into(),
        );
    }
    if !draft.series_index.trim().is_empty()
        && !draft
            .series_index
            .trim()
            .parse::<f64>()
            .is_ok_and(|value| value.is_finite() && value >= 0.0)
    {
        errors.insert(
            "series_index".into(),
            "Series index must be a non-negative number.".into(),
        );
    }
    if !draft.series_total.trim().is_empty()
        && !draft
            .series_total
            .trim()
            .parse::<u32>()
            .is_ok_and(|total| total > 0)
    {
        errors.insert(
            "series_total".into(),
            "Total in series must be a positive integer.".into(),
        );
    }
    errors
}

fn valid_language(value: &str) -> bool {
    let mut parts = value.trim().split('-');
    let language = parts.next().unwrap_or_default();
    let region = parts.next();
    parts.next().is_none()
        && (2..=3).contains(&language.len())
        && language.bytes().all(|byte| byte.is_ascii_alphabetic())
        && region.is_none_or(|code| {
            (2..=4).contains(&code.len()) && code.bytes().all(|byte| byte.is_ascii_alphabetic())
        })
}

fn valid_date(value: &str) -> bool {
    let parts: Vec<&str> = value.trim().split('-').collect();
    let year = parts.first().and_then(|part| part.parse::<i32>().ok());
    let Some(year) = year.filter(|year| (1000..=9999).contains(year)) else {
        return false;
    };
    match parts.as_slice() {
        [_] => true,
        [_, month] => month
            .parse::<u32>()
            .is_ok_and(|month| (1..=12).contains(&month)),
        [_, month, day] => {
            let (Ok(month), Ok(day)) = (month.parse::<u32>(), day.parse::<u32>()) else {
                return false;
            };
            let days = match month {
                1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
                4 | 6 | 9 | 11 => 30,
                2 if year % 400 == 0 || (year % 4 == 0 && year % 100 != 0) => 29,
                2 => 28,
                _ => return false,
            };
            (1..=days).contains(&day)
        }
        _ => false,
    }
}

fn valid_isbn(value: &str) -> bool {
    let cleaned: String = value
        .chars()
        .filter(|ch| *ch != '-' && !ch.is_whitespace())
        .collect();
    let bytes = cleaned.as_bytes();
    match bytes.len() {
        10 => {
            let mut sum = 0u32;
            for (index, byte) in bytes.iter().take(9).enumerate() {
                let Some(digit) = (*byte as char).to_digit(10) else {
                    return false;
                };
                let weight = u32::try_from(10 - index).unwrap_or(0);
                sum += digit * weight;
            }
            let Some(check) = bytes.get(9) else {
                return false;
            };
            let check = match *check {
                b'X' | b'x' => 10,
                digit if digit.is_ascii_digit() => u32::from(digit - b'0'),
                _ => return false,
            };
            (sum + check).is_multiple_of(11)
        }
        13 => {
            let mut sum = 0u32;
            for (index, byte) in bytes.iter().take(12).enumerate() {
                if !byte.is_ascii_digit() {
                    return false;
                }
                let digit = u32::from(*byte - b'0');
                sum += digit * if index % 2 == 0 { 1 } else { 3 };
            }
            let Some(check) = bytes.get(12).filter(|byte| byte.is_ascii_digit()) else {
                return false;
            };
            (10 - sum % 10) % 10 == u32::from(*check - b'0')
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::{
        CatalogMetadata, Draft, draft_from, merge_candidate, split_values, unique_values,
        valid_date, valid_isbn, valid_language, validate,
    };
    use mareader_engine::backup::Fields;
    use std::collections::BTreeSet;

    fn draft() -> Draft {
        Draft {
            title: "Book".into(),
            author: "Author".into(),
            language: String::new(),
            publisher: String::new(),
            description: String::new(),
            series_index: String::new(),
            series_total: String::new(),
            metadata: CatalogMetadata::default(),
            locked: BTreeSet::new(),
            seed: Fields::default(),
        }
    }

    #[test]
    fn absorb_keeps_typed_words_and_takes_the_files_rest() {
        let seed = Fields {
            title: Some("Record title".into()),
            author: Some("Record author".into()),
            ..Fields::default()
        };
        let mut value = draft_from(
            "Record title",
            Some("Record author"),
            &seed,
            &CatalogMetadata::default(),
        );
        value.title = "Typed title".into();
        let file = Fields {
            title: Some("File title".into()),
            author: Some("File author".into()),
            language: Some("de".into()),
            ..Fields::default()
        };
        value.absorb(&file, "Record title", Some("Record author"));
        assert_eq!(value.title, "Typed title", "typed words stay");
        assert_eq!(value.author, "File author", "untouched words follow");
        assert_eq!(value.language, "de");
        value.absorb(&file, "Record title", Some("Record author"));
        assert_eq!(value.title, "Typed title", "absorbing twice is a no-op");
    }

    #[test]
    fn validates_isbn_dates_and_language_codes() {
        assert!(valid_isbn("978-0-306-40615-7"));
        assert!(valid_isbn("0-306-40615-2"));
        assert!(!valid_isbn("978-0-306-40615-8"));
        assert!(valid_date("2026"));
        assert!(valid_date("2024-02-29"));
        assert!(!valid_date("2025-02-29"));
        assert!(valid_language("zh-CN"));
        assert!(!valid_language("english"));
    }

    #[test]
    fn splits_tags_and_subjects_on_common_separators() {
        assert_eq!(
            split_values("one, two; 三、four"),
            ["one", "two", "三", "four"]
        );
        assert!(split_values("  ").is_empty());
    }

    #[test]
    fn save_values_are_trimmed_and_deduplicated_without_case_duplicates() {
        let values = [
            "Poetry".into(),
            " poetry ".into(),
            "History".into(),
            "".into(),
        ];
        assert_eq!(unique_values(&values), ["Poetry", "History"]);
    }

    #[test]
    fn provider_merge_preserves_empty_values_and_respects_field_locks() {
        let mut value = draft();
        value.title = "My chosen title".into();
        value.locked.insert("title".into());
        value.publisher = "Existing publisher".into();
        let candidate = mareader_engine::library::CatalogCandidate {
            provider: "Open Library".into(),
            confidence: 90,
            title: "Provider title".into(),
            author: Some("Provider author".into()),
            metadata: CatalogMetadata {
                publisher: None,
                isbn: Some("9780306406157".into()),
                ..CatalogMetadata::default()
            },
        };
        merge_candidate(&mut value, &candidate);
        assert_eq!(value.title, "My chosen title");
        assert_eq!(value.author, "Provider author");
        assert_eq!(value.publisher, "Existing publisher");
        assert_eq!(value.metadata.isbn.as_deref(), Some("9780306406157"));
    }

    #[test]
    fn required_fields_and_numeric_series_values_block_invalid_save() {
        let mut value = draft();
        value.title.clear();
        value.series_index = "NaN".into();
        value.series_total = "0".into();
        let errors = validate(&value);
        assert!(errors.contains_key("title"));
        assert!(errors.contains_key("series_index"));
        assert!(errors.contains_key("series_total"));
    }
}
