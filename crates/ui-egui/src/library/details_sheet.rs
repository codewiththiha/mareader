//! The book details sheet: what a book is, read-only, with its cover.

use egui::{Align, Color32, Layout, RichText, Ui, UiBuilder, Vec2};
use mareader_library::BookId;

use crate::icons::Icon;
use crate::library::covers::Covers;
use crate::modal;
use crate::shared;
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, LibraryDialog, Sent, UiCommand};
use mareader_engine::command::Command;
use mareader_engine::library::{Action, State as LibraryState};

/// The header's cover, at its 2:3 portrait aspect.
const COVER: egui::Vec2 = egui::vec2(132.0, 198.0);

/// Read-only facts about one book, and the way into its editor.
pub(super) fn show(
    ui: &mut Ui,
    library: &LibraryState,
    covers: &mut Covers,
    book: BookId,
    t: &Tokens,
    out: &mut Commands,
) -> Option<Sent> {
    let model = library.model();
    let Some(found) = model.book(book) else {
        return Some(Sent::Engine(Command::Library(Action::CloseSheet)));
    };
    let format = found.format;
    let path = found.path().map(|p| p.display().to_string());
    let meta = found.catalog_metadata();
    let stats = model.position(book);
    let known = stats.as_ref().filter(|p| p.pages > 0);
    let pages = known.map(|p| p.pages.to_string());
    let read = known.map(|p| p.page.saturating_add(1).to_string());
    let width = ui.available_width();
    ui.set_width(width);
    ui.set_max_width(width);
    let mut act = None;
    if modal::title_bar(ui, "Book Details", t).clicked() {
        act = Some(Sent::Engine(Command::Library(Action::CloseSheet)));
    }
    ui.add_space(6.0);
    ui.horizontal_top(|ui| {
        let (cover, _) = ui.allocate_exact_size(COVER, egui::Sense::hover());
        super::view::thumb(ui, cover, found, covers, t);
        ui.add_space(16.0);
        let col_w = ui.available_width();
        let (col, _) = ui.allocate_exact_size(egui::vec2(col_w, COVER.y), egui::Sense::hover());
        // The stack pins the title to the cover's top edge…
        let mut top = ui.new_child(
            UiBuilder::new()
                .max_rect(egui::Rect::from_min_size(col.min, egui::vec2(col_w, 90.0)))
                .layout(Layout::top_down(Align::Min)),
        );
        top.spacing_mut().item_spacing.y = 4.0;
        top.add(
            egui::Label::new(
                RichText::new(found.title.value.as_str())
                    .font(theme::medium(t.text + 5.0))
                    .color(t.ink),
            )
            .wrap(),
        );
        if let Some(author) = found.author.value.as_deref().filter(|a| !a.is_empty()) {
            top.add(
                egui::Label::new(RichText::new(author).size(t.text + 1.0).color(t.muted)).wrap(),
            );
        }
        // …and the action row to its bottom edge.
        let bar_w = 4.0 * 36.0 + 3.0 * 12.0;
        let mut bar = ui.new_child(
            UiBuilder::new()
                .max_rect(egui::Rect::from_min_size(
                    egui::pos2(col.left(), col.bottom() - 36.0),
                    egui::vec2(bar_w, 36.0),
                ))
                .layout(Layout::left_to_right(Align::Center)),
        );
        bar.spacing_mut().item_spacing.x = 12.0;
        let edit = hero_icon(&mut bar, Icon::Rename, "Edit details", t.ink, t)
            .on_hover_text("Edit what this book says about itself");
        if edit.clicked() {
            act = Some(Sent::Engine(Command::Library(Action::AskMetaEdit(book))));
        }
        let backup = hero_icon(&mut bar, Icon::Download, "Back up", t.ink, t)
            .on_hover_text("Write this book and its additions into an archive");
        if backup.clicked() {
            act = Some(Sent::Ui(UiCommand::LibraryDialog(LibraryDialog::BackupTo(
                vec![book],
            ))));
        }
        let gone = hero_icon(&mut bar, Icon::Remove, "Delete book", t.danger, t)
            .on_hover_text("Take this book out of the library");
        if gone.clicked() {
            super::menus::ask_remove(&[mareader_library::picks::Pick::Book(book)], out);
        }
        let menu = hero_icon(&mut bar, Icon::Menu, "Book menu", t.ink, t)
            .on_hover_text("More for this book");
        let popup = egui::Popup::from_toggle_button_response(&menu)
            .id(bar.scope_id().with(("book-menu", book)))
            .sense(crate::shared::POPUP_SENSE)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClick)
            .gap(6.0)
            .width(240.0);
        crate::shared::popup::show(popup, |ui| {
            super::menus::book_menu(ui, found, t, out);
            crate::shared::close_on_key(ui);
        });
    });
    ui.add_space(10.0);
    let scroll = (ui.ctx().content_rect().height() - 300.0).clamp(220.0, 430.0);
    egui::ScrollArea::vertical()
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden)
        .max_height(scroll)
        .show(ui, |ui| {
            section(ui, book, "Metadata", |ui| {
                grid3(
                    ui,
                    [
                        ("Publisher", meta.publisher.clone()),
                        ("Published", meta.published.clone()),
                        ("Updated", None),
                    ],
                    t,
                );
                ui.add_space(10.0);
                grid3(
                    ui,
                    [
                        ("Added", Some(date(found.added))),
                        ("Language", meta.language.clone()),
                        ("Format", Some(format.label().to_owned())),
                    ],
                    t,
                );
                ui.add_space(10.0);
                let size = path
                    .as_deref()
                    .and_then(|p| std::fs::metadata(p).ok())
                    .map(|m| bytes(m.len()));
                grid3(
                    ui,
                    [
                        ("File Size", size),
                        ("Pages", pages),
                        ("Identifier", meta.identifier.clone()),
                    ],
                    t,
                );
                ui.add_space(12.0);
                full(ui, "File Path", path.as_deref(), t);
                ui.add_space(8.0);
                full(ui, "Subjects", join(&meta.subjects).as_deref(), t);
                ui.add_space(8.0);
                full(ui, "Tags", join(&meta.tags).as_deref(), t);
            });
            section(ui, book, "Series", |ui| {
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    let w = (ui.available_width() - 12.0) / 2.0;
                    cell(ui, w, "Series", meta.series.as_deref(), t);
                    ui.add_space(12.0);
                    cell_right(ui, w, "Series Index", meta.series_index.as_deref(), t);
                });
            });
            section(ui, book, "Reading Statistics", |ui| {
                let last = (found.opened.value > 0).then(|| date(found.opened.value));
                grid3(
                    ui,
                    [
                        ("Reading Time", None),
                        ("Pages Read", read),
                        ("Last Read", last),
                    ],
                    t,
                );
                ui.add_space(8.0);
                let (rect, clear) =
                    ui.allocate_exact_size(egui::vec2(130.0, 24.0), egui::Sense::click());
                if clear.hovered() {
                    ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                    ui.painter()
                        .rect_filled(rect, t.radius, t.danger.gamma_multiply(0.10));
                }
                let danger_ink = if clear.is_pointer_button_down_on() {
                    t.danger.gamma_multiply(0.7)
                } else if clear.hovered() {
                    t.danger
                } else {
                    t.danger.gamma_multiply(0.88)
                };
                let galley = ui.painter().layout_no_wrap(
                    "Delete Statistics".to_owned(),
                    theme::medium(t.text),
                    danger_ink,
                );
                let label_pos =
                    egui::pos2(rect.left() + 4.0, rect.center().y - galley.size().y * 0.5);
                ui.painter().galley(label_pos, galley, danger_ink);
                if clear.clicked() {
                    act = Some(Sent::Engine(Command::Library(Action::Book(
                        mareader_engine::library::BookAction::ForgetProgress { book },
                    ))));
                }
            });
            section(ui, book, "Description", |ui| {
                let text = meta
                    .description
                    .as_deref()
                    .filter(|d| !d.trim().is_empty())
                    .unwrap_or("No description available");
                let quiet = text.starts_with("No description");
                let body = match quiet {
                    true => RichText::new(text).color(t.muted),
                    false => RichText::new(text).color(t.ink),
                };
                ui.add(egui::Label::new(body).wrap());
            });
        });
    act
}

/// A hero action: one quiet glyph on an even hit target.
fn hero_icon(ui: &mut Ui, icon: Icon, label: &str, tint: Color32, t: &Tokens) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(34.0), egui::Sense::click());
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        ui.painter()
            .circle_filled(rect.center(), 17.0, t.ink.gamma_multiply(0.08));
    }
    let glyph = egui::Rect::from_center_size(rect.center(), Vec2::splat(t.icon + 2.0));
    icon.image(ui, t.icon + 2.0).tint(tint).paint_at(ui, glyph);
    shared::buttons::name(&response, label);
    response
}

/// A foldable section of facts.
fn section(ui: &mut Ui, book: BookId, name: &str, body: impl FnOnce(&mut Ui)) {
    let id = egui::Id::unique(("details", book, name));
    let mut open = shared::fold::is_open(ui.ctx(), id, true);
    let t = Tokens::get(ui.ctx());
    ui.add_space(14.0);
    let (rect, resp) =
        ui.allocate_exact_size(egui::vec2(ui.available_width(), 24.0), egui::Sense::click());
    if resp.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if resp.clicked() {
        open = !open;
        ui.ctx().data_mut(|d| d.insert_persisted(id, open));
    }
    let hot = resp.hovered();
    let header_ink = if hot { t.accent } else { t.ink };
    let font = theme::semibold(t.text + 1.0);
    let galley = ui
        .painter()
        .layout_no_wrap(name.to_owned(), font, header_ink);
    let text_pos = egui::pos2(rect.left(), rect.center().y - galley.size().y * 0.5);
    ui.painter().galley(text_pos, galley, header_ink);
    let chevron_pos = egui::pos2(rect.right() - 8.0, rect.center().y);
    let chevron_icon = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let chevron_rect = egui::Rect::from_center_size(chevron_pos, egui::Vec2::splat(14.0));
    chevron_icon
        .image(ui, 14.0)
        .tint(header_ink)
        .paint_at(ui, chevron_rect);
    ui.add_space(8.0);
    if open {
        body(ui);
    }
}

/// Three short facts across the row: a strong name over its muted value.
fn grid3(ui: &mut Ui, cells: [(&str, Option<String>); 3], t: &Tokens) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        let avail = ui.available_width();
        let gap = 12.0;
        let w = ((avail - 2.0 * gap) / 3.0).floor();
        let mut cells = cells.into_iter();
        for (index, (label, value)) in cells.by_ref().enumerate() {
            if index > 0 {
                ui.add_space(gap);
            }
            let cur_w = if index == 2 {
                avail - 2.0 * w - 2.0 * gap
            } else {
                w
            };
            cell(ui, cur_w, label, value.as_deref(), t);
        }
    });
}

/// One fact cell: the name over what is known, else "Unknown".
fn cell(ui: &mut Ui, w: f32, label: &str, value: Option<&str>, t: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 44.0), egui::Sense::hover());
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
    );
    child.spacing_mut().item_spacing.y = 2.0;
    named(&mut child, label, t);
    shown(&mut child, value, w, t);
}

/// One fact cell whose value hugs the row's right edge.
fn cell_right(ui: &mut Ui, w: f32, label: &str, value: Option<&str>, t: &Tokens) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(w, 44.0), egui::Sense::hover());
    let mut child = ui.new_child(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Max)),
    );
    child.spacing_mut().item_spacing.y = 2.0;
    named(&mut child, label, t);
    shown(&mut child, value, w, t);
}

/// A full-width fact for long text.
fn full(ui: &mut Ui, label: &str, value: Option<&str>, t: &Tokens) {
    ui.vertical(|ui| {
        named(ui, label, t);
        shown(ui, value, f32::INFINITY, t);
    });
}

/// The fact's name: strong, leading.
fn named(ui: &mut Ui, label: &str, t: &Tokens) {
    ui.label(
        RichText::new(label)
            .font(theme::medium(t.text))
            .color(t.ink),
    );
}

/// The fact itself, or a muted "Unknown".
fn shown(ui: &mut Ui, value: Option<&str>, width: f32, t: &Tokens) {
    match value.filter(|v| !v.trim().is_empty()) {
        Some(text) => {
            let mut label = egui::Label::new(RichText::new(text).color(t.muted)).wrap();
            if width.is_finite() {
                label = label.truncate();
            }
            ui.add(label);
        }
        None => {
            ui.label(RichText::new("Unknown").color(t.muted));
        }
    }
}

fn join(values: &[String]) -> Option<String> {
    (!values.is_empty()).then(|| values.join(", "))
}

/// A wall-clock reading as the reader reads dates.
fn date(ms: u64) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    let (year, month, day) = civil(ms / 86_400_000);
    let month = MONTHS[(month.saturating_sub(1) as usize) % 12];
    format!("{month} {day}, {year}")
}

/// Days since the epoch back into a calendar day.
fn civil(days: u64) -> (i64, u32, u32) {
    let z = i64::try_from(days).unwrap_or(0) + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = u64::try_from(z - era * 146_097).unwrap_or(0);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = i64::try_from(yoe).unwrap_or(0) + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = u32::try_from(doy - (153 * mp + 2) / 5 + 1).unwrap_or(1);
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let month = u32::try_from(month).unwrap_or(1);
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Byte counts as the reader reads sizes.
fn bytes(count: u64) -> String {
    let kb = 1024.0;
    let mb = kb * 1024.0;
    let gb = mb * 1024.0;
    let n = count as f64;
    if n >= gb {
        format!("{:.1} GB", n / gb)
    } else if n >= mb {
        format!("{:.1} MB", n / mb)
    } else if n >= kb {
        format!("{:.0} KB", n / kb)
    } else {
        format!("{count} B")
    }
}

#[cfg(test)]
mod tests {
    use super::{bytes, civil, date};

    #[test]
    fn dates_and_sizes_read_as_the_reader_reads_them() {
        assert_eq!(date(0), "January 1, 1970");
        assert_eq!(date(1_326_758_400_000), "January 17, 2012");
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(bytes(512), "512 B");
        assert_eq!(bytes(2048), "2 KB");
        assert_eq!(bytes(5 * 1024 * 1024), "5.0 MB");
    }
}
