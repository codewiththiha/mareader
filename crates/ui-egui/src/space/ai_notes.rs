//! Saved answers on selected passages, packed as responsive note cards.

use super::note_selection::{Item, Selection};
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent};
use egui::{Frame, Margin, RichText, Sense, Stroke, Ui, pos2, vec2};
use mareader_engine::space::AiNoteGroup;
use mareader_library::{AiSelection, Spot};

const MIN_CARD_W: f32 = 320.0;
const GAP: f32 = 12.0;
const MAX_COLUMNS: usize = 4;
const CARD_INSET: f32 = 14.0;
const SOURCE_MAX_H: f32 = 90.0;
const ANSWER_MAX_H: f32 = 240.0;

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
                ui.label(RichText::new(&group.title).strong().color(t.ink));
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
        let across = if cards {
            (((width + GAP) / (MIN_CARD_W + GAP)).floor() as usize)
                .clamp(1, MAX_COLUMNS)
                .min(group.rows.len().max(1))
        } else {
            1
        };
        let card_width = (width / across as f32 - GAP).max(1.0);
        let packed = crate::layout::masonry::pack(&group.rows, across, GAP, |row| {
            height(ui, row, card_width, t)
        });
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.columns(across, |columns| {
            for (column, rows) in columns.iter_mut().zip(&packed) {
                column.spacing_mut().item_spacing = vec2(0.0, 0.0);
                for (index, row_index) in rows.iter().enumerate() {
                    if index > 0 {
                        column.add_space(GAP);
                    }
                    if let Some(row) = group.rows.get(*row_index) {
                        draw_card(
                            column, group.book, row, card_width, selection, reveal, t, out,
                        );
                    }
                }
            }
        });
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
        ui.id().with(("space-ai-list", row.id.0)),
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
    let meta = page(row.spot).map_or(String::new(), |page| format!("p. {}", page + 1));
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
    let text = format!("{}  ·  {}", row.name, row.source);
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
    interact(ui, rect, book, row.id, selection, reveal, t, out);
}

#[allow(clippy::too_many_arguments)]
fn draw_card(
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
            .show(ui, |ui| content(ui, row, width, book, selection, t, out));
        ui.add_space(GAP * 0.5);
        interact(
            ui,
            frame.response.rect,
            book,
            row.id,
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
    out: &mut Commands,
) {
    ui.set_width(width - CARD_INSET * 2.0 - 2.0);
    ui.spacing_mut().item_spacing.y = 8.0;
    ui.vertical(|ui| {
        ui.label(RichText::new(&row.name).strong().color(t.ink));
        let source = egui::Button::new(RichText::new(&row.source).color(t.accent))
            .frame(false)
            .wrap();
        egui::ScrollArea::vertical()
            .id_salt(("space-ai-source", row.id.0))
            .max_height(SOURCE_MAX_H)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                if ui
                    .add(source)
                    .on_hover_text("Show this selection in the book")
                    .clicked()
                {
                    selection.ask_open(Item::Ai(row.id), book);
                }
            });
        egui::ScrollArea::vertical()
            .id_salt(("space-ai-answer", row.id.0))
            .max_height(ANSWER_MAX_H)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.add(egui::Label::new(&row.result).wrap().selectable(true));
            });
        if let Some(page) = page(row.spot) {
            ui.label(
                RichText::new(format!("Page {}", page + 1))
                    .size(t.text_small)
                    .color(t.muted),
            );
        }
    });
}

#[allow(clippy::too_many_arguments)]
fn interact(
    ui: &mut Ui,
    rect: egui::Rect,
    book: mareader_library::BookId,
    id: mareader_library::AiSelectionId,
    selection: &mut Selection,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
) {
    let item = Item::Ai(id);
    let hit = ui.interact(rect, ui.id().with(("space-ai-row", id.0)), Sense::click());
    hit.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            format!("Open saved AI answer: {}", id.0),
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
    if selected || hit.hovered() {
        let (width, color) = if selected {
            (2.5, t.accent)
        } else {
            (1.5, t.accent.gamma_multiply(0.8))
        };
        ui.painter().rect_stroke(
            rect,
            12.0,
            Stroke::new(width, color),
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

fn height(ui: &Ui, row: &AiSelection, width: f32, t: &Tokens) -> f32 {
    let text_width = (width - CARD_INSET * 2.0 - 2.0).max(1.0);
    let line = |text: &str, font| {
        ui.painter()
            .layout(text.to_owned(), font, t.ink, text_width)
            .size()
            .y
    };
    let title = line(&row.name, theme::semibold(t.text));
    let source = line(&row.source, theme::medium(t.text)).clamp(22.0, SOURCE_MAX_H);
    let result = line(&row.result, egui::FontId::proportional(t.text)).clamp(22.0, ANSWER_MAX_H);
    let footer = if page(row.spot).is_some() {
        t.text_small + 8.0
    } else {
        0.0
    };
    CARD_INSET * 2.0 + title + source + result + footer + GAP * 2.0 + 18.0
}

fn page(spot: Spot) -> Option<usize> {
    match spot {
        Spot::Page { page, .. } => Some(page),
        Spot::Chars { from, .. } => Some(from[0]),
        Spot::Text { .. } | Spot::Blocks { .. } => None,
    }
}
