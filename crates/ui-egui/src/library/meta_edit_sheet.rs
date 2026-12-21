//! The metadata editor sheet: what a book says about itself, form first.

use std::collections::{BTreeMap, BTreeSet};

use egui::{Align, Color32, CursorIcon, Id, Layout, RichText, Stroke, Ui, UiBuilder};
use mareader_engine::backup::Fields;
use mareader_engine::command::Command;
use mareader_engine::library::{
    Action, BookAction, CatalogCandidate, CatalogLookup, CatalogQuery, State as LibraryState,
};
use mareader_engine::toast::Toast;
use mareader_library::{BookId, CatalogMetadata, Format};

use crate::icons::Icon;
use crate::library::covers::Covers;
use crate::modal;
use crate::shared::{self, input, input_multiline};
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, LibraryDialog, Sent, UiCommand};

/// The cover column's 2:3 slot.
const COVER: egui::Vec2 = egui::vec2(168.0, 252.0);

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
    out: &mut Commands,
) -> Option<Sent> {
    let model = library.model();
    let Some(found) = model.book(book) else {
        return Some(Sent::Engine(Command::Library(Action::CloseSheet)));
    };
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
    let scroll = (ui.available_height() - 110.0).clamp(280.0, 520.0);
    let scroll_key = Id::unique("meta-form-scroll");
    let jump = ui.data_mut(|d| d.remove_temp::<f32>(scroll_key.with("jump")));
    let base = ui
        .data_mut(|d| d.get_persisted::<f32>(scroll_key))
        .unwrap_or(0.0);
    let mut area = egui::ScrollArea::vertical()
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .max_height(scroll);
    if let Some(jump) = jump {
        area = area.vertical_scroll_offset((base + jump).max(0.0));
    }
    let scrolled = area.show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 8.0;
            // The cover column: picture, its tools, then the cover search.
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
                // The cover itself takes a click to replace the picture.
                let (cover, cover_resp) = left.allocate_exact_size(COVER, egui::Sense::click());
                super::view::thumb(&left, cover, found, covers, t);
                if cover_resp.hovered() || left.rect_contains_pointer(cover) {
                    left.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    left.painter().rect(
                        cover,
                        egui::CornerRadius::same(t.radius as u8),
                        Color32::TRANSPARENT,
                        egui::Stroke::new(2.0, t.accent.gamma_multiply(0.85)),
                        egui::StrokeKind::Inside,
                    );
                    let hint = left.painter().layout_no_wrap(
                        "Replace".to_owned(),
                        egui::FontId::proportional(t.text_small),
                        Color32::WHITE,
                    );
                    let chip = egui::Rect::from_center_size(
                        egui::pos2(cover.center().x, cover.bottom() - 17.0),
                        egui::vec2(hint.size().x + 16.0, 20.0),
                    );
                    left
                        .painter()
                        .rect_filled(chip, egui::CornerRadius::same(10), t.ink.gamma_multiply(0.72));
                    left.painter().galley(
                        egui::pos2(
                            chip.center().x - hint.size().x / 2.0,
                            chip.center().y - hint.size().y / 2.0,
                        ),
                        hint,
                        Color32::WHITE,
                    );
                }
                cover_resp.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Button, true, "Replace cover image")
                });
                if cover_resp.clicked() {
                    action = Some(Sent::Ui(UiCommand::LibraryDialog(LibraryDialog::Cover(
                        book,
                    ))));
                }
                toolbar(&mut left, book, &mut draft, &mut action, t);
                left.with_layout(Layout::top_down(Align::Center), |ui| {
                    let search = tool(ui, Icon::Search, "Search", t)
                        .on_hover_text("Look for a cover in the catalog");
                    if search.clicked() {
                        action = Some(Sent::Engine(Command::Library(Action::Book(
                            BookAction::CoverSearch {
                                book,
                                query: Box::new(draft_query(&draft)),
                            },
                        ))));
                    }
                });
                ui.add_space(16.0);
                // The name stack: title, subtitle, author.
                let mut right = ui.new_child(
                    UiBuilder::new()
                        .max_rect(egui::Rect::from_min_size(
                            ui.cursor().min,
                            egui::vec2(ui.available_width(), 350.0),
                        ))
                        .layout(Layout::top_down(Align::Min)),
                );
                right.spacing_mut().item_spacing.y = 10.0;
                let wide = right.available_width();
                entry(
                    &mut right,
                    "Title",
                    "title",
                    &mut draft.title,
                    "",
                    true,
                    wide,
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
                    wide,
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
                    wide,
                    &mut draft.locked,
                    t,
                );
            });
            ui.add_space(12.0);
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
            let fold = shared::fold::head(ui, id, "Description", shared::fold::Head::Section, false);
            shared::fold::body(ui, id, fold, None, |ui| {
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
            });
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
            lookup_view(ui, key, lookup, &query, &mut draft, out, t);
        });
    ui.data_mut(|d| d.insert_persisted(scroll_key, scrolled.state.clamped_offset().y));
    ui.add_space(8.0);
    ui.separator();
    ui.add_space(8.0);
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
        let busy = matches!(
            lookup,
            CatalogLookup::Searching(active) if *active == draft_query(&draft)
        );
        let retrieve = ui.add(
            shared::buttons::primary_button(
                ui,
                Some(Icon::Search),
                match busy {
                    true => "Searching…",
                    false => "Auto-Retrieve",
                },
                t.accent,
                t,
            )
            .enabled(!busy),
        );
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
        let unlock = ui.add(
            shared::buttons::primary_button(ui, Some(Icon::LockOpen), "Unlock All", t.warn, t)
                .enabled(has_locked),
        );
        if unlock
            .on_hover_text("Let every field take what a search finds")
            .clicked()
        {
            draft.locked.clear();
        }
        let lock = ui.add(
            shared::buttons::primary_button(ui, Some(Icon::Lock), "Lock All", t.success, t)
                .enabled(!all_locked),
        );
        if lock.on_hover_text("Keep every field as it is").clicked() {
            draft.locked = FIELDS.iter().map(|field| (*field).to_owned()).collect();
        }
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            let save = ui.add(
                shared::buttons::primary_button(ui, None, "Save", t.success, t)
                    .enabled(errors.is_empty()),
            );
            if save
                .on_hover_text("Keep what this book says about itself")
                .clicked()
            {
                close_draft = true;
                action = Some(save_draft(book, &draft));
            }
            let reset = modal::quiet(ui, "Reset", t)
                .on_hover_text("Put the fields back as they stand in the library");
            if reset.clicked() {
                draft = draft_from(name, author, fields, metadata);
            }
            let cancel = modal::quiet(ui, "Cancel", t);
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
    let out = input(value)
        .width(width)
        .hint(hint)
        .label(format!("{label} value"))
        .lock(label, is_locked)
        .disabled(is_locked)
        .show(&mut col);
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

/// "Lock" is what the control will do; "Unlock", what it will undo.
fn word(locked: bool) -> &'static str {
    match locked {
        true => "Unlock",
        false => "Lock",
    }
}

/// A labelled tool button: one glyph beside its words.
fn tool(ui: &mut Ui, icon: Icon, label: &str, t: &Tokens) -> egui::Response {
    let glyph = icon.image(ui, t.icon).tint(t.ink);
    ui.add(egui::Button::image_and_text(glyph, label))
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// The cover's tools in one bar exactly as wide as the cover above it:
/// Replace fills the room, delete and lock are framed squares, all on one midline.
fn toolbar(ui: &mut Ui, book: BookId, draft: &mut Draft, action: &mut Option<Sent>, t: &Tokens) {
    let (bar, _) = ui.allocate_exact_size(egui::vec2(COVER.x, 34.0), egui::Sense::hover());
    ui.painter().rect(
        bar,
        egui::CornerRadius::same(t.radius as u8),
        Color32::TRANSPARENT,
        Stroke::new(1.0, t.line),
        egui::StrokeKind::Inside,
    );
    // The row hugs the cover's edges exactly; only the ends inset.
    let inner = egui::Rect::from_min_max(
        egui::pos2(bar.left(), bar.top() + 3.0),
        egui::pos2(bar.right(), bar.bottom() - 3.0),
    );
    let mut row = ui.new_child(
        UiBuilder::new()
            .max_rect(inner)
            .layout(Layout::left_to_right(Align::Center)),
    );
    row.set_clip_rect(inner);
    row.spacing_mut().item_spacing.x = 6.0;
    let square = 28.0;
    let fill = (row.available_width() - 2.0 * square - 2.0 * 6.0).max(40.0);
    let (spot, mut replace) =
        row.allocate_exact_size(egui::vec2(fill, square), egui::Sense::click());
    if replace.hovered() || row.rect_contains_pointer(spot) {
        row.ctx().set_cursor_icon(CursorIcon::PointingHand);
        row.painter()
            .rect_filled(spot, egui::CornerRadius::same(t.radius as u8), t.hover);
    }
    let label = row.painter().layout_no_wrap(
        "Replace".to_owned(),
        egui::FontId::proportional(t.text),
        t.ink,
    );
    let glyph = Icon::Figure.image(&row, 16.0).tint(t.ink);
    let total = 16.0 + 6.0 + label.size().x;
    let mut x = spot.center().x - total / 2.0;
    glyph.paint_at(
        &row,
        egui::Rect::from_min_size(
            egui::pos2(x, spot.center().y - 8.0),
            egui::Vec2::splat(16.0),
        ),
    );
    x += 22.0;
    row.painter().galley(
        egui::pos2(x, spot.center().y - label.size().y / 2.0),
        label,
        t.ink,
    );
    replace = replace.on_hover_text("Choose another picture from this machine");
    replace.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Replace"));
    if replace.clicked() {
        *action = Some(Sent::Ui(UiCommand::LibraryDialog(LibraryDialog::Cover(
            book,
        ))));
    }
    let gone = shared::buttons::icon_tinted_sized(
        &mut row,
        Icon::Remove,
        "Remove cover",
        t.danger,
        square,
        true,
        t,
    )
    .on_hover_text("Set this book back to no cover at all");
    if gone.clicked() {
        *action = Some(Sent::Engine(Command::Library(Action::Book(
            BookAction::RemoveCover { book },
        ))));
    }
    let cover_locked = draft.locked.contains("cover_image_url");
    let (glyph, tint) = match cover_locked {
        true => (Icon::Lock, t.ink),
        false => (Icon::LockOpen, t.muted),
    };
    let hold = shared::buttons::icon_tinted_sized(
        &mut row,
        glyph,
        &format!("{} Cover", word(cover_locked)),
        tint,
        square,
        true,
        t,
    )
    .on_hover_text("Keep or open the cover slot");
    if hold.clicked() {
        toggler(&mut draft.locked, "cover_image_url");
    }
}

/// The catalog lookup's live state; every outcome scrolls in and tells.
fn lookup_view(
    ui: &mut Ui,
    key: Id,
    lookup: &CatalogLookup,
    query: &CatalogQuery,
    draft: &mut Draft,
    out: &mut Commands,
    t: &Tokens,
) {
    match lookup {
        CatalogLookup::Idle => {}
        CatalogLookup::Searching(active) if active == query => {
            let changed = fresh_state(ui, key, "search-seen", active);
            let focus = take_focus(ui);
            let row = ui
                .horizontal(|ui| {
                    ui.spinner();
                    ui.label("Searching Open Library…");
                })
                .response;
            if changed || focus {
                shared::scroll::jump_to(ui, row.rect);
            }
        }
        CatalogLookup::Failed {
            query: active,
            message,
        } if active == query => {
            let changed = fresh_state(ui, key, "fail-seen", active);
            let focus = take_focus(ui);
            if changed {
                out.push(Sent::Ui(UiCommand::NotifyJump(
                    Toast::error("Catalog lookup failed — tap to review"),
                    Box::new(UiCommand::FocusCatalogStatus),
                )));
            }
            let wide = ui.available_width();
            let slot = shared::fold::glow_slot(ui);
            let banner = status_banner(
                ui,
                wide,
                t.danger,
                message,
                "Check Title, Author, or ISBN and try again.",
                t,
            );
            if changed || focus {
                shared::scroll::jump_to(ui, banner.rect);
                let now = ui.input(|i| i.time);
                ui.data_mut(|d| d.insert_temp(key.with("glow"), now));
            }
            shared::fold::glow_in(ui, key, banner.rect, ui.input(|i| i.time), slot);
        }
        CatalogLookup::Results {
            query: active,
            candidates,
        } if active == query => {
            let changed = fresh_state(ui, key, "results-seen", active);
            let focus = take_focus(ui);
            if candidates.is_empty() {
                if changed {
                    out.push(Sent::Ui(UiCommand::NotifyJump(
                        Toast::warning("No catalog matches — tap to review"),
                        Box::new(UiCommand::FocusCatalogStatus),
                    )));
                }
                let wide = ui.available_width();
                let slot = shared::fold::glow_slot(ui);
                let banner = status_banner(
                    ui,
                    wide,
                    t.warn,
                    "No matches found.",
                    "Try a different title or ISBN.",
                    t,
                );
                if changed || focus {
                    shared::scroll::jump_to(ui, banner.rect);
                    let now = ui.input(|i| i.time);
                    ui.data_mut(|d| d.insert_temp(key.with("glow"), now));
                }
                shared::fold::glow_in(ui, key, banner.rect, ui.input(|i| i.time), slot);
                return;
            }
            let plans: Vec<_> = candidates.iter().map(|c| merge_changes(draft, c)).collect();
            let actionable = plans.iter().filter(|p| !p.0.is_empty()).count();
            let applied_all = plans.iter().all(|p| p.0.is_empty() && p.1.is_empty());
            if changed {
                let now = ui.input(|i| i.time);
                ui.data_mut(|d| d.insert_temp(key.with("glow"), now));
                let toast = match (actionable, applied_all) {
                    (0, true) => "Already up to date — matches catalog record".to_owned(),
                    (0, false) => "Locked — unlock fields to merge".to_owned(),
                    (n, _) => {
                        let word = match n == 1 {
                            true => "match",
                            false => "matches",
                        };
                        format!("Found {n} catalog {word} — review to merge")
                    }
                };
                out.push(Sent::Ui(UiCommand::NotifyJump(
                    Toast::info(toast),
                    Box::new(UiCommand::FocusCatalogStatus),
                )));
            }
            let wide = ui.available_width();
            let frame = egui::Frame::new()
                .stroke(Stroke::new(1.0, t.line))
                .corner_radius(t.radius)
                .inner_margin(egui::Margin::same(10));
            let best = candidates.iter().map(|c| c.confidence).max();
            let refocus = changed || focus;
            let pad = frame.total_margin().left + frame.total_margin().right;
            let slot = shared::fold::glow_slot(ui);
            let group = frame
                .show(ui, |ui| {
                    ui.set_min_width(wide - pad);
                    ui.set_max_width(wide - pad);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let banner_note = format!("Matches {} catalog record.", candidates[0].provider);
                    let head = if applied_all {
                        status_banner(
                            ui,
                            ui.available_width(),
                            t.success,
                            "✓ Metadata is already up to date",
                            &banner_note,
                            t,
                        )
                    } else {
                        let head_text =
                            format!("Retrieved from the catalog — {actionable} to review");
                        let (rect, head) = ui.allocate_exact_size(
                            egui::vec2(ui.available_width(), 22.0),
                            egui::Sense::hover(),
                        );
                        let galley = ui.painter().layout_no_wrap(
                            head_text.clone(),
                            theme::semibold(t.text),
                            t.ink,
                        );
                        ui.painter().galley(
                            egui::pos2(rect.left(), rect.center().y - galley.size().y / 2.0),
                            galley,
                            t.ink,
                        );
                        head.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Label, true, head_text.as_str())
                        });
                        head
                    };
                    if refocus {
                        shared::scroll::jump_to(ui, head.rect);
                    }
                    for (candidate, plan) in candidates.iter().zip(&plans) {
                        if candidate_card(
                            ui,
                            candidate,
                            Some(candidate.confidence) == best,
                            plan,
                            t,
                        ) {
                            merge_candidate(draft, candidate);
                        }
                    }
                })
                .response
                .rect;
            shared::fold::glow_in(ui, key, group, ui.input(|i| i.time), slot);
        }
        CatalogLookup::Searching(_)
        | CatalogLookup::Results { .. }
        | CatalogLookup::Failed { .. } => {
            ui.label("The draft changed since this search; search again for current details.");
        }
    }
}

/// Whether this phase for `query` is fresh; sibling stamps clear every call.
fn fresh_state(ui: &mut Ui, key: Id, tag: &str, query: &CatalogQuery) -> bool {
    ui.data_mut(|d| {
        let id = key.with(tag);
        for other in ["search-seen", "results-seen", "fail-seen"] {
            if other != tag {
                d.remove_temp::<CatalogQuery>(key.with(other));
            }
        }
        let seen = d.get_temp::<CatalogQuery>(id);
        d.insert_temp(id, query.clone());
        seen.as_ref() != Some(query)
    })
}

/// The toast tap asked to return to the catalog area.
fn take_focus(ui: &mut Ui) -> bool {
    let id = Id::unique("catalog-status-focus");
    let asked = ui.data_mut(|d| d.get_temp::<bool>(id).unwrap_or(false));
    if asked {
        ui.data_mut(|d| d.insert_temp(id, false));
    }
    asked
}

/// A soft tinted status banner with a recovery note.
fn status_banner(
    ui: &mut Ui,
    wide: f32,
    tint: Color32,
    message: &str,
    note: &str,
    t: &Tokens,
) -> egui::Response {
    let frame = egui::Frame::new()
        .fill(tint.lerp_to_gamma(t.card, 0.86))
        .stroke(Stroke::new(1.0, tint.lerp_to_gamma(t.card, 0.5)))
        .corner_radius(t.radius)
        .inner_margin(egui::Margin::same(10));
    let pad = frame.total_margin().left + frame.total_margin().right;
    let resp = frame
        .show(ui, |ui| {
            ui.set_min_width(wide - pad);
            ui.label(
                RichText::new(message)
                    .size(t.text)
                    .color(tint.lerp_to_gamma(t.ink, 0.3)),
            );
            ui.label(RichText::new(note).size(t.text_small).color(t.muted));
        })
        .response;
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, message));
    resp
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

/// One catalog candidate card: full width, anchored header, tidy body.
fn candidate_card(
    ui: &mut Ui,
    candidate: &CatalogCandidate,
    best: bool,
    plan: &MergePlan,
    t: &Tokens,
) -> bool {
    let mut merge = false;
    let wide = ui.available_width();
    let frame = egui::Frame::new()
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(t.radius)
        .inner_margin(egui::Margin::same(10));
    let pad = frame.total_margin().left + frame.total_margin().right;
    let card = frame
        .show(ui, |ui| {
            ui.set_min_width(wide - pad);
            ui.set_max_width(wide - pad);
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(
                    RichText::new(&candidate.provider)
                        .size(t.text_small)
                        .color(t.muted),
                );
                let pct = candidate.confidence;
                let (ink, fill) = match pct {
                    _ if pct >= 80 => (
                        t.success.lerp_to_gamma(t.ink, 0.35),
                        t.success.lerp_to_gamma(t.card, 0.82),
                    ),
                    _ if pct >= 50 => (
                        t.warn.lerp_to_gamma(t.ink, 0.45),
                        t.warn.lerp_to_gamma(t.card, 0.75),
                    ),
                    _ => (t.muted, t.card.lerp_to_gamma(t.muted, 0.18)),
                };
                let pill =
                    shared::feedback::pill_tag(ui, &format!("{pct}% match"), (ink, fill), 8.0);
                pill.widget_info(|| {
                    egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{pct}% match"))
                });
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if !plan.0.is_empty() {
                        let pill = ui.add(
                            shared::buttons::primary_button(
                                ui,
                                None,
                                "Merge into draft",
                                t.accent,
                                t,
                            )
                            .min_size(egui::vec2(0.0, 22.0)),
                        );
                        merge = pill.clicked();
                    } else if !plan.1.is_empty() {
                        let chip =
                            shared::feedback::muted_chip(ui, "Locked — unlock fields to merge", t);
                        chip.widget_info(|| {
                            egui::WidgetInfo::labeled(
                                egui::Role::Label,
                                true,
                                "Locked — unlock fields to merge",
                            )
                        });
                        shared::buttons::tip(
                            &chip,
                            &format!("Differs: {}", plan.1.join(", ")),
                            None,
                        );
                    } else {
                        let done = shared::feedback::pill_tag(
                            ui,
                            "✓ Already applied",
                            (
                                t.success.lerp_to_gamma(t.ink, 0.35),
                                t.success.lerp_to_gamma(t.card, 0.82),
                            ),
                            8.0,
                        );
                        done.widget_info(|| {
                            egui::WidgetInfo::labeled(egui::Role::Label, true, "✓ Already applied")
                        });
                    }
                });
            });
            ui.add(egui::Label::new(RichText::new(candidate.title.as_str()).strong()).wrap());
            if let Some(author) = &candidate.author {
                ui.add(egui::Label::new(format!("Author: {author}")).wrap());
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
                ui.add(
                    egui::Label::new(RichText::new(preview).size(t.text_small).color(t.muted))
                        .wrap(),
                );
            }
            if !plan.0.is_empty() {
                ui.add(
                    egui::Label::new(
                        RichText::new(format!("Updates: {}", plan.0.join(", ")))
                            .size(t.text_small)
                            .color(t.muted),
                    )
                    .wrap(),
                );
            }
        })
        .response
        .rect;
    // The best match gets an accent bar in the card's left margin.
    if best {
        let bar = egui::Rect::from_min_max(
            egui::pos2(card.left() + 1.0, card.top() + 5.0),
            egui::pos2(card.left() + 4.0, card.bottom() - 5.0),
        );
        ui.painter()
            .rect_filled(bar, egui::CornerRadius::same(2), t.accent);
    }
    merge
}

/// A merge plan: field labels a merge would change, unlocked then locked.
type MergePlan = (Vec<&'static str>, Vec<&'static str>);

/// Fields a merge would write, split unlocked vs locked.
fn merge_changes(draft: &Draft, candidate: &CatalogCandidate) -> MergePlan {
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
