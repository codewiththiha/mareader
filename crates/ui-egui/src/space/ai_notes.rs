//! Saved answers on selected passages, packed as responsive note cards.

use super::{
    card_grid::{self, GAP},
    note_selection::{Item, Selection},
};
use crate::theme::{self, Tokens};
use crate::ui_command::Commands;
use egui::{Frame, Margin, RichText, Sense, Stroke, Ui, pos2, vec2};
use mareader_engine::space::{AiNoteGroup, day};
use mareader_library::{AiSelection, Spot};

const CARD_INSET: f32 = 14.0;
const SOURCE_ROWS: usize = 3;
const ANSWER_ROWS: usize = 5;

#[allow(clippy::too_many_arguments)]
pub(super) fn show(
    ui: &mut Ui,
    groups: &[AiNoteGroup],
    show_book_heading: bool,
    cards: bool,
    selection: &mut Selection,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
) {
    for group in groups {
        if show_book_heading {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 8.0;
                ui.label(
                    RichText::new(super::look::title(&group.title))
                        .strong()
                        .color(t.ink),
                );
                super::look::tag(
                    ui,
                    &group.rows.len().to_string(),
                    (t.muted, t.ink.gamma_multiply(0.07)),
                    10.0,
                );
            });
        }
        let width = ui.available_width();
        if !cards {
            ui.spacing_mut().item_spacing.y = 4.0;
            for row in &group.rows {
                list_row(ui, group.book, row, selection, reveal, t, out);
            }
            ui.add_space(GAP);
            continue;
        }
        card_grid::show(
            ui,
            width,
            &group.rows,
            |ui, row, card_width| height(ui, row, card_width, t),
            |column, row, card_width| {
                draw_card(
                    column, group.book, row, card_width, selection, reveal, t, out,
                );
            },
        );
        ui.add_space(GAP);
    }
}

/// List view uses one scan line; opening the item reveals its full answer.
fn list_row(
    ui: &mut Ui,
    book: mareader_library::BookId,
    row: &AiSelection,
    selection: &mut Selection,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
) {
    let height = 42.0;
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let response = ui.interact(
        rect,
        ui.scope_id().with(("space-ai-list", row.id.0)),
        Sense::click(),
    );
    if selection.selected(Item::Ai(row.id)) || response.hovered() {
        ui.painter().rect_filled(
            rect,
            egui::CornerRadius::same(10),
            if selection.selected(Item::Ai(row.id)) {
                t.accent_soft
            } else {
                t.hover
            },
        );
    }
    let meta = meta(row);
    let meta_galley = ui
        .painter()
        .layout_no_wrap(meta, theme::medium(t.text_small), t.muted);
    let right = rect.right() - 10.0;
    let meta_width = meta_galley.size().x;
    if meta_width > 0.0 {
        ui.painter().galley(
            pos2(
                right - meta_width,
                rect.center().y - meta_galley.size().y * 0.5,
            ),
            meta_galley,
            t.muted,
        );
    }
    let text = format!("{} · {}", row.name, super::look::clean(&row.source));
    let mut job = egui::text::LayoutJob::simple(
        text,
        theme::medium(t.text),
        t.ink,
        (right - meta_width - rect.left() - 28.0).max(60.0),
    );
    job.wrap.max_rows = 1;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(rect.left() + 14.0, rect.center().y - galley.size().y * 0.5),
        galley,
        t.ink,
    );
    interact(ui, rect, book, row, selection, reveal, t, out);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_card(
    ui: &mut Ui,
    book: mareader_library::BookId,
    row: &AiSelection,
    width: f32,
    selection: &mut Selection,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.add_space(GAP * 0.5);
        ui.set_max_width(width);
        let frame = Frame::new()
            .fill(if selection.selected(Item::Ai(row.id)) {
                t.accent_soft
            } else {
                t.card
            })
            .stroke(Stroke::new(1.0, t.line))
            .corner_radius(12.0)
            .inner_margin(Margin::same(CARD_INSET as i8))
            .show(ui, |ui| content(ui, row, width, book, selection, t));
        ui.add_space(GAP * 0.5);
        interact(
            ui,
            frame.response.rect,
            book,
            row,
            selection,
            reveal,
            t,
            out,
        );
    });
}

fn content(
    ui: &mut Ui,
    row: &AiSelection,
    width: f32,
    book: mareader_library::BookId,
    selection: &mut Selection,
    t: &Tokens,
) {
    ui.set_width(width - CARD_INSET * 2.0 - 2.0);
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.vertical(|ui| {
        super::look::tag(ui, &row.name, (t.accent, t.accent_soft), 10.0);
        let inner = ui.available_width();
        let clean_source = super::look::clean(&row.source);
        let source = clamped(
            ui,
            &clean_source,
            theme::medium(t.text),
            t.ink.gamma_multiply(0.82),
            inner - 12.0,
            SOURCE_ROWS,
        );
        let (rect, hit) = ui.allocate_exact_size(vec2(inner, source.size().y), Sense::click());
        hit.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Button, true, clean_source.as_str())
        });
        ui.painter().rect_filled(
            egui::Rect::from_min_size(rect.min, vec2(3.0, rect.height())),
            1.5,
            t.accent,
        );
        ui.painter()
            .galley(pos2(rect.left() + 10.0, rect.top()), source, t.ink);
        if hit.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
        }
        if hit
            .on_hover_text("Show this selection in the book")
            .clicked()
        {
            selection.ask_open(Item::Ai(row.id), book);
        }
        let answer = clamped(
            ui,
            &super::look::clean(&row.result),
            egui::FontId::proportional(t.text),
            t.ink,
            inner,
            ANSWER_ROWS,
        );
        let (rect, _) = ui.allocate_exact_size(vec2(inner, answer.size().y), Sense::hover());
        ui.painter().galley(rect.min, answer, t.ink);
        ui.label(RichText::new(meta(row)).size(t.text_small).color(t.muted));
    });
}

#[allow(clippy::too_many_arguments)]
fn interact(
    ui: &mut Ui,
    rect: egui::Rect,
    book: mareader_library::BookId,
    row: &AiSelection,
    selection: &mut Selection,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
) {
    let id = row.id;
    let item = Item::Ai(id);
    let hit = ui.interact(
        rect,
        ui.scope_id().with(("space-ai-row", id.0)),
        Sense::click(),
    );
    hit.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::Role::Button,
            true,
            format!("Open saved AI answer: {}", row.name),
        )
    });
    let press = super::press::long_press(ui, &hit, item);
    if press.selected {
        selection.toggle(item);
        ui.ctx().request_repaint();
    }
    if rect.intersect(ui.clip_rect()).is_positive() {
        selection.visible(item);
    }
    selection.menu(&hit, item, book, out);
    let selected = selection.selected(item);
    if hit.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    if selected {
        ui.painter().rect_stroke(
            rect,
            12.0,
            Stroke::new(2.5, t.accent),
            egui::StrokeKind::Inside,
        );
    }
    if hit.clicked() && !press.consume_click {
        if selection.active() {
            selection.toggle(item);
        } else {
            selection.ask_open(item, book);
        }
    }
    if let Some((key, pending, _)) = reveal
        && *key == id.0
        && *pending
    {
        ui.scroll_to_rect(rect, Some(egui::Align::Center));
        *pending = false;
    }
    super::locateglow::draw(ui, rect, id.0, reveal, t);
}

/// Wrapped text cut at `rows`, ending in an ellipsis when clipped.
fn clamped(
    ui: &Ui,
    text: &str,
    font: egui::FontId,
    color: egui::Color32,
    width: f32,
    rows: usize,
) -> std::sync::Arc<egui::epaint::text::Galley> {
    let mut job = egui::text::LayoutJob::simple(text.to_owned(), font, color, width.max(1.0));
    job.wrap.max_rows = rows;
    job.wrap.overflow_character = Some('…');
    ui.painter().layout_job(job)
}

pub(super) fn height(ui: &Ui, row: &AiSelection, width: f32, t: &Tokens) -> f32 {
    let text_width = (width - CARD_INSET * 2.0 - 2.0).max(1.0);
    let line = |text: &str, font| {
        ui.painter()
            .layout(text.to_owned(), font, t.ink, text_width)
            .size()
            .y
    };
    let title = line(&row.name, theme::semibold(t.text));
    let source = clamped(
        ui,
        &row.source,
        theme::medium(t.text),
        t.ink,
        text_width - 12.0,
        SOURCE_ROWS,
    )
    .size()
    .y;
    let result = clamped(
        ui,
        &row.result,
        egui::FontId::proportional(t.text),
        t.ink,
        text_width,
        ANSWER_ROWS,
    )
    .size()
    .y;
    let footer = if page(row.spot).is_some() {
        t.text_small + 8.0
    } else {
        0.0
    };
    CARD_INSET * 2.0 + title + source + result + footer + GAP * 2.0 + 18.0
}

/// Page and day, as marks show them.
fn meta(row: &AiSelection) -> String {
    let mut meta = page(row.spot).map_or_else(String::new, |page| format!("p. {}", page + 1));
    if !meta.is_empty() {
        meta.push_str(" · ");
    }
    meta.push_str(&day(row.added));
    meta
}

fn page(spot: Spot) -> Option<usize> {
    match spot {
        Spot::Page { page, .. } => Some(page),
        Spot::Chars { from, .. } => Some(from[0]),
        Spot::Text { .. } | Spot::Blocks { .. } => None,
    }
}
