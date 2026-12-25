//! The metadata editor sheet: what a book says about itself, form first.

use std::collections::BTreeSet;

use egui::{Align, Color32, CursorIcon, Id, Layout, RichText, Stroke, Ui, UiBuilder};
use mareader_engine::backup::Fields;
use mareader_engine::command::Command;
use mareader_engine::library::{Action, BookAction, CatalogLookup, State as LibraryState};
use mareader_library::{BookId, CatalogMetadata, Format};

use crate::icons::Icon;
use crate::library::covers::Covers;
use crate::modal;
use crate::shared::{self, input, input_multiline};
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, LibraryDialog, Sent, UiCommand};

mod catalog;
mod draft;

use self::catalog::lookup_view;
use self::draft::{
    Draft, FIELDS, draft_from, draft_query, non_empty, save_draft, split_loose, toggler, validate,
    word,
};

/// The cover column's 2:3 slot.
const COVER: egui::Vec2 = egui::vec2(168.0, 252.0);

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
    margin: f32,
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
    draft.absorb(fields, name, author);
    let errors = validate(&draft);
    // The body runs to the details card's height less the footer's share.
    let scroll = (ui.available_height() - 68.0).max(200.0);
    let scroll_key = Id::unique("meta-form-scroll");
    let jump = ui.data_mut(|d| d.remove_temp::<f32>(scroll_key.with("jump")));
    let base = ui
        .data_mut(|d| d.get_persisted::<f32>(scroll_key))
        .unwrap_or(0.0);
    let mut area = egui::ScrollArea::vertical()
        .auto_shrink([false, true])
        .max_height(scroll);
    if let Some(jump) = jump {
        area = area.vertical_scroll_offset((base + jump).max(0.0));
    }
    let inner = ui.max_rect();
    let below = ui.cursor().min.y.min(inner.bottom());
    const BAR_GAP: f32 = 2.0;
    let scroll_rect = egui::Rect::from_min_max(
        egui::pos2(inner.left() - margin, below),
        egui::pos2(
            inner.right() + margin - BAR_GAP,
            (below + scroll).min(inner.bottom().max(below)),
        ),
    );
    let mut host = ui.new_child(
        UiBuilder::new()
            .max_rect(scroll_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    let scrolled = area.show(&mut host, |ui| {
        let top = ui.cursor().min.y;
        let rect = egui::Rect::from_min_max(
            egui::pos2(inner.left(), top),
            egui::pos2(inner.right(), top + scroll_rect.height()),
        );
        let mut colui = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        );
        colui.set_width(colui.available_width());
        {
            let ui = &mut colui;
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
                super::shared::small(ui, &note, t);
            }
            if !mareader_library::writable(found.format) {
                let why = mareader_library::embedded(found.format)
                    .reason()
                    .unwrap_or("this format keeps no metadata inside the file");
                super::shared::small(ui, &format!("{why}."), t);
                if mareader_library::convertible(found.format)
                    && ui.add(
                        shared::buttons::primary_button(ui, None, "Convert to EPUB", t.accent, t),
                    ).clicked()
                {
                    let convert = BookAction::ConvertToEpub { books: vec![book] };
                    action = Some(Sent::Engine(Command::Library(Action::Book(convert))));
                }
            }
            super::shared::small(
                ui,
                "Auto-Retrieve searches Open Library with your title, author, ISBN and language. Saved edits stay in your library.",
                t,
            );
            let query = draft_query(&draft);
            lookup_view(ui, key, lookup, &query, &mut draft, out, t);
        }
        let extent = colui.min_rect();
        ui.advance_cursor_after_rect(extent);
    });
    let extent = egui::Rect::from_min_max(
        egui::pos2(inner.left(), below),
        egui::pos2(inner.right(), scroll_rect.bottom()),
    );
    ui.advance_cursor_after_rect(extent);
    ui.data_mut(|d| d.insert_persisted(scroll_key, scrolled.state.clamped_offset().y));
    ui.add_space(8.0);
    ui.separator();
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

/// A labelled tool button: one glyph beside its words.
fn tool(ui: &mut Ui, icon: Icon, label: &str, t: &Tokens) -> egui::Response {
    let glyph = icon.image(ui, t.icon).tint(t.ink);
    ui.add(egui::Button::image_and_text(glyph, label))
        .on_hover_cursor(CursorIcon::PointingHand)
}

/// The cover's tools in one bar exactly as wide as the cover above it:
/// Replace fills the room; delete and lock are squares on one midline.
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
    row.shrink_clip_rect(inner);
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
