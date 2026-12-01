//! The shared egui masonry grid for Space's saved cards.

use egui::{Ui, vec2};

pub(super) const GAP: f32 = 12.0;
const MIN_WIDTH: f32 = 320.0;
const MAX_COLUMNS: usize = 4;

/// How many balanced columns fit, capped by the number of cards.
fn columns(width: f32, cards: usize) -> usize {
    (((width + GAP) / (MIN_WIDTH + GAP)).floor() as usize)
        .clamp(1, MAX_COLUMNS)
        .min(cards.max(1))
}

/// Card width after reserving one gutter in each column.
fn card_width(width: f32, columns: usize) -> f32 {
    (width / columns as f32 - GAP).max(1.0)
}

/// Packs `rows` by measured height and lays them out across balanced columns.
pub(super) fn show<T>(
    ui: &mut Ui,
    width: f32,
    rows: &[T],
    mut measure: impl FnMut(&Ui, &T, f32) -> f32,
    mut draw: impl FnMut(&mut Ui, &T, f32),
) {
    let across = columns(width, rows.len());
    let width_card = card_width(width, across);
    let packed = mareader_engine::layout::masonry::pack(rows, across, GAP, |row| {
        measure(ui, row, width_card)
    });
    ui.spacing_mut().item_spacing.x = 0.0;
    ui.columns(across, |cols| {
        for (column, indices) in cols.iter_mut().zip(&packed) {
            column.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for (pos, row_index) in indices.iter().enumerate() {
                if pos > 0 {
                    column.add_space(GAP);
                }
                if let Some(row) = rows.get(*row_index) {
                    draw(column, row, width_card);
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::{card_width, columns};

    #[test]
    fn adds_columns_at_minimum_card_width_and_caps_at_four() {
        assert_eq!(columns(651.0, 8), 1);
        assert_eq!(columns(652.0, 8), 2);
        assert_eq!(columns(2000.0, 8), 4);
    }

    #[test]
    fn does_not_make_more_columns_than_cards() {
        assert_eq!(columns(2000.0, 2), 2);
        assert_eq!(columns(2000.0, 0), 1);
    }

    #[test]
    fn reserves_gutters_and_keeps_card_width_positive() {
        assert_eq!(card_width(652.0, 2), 314.0);
        assert_eq!(card_width(0.0, 1), 1.0);
    }
}
