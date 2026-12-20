//! The metadata editor sheet: what a book says about itself, form first.

use std::collections::{BTreeMap, BTreeSet};

use egui::{Align, Id, Layout, RichText, Ui, UiBuilder};
use mareader_engine::backup::Fields;
use mareader_engine::command::Command;
use mareader_engine::library::{
    Action, BookAction, CatalogCandidate, CatalogLookup, CatalogQuery, State as LibraryState,
};
use mareader_library::{BookId, CatalogMetadata, Format};

use crate::icons::Icon;
use crate::library::covers::Covers;
use crate::modal;
use crate::shared::{self, input, input_multiline};
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, LibraryDialog, Sent, UiCommand};

/// The cover column's 2:3 slot.
const COVER: egui::Vec2 = egui::vec2(156.0, 234.0);

/// The names locks go by, in the sheet's own order.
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

/// What the empty fields ask for, so the form carries its own help.
const SUBTITLE: &str = "Enter book subtitle";
const SERIES: &str = "Enter series name";
const SERIES_INDEX: &str = "Enter series index";
const TOTAL: &str = "Enter total books in series";
const ISBN: &str = "9780123456789";
const PUBLISHER: &str = "Enter publisher";
const PUBLISHED: &str = "2012-01-17";
const LANGUAGE: &str = "en-US";
const IDENTIFIER: &str = "code.google.com.epub-samples.";
const SUBJECTS: &str = "Fiction, Science, History";
const TAGS: &str = "Favorites, To Read";
const DESCRIPTION: &str = "Enter book description";

/// One editor draft: the texts, their locks, and what the file last said.
#[derive(Clone)]
struct Draft {
    title: String,
    author: String,
    language: String,
    publisher: String,
    description: String,
    series_index: String,
    series_total: String,
    metadata: CatalogMetadata,
    locked: BTreeSet<String>,
    seed: Fields,
}

/// The unified editor over one book's file fields and app-owned details.
#[allow(clippy::too_many_arguments)]
pub(super) fn show(
    ui: &mut Ui,
    library: &LibraryState,
    covers: &mut Covers,
    book: BookId,
    name: &str,
    author: Option<&str>,
    fields: &Fields,
    metadata: &CatalogMetadata,
    lookup: &CatalogLookup,
    t: &Tokens,
    _out: &mut Commands,
) -> Option<Sent> {
    let model = library.model();
    let Some(found) = model.book(book) else {
        return Some(Sent::Engine(Command::Library(Action::CloseSheet)));
    };
    let width = ui.available_width();
    ui.set_width(width);
    ui.set_max_width(width);
    let mut close_draft = false;
    let mut action = None;
    if modal::title_bar(ui, "Edit Metadata", t).clicked() {
        close_draft = true;
        action = Some(Sent::Engine(Command::Library(Action::CloseSheet)));
    }
    let key = Id::unique(("meta-edit", book));
    let mut draft = ui.data_mut(|data| {
        data.get_temp_mut_or_insert_with(key, || draft_from(name, author, fields, metadata))
            .clone()
    });
    let errors = validate(&draft);
    let scroll = (ui.ctx().content_rect().height() - 330.0).max(360.0);
    egui::ScrollArea::vertical()
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .max_height(scroll)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            // The cover column: picture, its tools, then the cover search.
            let wide = ui.available_width();
            let gap = 16.0;
            let right_w = wide - COVER.x - gap;
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let (col, _) =
                    ui.allocate_exact_size(egui::vec2(COVER.x, 350.0), egui::Sense::hover());
                let mut left = ui.new_child(
                    UiBuilder::new()
                        .max_rect(col)
                        .layout(Layout::top_down(Align::Min)),
                );
                left.spacing_mut().item_spacing.y = 8.0;
                let (cover, cover_resp) =
                    left.allocate_exact_size(COVER, egui::Sense::click());
                super::view::thumb(&left, cover, found, covers, t);
                if cover_resp.hovered() {
                    left.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    left.painter().rect_stroke(
                        cover,
                        t.radius_lg,
                        egui::Stroke::new(2.0, t.accent),
                        egui::StrokeKind::Inside,
                    );
                }
                if cover_resp.clicked() {
                    action = Some(Sent::Ui(UiCommand::LibraryDialog(
                        LibraryDialog::Cover(book),
                    )));
                }
                // Cover toolbar: exactly COVER.x (156.0 pt) wide.
                let bar_h = 30.0;
                let (bar_rect, _) =
                    left.allocate_exact_size(egui::vec2(COVER.x, bar_h), egui::Sense::hover());
                let mut bar = left.new_child(
                    UiBuilder::new()
                        .max_rect(bar_rect)
                        .layout(Layout::left_to_right(Align::Center)),
                );
                bar.spacing_mut().item_spacing.x = 6.0;
                let rep_w = COVER.x - 60.0 - 12.0;
                let rep_btn = egui::Button::image_and_text(
                    Icon::Swap.image(&bar, 14.0).tint(t.ink),
                    RichText::new("Replace").size(t.text_small).color(t.ink),
                )
                .min_size(egui::vec2(rep_w, bar_h))
                .corner_radius(t.radius);
                let rep_resp = bar.add(rep_btn).on_hover_text("Choose another picture");
                if rep_resp.hovered() {
                    bar.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if rep_resp.clicked() {
                    action = Some(Sent::Ui(UiCommand::LibraryDialog(
                        LibraryDialog::Cover(book),
                    )));
                }
                let del_btn = egui::Button::image(
                    Icon::Remove.image(&bar, 14.0).tint(t.danger),
                )
                .min_size(egui::vec2(30.0, bar_h))
                .corner_radius(t.radius);
                let del_resp = bar.add(del_btn).on_hover_text("Remove this cover");
                if del_resp.hovered() {
                    bar.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if del_resp.clicked() {
                    action = Some(Sent::Engine(Command::Library(Action::Book(
                        BookAction::RemoveCover { book },
                    ))));
                }
                let cover_locked = draft.locked.contains("cover_image_url");
                let lock_icon = if cover_locked { Icon::Lock } else { Icon::LockOpen };
                let lock_tint = if cover_locked { t.ink } else { t.muted };
                let lock_btn = egui::Button::image(
                    lock_icon.image(&bar, 14.0).tint(lock_tint),
                )
                .min_size(egui::vec2(30.0, bar_h))
                .corner_radius(t.radius);
                let lock_resp = bar.add(lock_btn).on_hover_text("Lock or unlock cover slot");
                if lock_resp.hovered() {
                    bar.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if lock_resp.clicked() {
                    toggler(&mut draft.locked, "cover_image_url");
                }
                left.add_space(6.0);
                // Center Search under the cover:
                let (search_box, _) =
                    left.allocate_exact_size(egui::vec2(COVER.x, 28.0), egui::Sense::hover());
                let search_w = 96.0;
                let search_slot = egui::Rect::from_center_size(
                    search_box.center(),
                    egui::vec2(search_w, 28.0),
                );
                let mut search_ui = left.new_child(
                    UiBuilder::new()
                        .max_rect(search_slot)
                        .layout(Layout::centered_and_justified(egui::Direction::LeftToRight)),
                );
                let search_btn = egui::Button::image_and_text(
                    Icon::Search.image(&search_ui, 14.0).tint(t.ink),
                    RichText::new("Search").size(t.text_small).color(t.ink),
                )
                .min_size(egui::vec2(search_w, 28.0))
                .corner_radius(t.radius);
                let search_resp = search_ui.add(search_btn).on_hover_text("Search catalog for cover");
                if search_resp.hovered() {
                    search_ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                }
                if search_resp.clicked() {
                    action = Some(Sent::Engine(Command::Library(Action::Book(
                        BookAction::CoverSearch {
                            book,
                            query: Box::new(draft_query(&draft)),
                        },
                    ))));
                }
                ui.add_space(gap);
                // The name stack: title, subtitle, author.
                let mut right = ui.new_child(
                    UiBuilder::new()
                        .max_rect(egui::Rect::from_min_size(
                            egui::pos2(col.right() + gap, col.top()),
                            egui::vec2(right_w, 350.0),
                        ))
                        .layout(Layout::top_down(Align::Min)),
                );
                right.spacing_mut().item_spacing.y = 10.0;
                entry(
                    &mut right,
                    "Title",
                    "title",
                    &mut draft.title,
                    "",
                    true,
                    right_w,
                    &mut draft.locked,
                    t,
                );
                let mut subtitle = draft.metadata.subtitle.clone().unwrap_or_default();
                entry(
                    &mut right,
                    "Subtitle",
                    "subtitle",
                    &mut subtitle,
                    SUBTITLE,
                    false,
                    right_w,
                    &mut draft.locked,
                    t,
                );
                draft.metadata.subtitle = non_empty(subtitle);
                entry(
                    &mut right,
                    "Author",
                    "author",
                    &mut draft.author,
                    "",
                    true,
                    right_w,
                    &mut draft.locked,
                    t,
                );
            });
            // Stray divider removed; clean balanced spacing:
            ui.add_space(14.0);
            let wide = ui.available_width();
            let half = (wide - 12.0) / 2.0;
            // The grid proper: pairs across, then the two wide lists.
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                let mut series = draft.metadata.series.clone().unwrap_or_default();
                entry(
                    ui,
                    "Series",
                    "series",
                    &mut series,
                    SERIES,
                    false,
                    half,
                    &mut draft.locked,
                    t,
                );
                draft.metadata.series = non_empty(series);
                ui.add_space(12.0);
                entry(
                    ui,
                    "Series Index",
                    "series_index",
                    &mut draft.series_index,
                    SERIES_INDEX,
                    false,
                    half,
                    &mut draft.locked,
                    t,
                );
            });
            ui.add_space(10.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                entry(
                    ui,
                    "Total in Series",
                    "series_total",
                    &mut draft.series_total,
                    TOTAL,
                    false,
                    half,
                    &mut draft.locked,
                    t,
                );
                ui.add_space(12.0);
                let mut isbn = draft.metadata.isbn.clone().unwrap_or_default();
                entry(
                    ui,
                    "ISBN",
                    "isbn",
                    &mut isbn,
                    ISBN,
                    false,
                    half,
                    &mut draft.locked,
                    t,
                );
                draft.metadata.isbn = non_empty(isbn);
            });
            ui.add_space(10.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                entry(
                    ui,
                    "Publisher",
                    "publisher",
                    &mut draft.publisher,
                    PUBLISHER,
                    false,
                    half,
                    &mut draft.locked,
                    t,
                );
                ui.add_space(12.0);
                let mut published = draft.metadata.published.clone().unwrap_or_default();
                entry(
                    ui,
                    "Publication Date",
                    "published",
                    &mut published,
                    PUBLISHED,
                    false,
                    half,
                    &mut draft.locked,
                    t,
                );
                draft.metadata.published = non_empty(published);
            });
            ui.add_space(10.0);
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                entry(
                    ui,
                    "Language",
                    "language",
                    &mut draft.language,
                    LANGUAGE,
                    false,
                    half,
                    &mut draft.locked,
                    t,
                );
                ui.add_space(12.0);
                let mut identifier = draft.metadata.identifier.clone().unwrap_or_default();
                entry(
                    ui,
                    "Identifier",
                    "identifier",
                    &mut identifier,
                    IDENTIFIER,
                    false,
                    half,
                    &mut draft.locked,
                    t,
                );
                draft.metadata.identifier = non_empty(identifier);
            });
            ui.add_space(10.0);
            let mut subjects = draft.metadata.subjects.join(", ");
            entry(
                ui,
                "Subjects",
                "subjects",
                &mut subjects,
                SUBJECTS,
                false,
                wide,
                &mut draft.locked,
                t,
            );
            draft.metadata.subjects = split_loose(&subjects);
            ui.add_space(10.0);
            let mut tags = draft.metadata.tags.join(", ");
            entry(
                ui,
                "Tags",
                "tags",
                &mut tags,
                TAGS,
                false,
                wide,
                &mut draft.locked,
                t,
            );
            draft.metadata.tags = split_loose(&tags);
            let id = egui::Id::unique(("meta-edit-fold", book));
            let mut desc_open = shared::fold::is_open(ui.ctx(), id, false);
            ui.add_space(14.0);
            let (fold_rect, fold_resp) =
                ui.allocate_exact_size(egui::vec2(wide, 24.0), egui::Sense::click());
            if fold_resp.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if fold_resp.clicked() {
                desc_open = !desc_open;
                ui.ctx().data_mut(|d| d.insert_persisted(id, desc_open));
            }
            let fold_ink = if fold_resp.hovered() { t.accent } else { t.ink };
            let galley = ui.painter().layout_no_wrap(
                "Description".to_owned(),
                theme::semibold(t.text + 1.0),
                fold_ink,
            );
            ui.painter().galley(
                egui::pos2(fold_rect.left(), fold_rect.center().y - galley.size().y * 0.5),
                galley,
                fold_ink,
            );
            let chevron_icon = if desc_open { Icon::ChevronDown } else { Icon::ChevronRight };
            let chevron_slot = egui::Rect::from_center_size(
                egui::pos2(fold_rect.right() - 8.0, fold_rect.center().y),
                egui::Vec2::splat(14.0),
            );
            chevron_icon
                .image(ui, 14.0)
                .tint(fold_ink)
                .paint_at(ui, chevron_slot);
            ui.add_space(8.0);
            if desc_open {
                ui.label(
                    RichText::new("Description")
                        .font(theme::medium(t.text))
                        .color(t.ink),
                );
                ui.add_space(3.0);
                let out = input_multiline(&mut draft.description)
                    .rows(5)
                    .width(wide)
                    .hint(DESCRIPTION)
                    .label("Description value")
                    .lock("Description", draft.locked.contains("description"))
                    .show(ui);
                if out.lock_clicked {
                    toggler(&mut draft.locked, "description");
                }
            }
            for error in errors.values() {
                ui.colored_label(t.danger, error);
            }
            if let Some(note) = split_note(found.format) {
                small(ui, &note, t);
            }
            if !mareader_library::writable(found.format) {
                let why = mareader_library::embedded(found.format)
                    .reason()
                    .unwrap_or("this format keeps no metadata inside the file");
                small(ui, &format!("{why}."), t);
                if mareader_library::convertible(found.format)
                    && ui.add(
                        shared::buttons::primary_button(ui, None, "Convert to EPUB", t.accent, t),
                    ).clicked()
                {
                    let convert = BookAction::ConvertToEpub { books: vec![book] };
                    action = Some(Sent::Engine(Command::Library(Action::Book(convert))));
                }
            }
            small(
                ui,
                "Auto-Retrieve searches Open Library with your title, author, ISBN and language. Saved edits stay in your library.",
                t,
            );
            let query = draft_query(&draft);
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
                    ui.colored_label(t.danger, message);
                }
                CatalogLookup::Results {
                    query: active,
                    candidates,
                } if active == &query => {
                    for candidate in candidates {
                        if candidate_card(ui, candidate, t) {
                            merge_candidate(&mut draft, candidate);
                        }
                    }
                }
                CatalogLookup::Searching(_)
                | CatalogLookup::Results { .. }
                | CatalogLookup::Failed { .. } => {
                    ui.label("The draft changed since this search; search again for current details.");
                }
            }
        });
    ui.add_space(6.0);
    ui.separator();
    ui.add_space(4.0);
    ui.label(
        RichText::new("Locks belong to the file's own metadata")
            .size(t.text_small)
            .color(t.muted),
    );
    ui.add_space(1.0);
    ui.label(
        RichText::new("Metadata is stored in mareader alongside the book.")
            .size(t.text_small)
            .color(t.muted),
    );
    ui.add_space(8.0);
    let has_locked = !draft.locked.is_empty();
    let all_locked = draft.locked.len() == FIELDS.len();
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let retrieve = colored_button(ui, Some(Icon::Search), "Auto-Retrieve", t.accent, true, t);
        if retrieve
            .on_hover_text("Look this book up in the catalog")
            .clicked()
        {
            action = Some(Sent::Engine(Command::Library(
                Action::LookupCatalogMetadata {
                    book,
                    query: Box::new(draft_query(&draft)),
                },
            )));
        }
        ui.add(egui::Separator::default().vertical());
        let unlock = colored_button(
            ui,
            Some(Icon::LockOpen),
            "Unlock All",
            t.warn,
            has_locked,
            t,
        );
        if unlock
            .on_hover_text("Let every field take what a search finds")
            .clicked()
        {
            draft.locked.clear();
        }
        let lock = colored_button(ui, Some(Icon::Lock), "Lock All", t.success, !all_locked, t);
        if lock.on_hover_text("Keep every field as it is").clicked() {
            draft.locked = FIELDS.iter().map(|field| (*field).to_owned()).collect();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let save = colored_button(ui, None, "Save", t.success, errors.is_empty(), t);
            if save
                .on_hover_text("Keep what this book says about itself")
                .clicked()
            {
                close_draft = true;
                action = Some(save_draft(book, &draft));
            }
            let reset = modal::quiet(ui, "Reset", t)
                .on_hover_text("Put the fields back as they stand in the library");
            if reset.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if reset.clicked() {
                draft = draft_from(name, author, fields, metadata);
            }
            let cancel = modal::quiet(ui, "Cancel", t);
            if cancel.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            }
            if cancel.clicked() {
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

/// One label over its input; the lock lives inside the box.
#[allow(clippy::too_many_arguments)]
fn entry(
    ui: &mut Ui,
    label: &str,
    key: &str,
    value: &mut String,
    hint: &str,
    required: bool,
    width: f32,
    locked: &mut BTreeSet<String>,
    t: &Tokens,
) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(width, 74.0), egui::Sense::hover());
    let mut col = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    col.spacing_mut().item_spacing.y = 3.0;
    let suffix = match required {
        true => " *",
        false => "",
    };
    col.label(
        RichText::new(format!("{label}{suffix}"))
            .font(theme::medium(t.text))
            .color(t.ink),
    );
    let is_locked = locked.contains(key);
    let out = col
        .add_enabled_ui(!is_locked, |ui| {
            input(value)
                .width(width)
                .hint(hint)
                .label(format!("{label} value"))
                .lock(label, is_locked)
                .show(ui)
        })
        .inner;
    if out.lock_clicked {
        toggler(locked, key);
    }
}

/// Takes this one out of the drawing; what is left is the lock's.
fn toggler(set: &mut BTreeSet<String>, key: &str) {
    if !set.remove(key) {
        set.insert(key.to_owned());
    }
}

/// The editor's seeds: file fields where they say something, else the record.
fn draft_from(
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

/// The catalog's asking price: what a search runs on.
fn draft_query(draft: &Draft) -> CatalogQuery {
    CatalogQuery {
        title: draft.title.clone(),
        author: draft.author.clone(),
        isbn: draft.metadata.isbn.clone().unwrap_or_default(),
        language: draft.language.clone(),
    }
}

/// The one save: file fields into the file, everything into the library.
fn save_draft(book: BookId, draft: &Draft) -> Sent {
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

/// A styled colored button with explicit hover and pressed visual shifts.
fn colored_button(
    ui: &mut Ui,
    icon: Option<Icon>,
    label: &str,
    fill: egui::Color32,
    enabled: bool,
    t: &Tokens,
) -> egui::Response {
    if !enabled {
        let ink = t.muted;
        let surface = t.line.gamma_multiply(0.40);
        let text = RichText::new(label).color(ink);
        let button = match icon {
            Some(icon) => egui::Button::image_and_text(icon.image(ui, 16.0).tint(ink), text),
            None => egui::Button::new(text),
        };
        return ui.add_enabled(false, button.fill(surface).corner_radius(t.radius));
    }
    let id = ui.next_auto_id().with(("colored-btn", label));
    let hot = ui.ctx().data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let down = ui
        .ctx()
        .data(|d| d.get_temp::<bool>(id.with("down")))
        .unwrap_or(false);
    let cur_fill = if down {
        fill.gamma_multiply(0.78)
    } else if hot {
        fill.gamma_multiply(1.15)
    } else {
        fill
    };
    let ink = crate::theme::ink_on(cur_fill);
    let text = RichText::new(label).color(ink);
    let button = match icon {
        Some(icon) => egui::Button::image_and_text(icon.image(ui, 16.0).tint(ink), text),
        None => egui::Button::new(text),
    };
    let resp = ui.add(button.fill(cur_fill).corner_radius(t.radius));
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let is_hot = resp.hovered();
    let is_down = resp.is_pointer_button_down_on();
    ui.ctx().data_mut(|d| {
        d.insert_temp(id, is_hot);
        d.insert_temp(id.with("down"), is_down);
    });
    resp
}

fn candidate_card(ui: &mut Ui, candidate: &CatalogCandidate, t: &Tokens) -> bool {
    let mut merge = false;
    let card_id = ui.next_auto_id().with(("candidate", &candidate.title));
    let frame = egui::Frame::new()
        .fill(t.accent.gamma_multiply(0.06))
        .stroke(egui::Stroke::new(2.0, t.accent))
        .corner_radius(t.radius)
        .inner_margin(egui::Margin::same(12));
    let resp = frame.show(ui, |ui| {
        ui.horizontal(|ui| {
            ui.label(
                RichText::new(format!(
                    "{} · {}% match",
                    candidate.provider, candidate.confidence
                ))
                .size(t.text_small)
                .color(t.accent),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let btn =
                    colored_button(ui, Some(Icon::Done), "Merge into draft", t.accent, true, t);
                if btn.clicked() {
                    merge = true;
                }
            });
        });
        ui.add_space(4.0);
        ui.label(
            RichText::new(&candidate.title)
                .font(theme::semibold(t.text))
                .color(t.ink),
        );
        if let Some(author) = &candidate.author {
            ui.label(RichText::new(format!("Author: {author}")).color(t.muted));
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
            ui.label(RichText::new(preview).size(t.text_small).color(t.muted));
        }
    });
    let first = ui.ctx().data_mut(|d| d.get_temp::<bool>(card_id).is_none());
    if first {
        resp.response.scroll_to_me(Some(Align::Center));
        ui.ctx().data_mut(|d| d.insert_temp(card_id, true));
    }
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

/// The typing-friendly twin: keeps an empty tail so commas stand still.
fn split_loose(value: &str) -> Vec<String> {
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

fn split_note(format: Format) -> Option<String> {
    let left = mareader_library::left_out(format);
    let (last, rest) = left.split_last()?;
    let named = if rest.is_empty() {
        (*last).to_owned()
    } else {
        format!("{} and {last}", rest.join(", "))
    };
    let verb = if left.len() == 1 { "is" } else { "are" };
    Some(format!(
        "{named} {verb} kept in your library, not in the file."
    ))
}

fn small(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.label(RichText::new(text).size(t.text_small).color(t.muted));
}

#[cfg(test)]
mod tests {
    use super::{
        CatalogMetadata, Draft, merge_candidate, split_values, unique_values, valid_date,
        valid_isbn, valid_language, validate,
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
