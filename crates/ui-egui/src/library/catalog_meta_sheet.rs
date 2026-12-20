//! Edits app-owned metadata without rewriting the source file.

use std::collections::{BTreeMap, BTreeSet};

use egui::{Id, Ui};
use mareader_library::{BookId, CatalogMetadata};

use crate::modal::{buttons, primary, title};
use crate::theme::Tokens;
use crate::ui_command::Sent;
use mareader_engine::command::Command;
use mareader_engine::library::{Action, BookAction, CatalogCandidate, CatalogLookup, CatalogQuery};

const WIDTH: f32 = 460.0;
const FIELDS: &[&str] = &[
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

#[derive(Clone)]
struct Draft {
    title: String,
    author: String,
    series_index: String,
    series_total: String,
    metadata: CatalogMetadata,
    locked: BTreeSet<String>,
}

/// Shows app-owned book details, seeded from the library record.
pub(super) fn show(
    ui: &mut Ui,
    book: BookId,
    initial_title: &str,
    initial_author: Option<&str>,
    initial_metadata: &CatalogMetadata,
    lookup: &CatalogLookup,
    t: &Tokens,
) -> Option<Sent> {
    ui.set_width(WIDTH.min(ui.ctx().content_rect().width() - 80.0).max(280.0));
    title(ui, "Book details", t);
    let key = Id::unique(("catalog-meta-sheet", book));
    let mut draft = ui.data_mut(|data| {
        data.get_temp_mut_or_insert_with(key, || {
            draft_from(initial_title, initial_author, initial_metadata)
        })
        .clone()
    });
    let original = draft_from(initial_title, initial_author, initial_metadata);
    let mut errors = BTreeMap::new();
    let mut action = None;
    let mut close_draft = false;
    let has_locked = !draft.locked.is_empty();
    let all_locked = draft.locked.len() == FIELDS.len();
    ui.horizontal(|ui| {
        if ui
            .add_enabled(has_locked, egui::Button::new("Unlock All"))
            .clicked()
        {
            draft.locked.clear();
        }
        if ui
            .add_enabled(!all_locked, egui::Button::new("Lock All"))
            .clicked()
        {
            draft.locked = FIELDS.iter().map(|field| (*field).to_owned()).collect();
        }
    });
    let max_height = (ui.ctx().content_rect().height() - 150.0).max(180.0);
    egui::ScrollArea::vertical()
        .max_height(max_height)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 6.0;
            field(ui, "Title", "title", &mut draft.title, &mut draft.locked);
            field(ui, "Author", "author", &mut draft.author, &mut draft.locked);
            optional_field(
                ui,
                "Subtitle",
                "subtitle",
                &mut draft.metadata.subtitle,
                &mut draft.locked,
            );
            optional_field(
                ui,
                "Series",
                "series",
                &mut draft.metadata.series,
                &mut draft.locked,
            );
            field(
                ui,
                "Series index",
                "series_index",
                &mut draft.series_index,
                &mut draft.locked,
            );
            field(
                ui,
                "Total in series",
                "series_total",
                &mut draft.series_total,
                &mut draft.locked,
            );
            optional_field(
                ui,
                "Publisher",
                "publisher",
                &mut draft.metadata.publisher,
                &mut draft.locked,
            );
            optional_field(
                ui,
                "Published",
                "published",
                &mut draft.metadata.published,
                &mut draft.locked,
            );
            optional_field(
                ui,
                "Language",
                "language",
                &mut draft.metadata.language,
                &mut draft.locked,
            );
            optional_field(
                ui,
                "ISBN",
                "isbn",
                &mut draft.metadata.isbn,
                &mut draft.locked,
            );
            optional_field(
                ui,
                "Identifier",
                "identifier",
                &mut draft.metadata.identifier,
                &mut draft.locked,
            );
            let mut subjects = draft.metadata.subjects.join(", ");
            if field(ui, "Subjects", "subjects", &mut subjects, &mut draft.locked) {
                draft.metadata.subjects = split_values(&subjects);
            }
            let mut tags = draft.metadata.tags.join(", ");
            if field(ui, "Tags", "tags", &mut tags, &mut draft.locked) {
                draft.metadata.tags = split_values(&tags);
            }
            multiline_field(
                ui,
                "Description",
                "description",
                &mut draft.metadata.description,
                &mut draft.locked,
            );
            optional_field(
                ui,
                "Cover image URL",
                "cover_image_url",
                &mut draft.metadata.cover_image_url,
                &mut draft.locked,
            );
            errors = validate(&draft);
            for error in errors.values() {
                ui.colored_label(ui.visuals().error_fg_color, error);
            }
            ui.separator();
            ui.label("Search Open Library using your current title, author, ISBN, and language.");
            ui.label("These terms are sent to Open Library; saved edits remain in your library.");
            let query = CatalogQuery {
                title: draft.title.clone(),
                author: draft.author.clone(),
                isbn: draft.metadata.isbn.clone().unwrap_or_default(),
                language: draft.metadata.language.clone().unwrap_or_default(),
            };
            if ui.button("Auto-Retrieve").clicked() {
                action = Some(Sent::Engine(Command::Library(
                    Action::LookupCatalogMetadata {
                        book,
                        query: Box::new(query.clone()),
                    },
                )));
            }
            match lookup {
                CatalogLookup::Idle => {}
                CatalogLookup::Searching(active) if active == &query => {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label("Searching Open Library…");
                    });
                }
                CatalogLookup::Failed {
                    query: active,
                    message,
                } if active == &query => {
                    ui.colored_label(ui.visuals().error_fg_color, message);
                }
                CatalogLookup::Results {
                    query: active,
                    candidates,
                } if active == &query => {
                    if candidates.is_empty() {
                        ui.label("No catalog matches.");
                    }
                    for candidate in candidates {
                        if candidate_card(ui, candidate) {
                            merge_candidate(&mut draft, candidate);
                        }
                    }
                }
                CatalogLookup::Searching(_)
                | CatalogLookup::Results { .. }
                | CatalogLookup::Failed { .. } => {
                    ui.label(
                        "The draft changed after this lookup; search again for current details.",
                    );
                }
            }
        });

    ui.horizontal(|ui| {
        buttons(ui, |ui| {
            if ui.button("Reset").clicked() {
                draft = original.clone();
            }
            let save = ui.add_enabled_ui(errors.is_empty(), |ui| primary(ui, "Save", t.accent, t));
            if save.inner.clicked() {
                close_draft = true;
                let mut metadata = draft.metadata.clone();
                metadata.subjects = unique_values(&metadata.subjects);
                metadata.tags = unique_values(&metadata.tags);
                metadata.series_index = non_empty(draft.series_index.clone());
                metadata.series_total = draft.series_total.trim().parse::<u32>().ok();
                action = Some(Sent::Engine(Command::Library(Action::Book(
                    BookAction::SaveCatalogMetadata {
                        book,
                        title: draft.title.clone(),
                        author: non_empty(draft.author.clone()),
                        metadata: Box::new(metadata),
                    },
                ))));
            }
            if ui.button("Cancel").clicked() {
                close_draft = true;
                action = Some(Sent::Engine(Command::Library(Action::CloseSheet)));
            }
        });
    });
    ui.data_mut(|data| {
        if close_draft {
            data.remove::<Draft>(key);
        } else {
            data.insert_temp(key, draft);
        }
    });
    action
}

fn candidate_card(ui: &mut Ui, candidate: &CatalogCandidate) -> bool {
    let mut merge = false;
    ui.group(|ui| {
        ui.horizontal(|ui| {
            ui.label(format!(
                "{} · {}%",
                candidate.provider, candidate.confidence
            ));
            if ui.button("Merge into draft").clicked() {
                merge = true;
            }
        });
        ui.strong(&candidate.title);
        if let Some(author) = &candidate.author {
            ui.label(format!("Author: {author}"));
        }
        let preview = [
            candidate.metadata.publisher.as_deref(),
            candidate.metadata.published.as_deref(),
            candidate.metadata.isbn.as_deref(),
        ]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" · ");
        if !preview.is_empty() {
            ui.label(preview);
        }
    });
    merge
}

fn merge_candidate(draft: &mut Draft, candidate: &CatalogCandidate) {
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
    merge_option(
        &mut draft.metadata.publisher,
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
    merge_option(
        &mut draft.metadata.language,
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
    merge_option(
        &mut draft.metadata.description,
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

fn draft_from(title: &str, author: Option<&str>, metadata: &CatalogMetadata) -> Draft {
    Draft {
        title: title.to_owned(),
        author: author.unwrap_or_default().to_owned(),
        series_index: metadata.series_index.clone().unwrap_or_default(),
        series_total: metadata
            .series_total
            .map(|total| total.to_string())
            .unwrap_or_default(),
        metadata: metadata.clone(),
        locked: BTreeSet::new(),
    }
}

fn field(
    ui: &mut Ui,
    label: &str,
    key: &str,
    value: &mut String,
    locked: &mut BTreeSet<String>,
) -> bool {
    let is_locked = locked.contains(key);
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.label(label);
        let width = (ui.available_width() - 38.0).max(80.0);
        let response = ui.add_enabled(
            !is_locked,
            egui::TextEdit::singleline(value).desired_width(width),
        );
        let input_label = format!("{label} value");
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, &input_label));
        changed = response.changed();
        toggle_lock(ui, label, key, locked, is_locked);
    });
    changed
}

fn optional_field(
    ui: &mut Ui,
    label: &str,
    key: &str,
    value: &mut Option<String>,
    locked: &mut BTreeSet<String>,
) {
    let mut text = value.clone().unwrap_or_default();
    if field(ui, label, key, &mut text, locked) {
        *value = non_empty(text);
    }
}

fn multiline_field(
    ui: &mut Ui,
    label: &str,
    key: &str,
    value: &mut Option<String>,
    locked: &mut BTreeSet<String>,
) {
    let is_locked = locked.contains(key);
    let mut text = value.clone().unwrap_or_default();
    let mut changed = false;
    ui.vertical(|ui| {
        ui.horizontal(|ui| {
            ui.label(label);
            toggle_lock(ui, label, key, locked, is_locked);
        });
        let response = ui.add_enabled(
            !is_locked,
            egui::TextEdit::multiline(&mut text).desired_rows(4),
        );
        let input_label = format!("{label} value");
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::MultilineTextInput, true, &input_label)
        });
        changed = response.changed();
    });
    if changed {
        *value = non_empty(text);
    }
}

fn toggle_lock(
    ui: &mut Ui,
    field: &str,
    key: &str,
    locked: &mut BTreeSet<String>,
    is_locked: bool,
) {
    let (icon, label) = if is_locked {
        ("🔒", format!("Unlock {field}"))
    } else {
        ("🔓", format!("Lock {field}"))
    };
    let response = ui.button(icon).on_hover_text(label.clone());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if response.clicked() {
        if is_locked {
            locked.remove(key);
        } else {
            locked.insert(key.to_owned());
        }
    }
}

fn non_empty(value: String) -> Option<String> {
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

fn validate(draft: &Draft) -> BTreeMap<String, String> {
    let mut errors = BTreeMap::new();
    if draft.title.trim().is_empty() {
        errors.insert("title".into(), "Title is required.".into());
    }
    if draft.author.trim().is_empty() {
        errors.insert("author".into(), "Author is required.".into());
    }
    if let Some(isbn) = &draft.metadata.isbn
        && !isbn.trim().is_empty()
        && !valid_isbn(isbn)
    {
        errors.insert("isbn".into(), "Enter a valid ISBN-10 or ISBN-13.".into());
    }
    if let Some(date) = &draft.metadata.published
        && !date.trim().is_empty()
        && !valid_date(date)
    {
        errors.insert(
            "published".into(),
            "Use YYYY, YYYY-MM, or YYYY-MM-DD.".into(),
        );
    }
    if let Some(language) = &draft.metadata.language
        && !language.trim().is_empty()
        && !valid_language(language)
    {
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
        CatalogCandidate, CatalogMetadata, Draft, merge_candidate, split_values, unique_values,
        valid_date, valid_isbn, valid_language, validate,
    };
    use std::collections::BTreeSet;

    fn draft() -> Draft {
        Draft {
            title: "Book".into(),
            author: "Author".into(),
            series_index: String::new(),
            series_total: String::new(),
            metadata: CatalogMetadata::default(),
            locked: BTreeSet::new(),
        }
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
        value.metadata.publisher = Some("Existing publisher".into());
        let candidate = CatalogCandidate {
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
        assert_eq!(
            value.metadata.publisher.as_deref(),
            Some("Existing publisher")
        );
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
