//! The shared responsive grid for Space's saved cards.

pub(super) const GAP: f32 = 12.0;
const MIN_WIDTH: f32 = 320.0;
const MAX_COLUMNS: usize = 4;

/// How many balanced columns fit, capped by the number of cards.
pub(super) fn columns(width: f32, cards: usize) -> usize {
    (((width + GAP) / (MIN_WIDTH + GAP)).floor() as usize)
        .clamp(1, MAX_COLUMNS)
        .min(cards.max(1))
}

/// Card width after reserving one gutter in each column.
pub(super) fn card_width(width: f32, columns: usize) -> f32 {
    (width / columns as f32 - GAP).max(1.0)
}
