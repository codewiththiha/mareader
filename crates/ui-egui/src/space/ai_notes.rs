//! Saved answers on selected passages, packed as responsive note cards.

use super::note_selection::{Item, Selection};
use crate::theme::{self, Tokens};
use crate::ui_command::{Commands, Sent, UiCommand};
use egui::{Frame, Margin, RichText, Sense, Stroke, Ui, vec2};
use mareader_engine::space::AiNoteGroup;

const MIN_CARD_W: f32 = 320.0;
const GAP: f32 = 12.0;
const MAX_COLUMNS: usize = 4;
const CARD_INSET: f32 = 14.0;

pub(super) fn show(
    ui: &mut Ui,
    groups: &[AiNoteGroup],
    selection: &mut Selection,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
) {
    for group in groups {
        ui.label(RichText::new(&group.title).strong().color(t.ink));
        let width = ui.available_width();
        let across = (((width + GAP) / (MIN_CARD_W + GAP)).floor() as usize)
            .clamp(1, MAX_COLUMNS);
        let cell_width = width / across as f32;
        let card_width = (cell_width - GAP).max(1.0);
        let packed = crate::layout::masonry::pack(&group.rows, across, GAP, |row| {
            height(ui, row, card_width, t)
        });
        ui.set_max_width(width);
        ui.spacing_mut().item_spacing.x = 0.0;
        ui.columns(across, |columns| {
            for (column, rows) in columns.iter_mut().zip(&packed) {
                column.spacing_mut().item_spacing = vec2(0.0, 0.0);
                for (index, row_index) in rows.iter().enumerate() {
                    if index > 0 {
                        column.add_space(GAP);
                    }
                    if let Some(row) = group.rows.get(*row_index) {
                        column.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 0.0;
                            ui.add_space(GAP * 0.5);
                            ui.set_max_width(card_width);
                            let frame = Frame::new()
                                .fill(if selection.selected(Item::Ai(row.id)) {
                                    t.accent_soft
                                } else {
                                    t.card
                                })
                                .stroke(Stroke::new(1.0, t.line))
                                .corner_radius(12.0)
                                .inner_margin(Margin::same(CARD_INSET as i8))
                                .show(ui, |ui| {
                                    ui.set_width(card_width - CARD_INSET * 2.0 - 2.0);
                                    ui.spacing_mut().item_spacing.y = 8.0;
                                    ui.vertical(|ui| {
                                        ui.label(RichText::new(&row.name).strong().color(t.ink));
                                        let source = egui::Button::new(
                                            RichText::new(&row.source).color(t.accent),
                                        )
                                        .frame(false)
                                        .wrap();
                                        egui::ScrollArea::vertical()
                                            .id_salt(("space-ai-source", row.id.0))
                                            .max_height(90.0)
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                if ui
                                                    .add(source)
                                                    .on_hover_text(
                                                        "Go to this selection in the book",
                                                    )
                                                    .clicked()
                                                {
                                                    open(out, group.book, row.id);
                                                }
                                            });
                                        egui::ScrollArea::vertical()
                                            .id_salt(("space-ai-answer", row.id.0))
                                            .max_height(150.0)
                                            .auto_shrink([false, true])
                                            .show(ui, |ui| {
                                                ui.add(
                                                    egui::Label::new(&row.result)
                                                        .wrap()
                                                        .selectable(true),
                                                );
                                            });
                                    });
                                });
                            ui.add_space(GAP * 0.5);
                            let rect = frame.response.rect;
                            let id = Item::Ai(row.id);
                            let hit = ui.interact(
                                rect,
                                ui.id().with(("space-ai-row", row.id.0)),
                                Sense::click(),
                            );
                            if rect.intersect(ui.clip_rect()).is_positive() {
                                selection.visible(id);
                            }
                            selection.menu(&hit, id, group.book, out);
                            if hit.clicked() {
                                if selection.active() {
                                    selection.toggle(id);
                                } else {
                                    open(out, group.book, row.id);
                                }
                            }
                            if let Some((key, pending, _)) = reveal
                                && *key == row.id.0
                                && *pending
                            {
                                ui.scroll_to_rect(rect, Some(egui::Align::Center));
                                *pending = false;
                            }
                            super::locateglow::draw(ui, rect, row.id.0, reveal, t);
                        });
                    }
                }
            }
        });
        ui.add_space(GAP);
    }
}

fn height(ui: &Ui, row: &mareader_library::AiSelection, width: f32, t: &Tokens) -> f32 {
    let text_width = (width - CARD_INSET * 2.0 - 2.0).max(1.0);
    let line = |text: &str, font| {
        ui.painter()
            .layout(text.to_owned(), font, t.ink, text_width)
            .size()
            .y
    };
    let title = line(&row.name, theme::semibold(t.text));
    let source = line(&row.source, theme::medium(t.text))
        .min(90.0)
        .max(22.0);
    let result = line(&row.result, egui::FontId::proportional(t.text))
        .min(150.0)
        .max(22.0);
    CARD_INSET * 2.0 + title + source + result + GAP * 2.0 + 18.0
}

fn open(out: &mut Commands, book: mareader_library::BookId, id: mareader_library::AiSelectionId) {
    out.push(Sent::Ui(UiCommand::OpenSpaceAi { book, id }));
}
