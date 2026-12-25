//! Thumbnail grid geometry and spread-aware active-page alignment.

use std::ops::Range;

use egui::{Rect, Vec2, pos2, vec2};
use mareader_engine::pane::ViewMode;

use crate::documents::Reading;

/// A cell's full page width; narrower rails shrink it.
pub const CELL_W: f32 = 120.0;
/// The narrowest a cell may shrink to, at the rail's narrowest.
pub(super) const MIN_CELL_W: f32 = 96.0;
pub(super) const GAP: f32 = 12.0;
pub(super) const PAD: f32 = 12.0;
/// Most columns the rail holds, at its widest.
pub(super) const MAX_COLUMNS: usize = 3;

/// Columns the rail holds at `width`; spreads always pair up in two.
pub(super) fn columns_for(width: f32, spread: bool) -> usize {
    let three = MAX_COLUMNS as f32 * MIN_CELL_W + (MAX_COLUMNS - 1) as f32 * GAP + 2.0 * PAD;
    if spread || width < three {
        2
    } else {
        MAX_COLUMNS
    }
}

/// One cell's width at `width`: shrunk to fit, never past full or narrowest.
fn cell_width(width: f32, columns: usize) -> f32 {
    let span = width - 2.0 * PAD - (columns - 1) as f32 * GAP;
    (span / columns as f32).clamp(MIN_CELL_W, CELL_W)
}
/// The page number band under each page.
pub(super) const BAND: f32 = 22.0;
const ROW_GAP: f32 = 8.0;

/// Where each page's cell sits, from the first page's shape.
pub(super) struct Grid {
    left: f32,
    /// The box every page is fitted into.
    pub(super) cell: Vec2,
    pub(super) columns: usize,
    cell_w: f32,
    pub(super) pitch: f32,
    pub(super) rows: usize,
    offset: usize,
    rtl: bool,
}

impl Grid {
    pub(super) fn new(
        width: f32,
        first: Option<(f32, f32)>,
        count: usize,
        (offset, rtl): (usize, bool),
        spread: bool,
    ) -> Self {
        // Mixed sizes share the first page's box; 3:4 if it has none.
        let aspect = first
            .map_or(4.0 / 3.0, |(w, h)| h / w.max(1.0))
            .clamp(0.3, 3.0);
        let columns = columns_for(width, spread);
        let cell_w = cell_width(width, columns);
        let cell = vec2(cell_w, (cell_w * aspect).round());
        let span = columns as f32 * cell_w + (columns - 1) as f32 * GAP;
        let rows = if count == 0 {
            0
        } else {
            (count + offset).div_ceil(columns)
        };
        Self {
            left: ((width - span) / 2.0).max(PAD),
            cell,
            columns,
            cell_w,
            pitch: cell.y + BAND + ROW_GAP,
            rows,
            offset,
            rtl,
        }
    }

    pub(super) fn height(&self) -> f32 {
        2.0 * PAD + self.rows as f32 * self.pitch - ROW_GAP
    }

    /// The cell of `page`, page box and band, from the content's top left.
    pub(super) fn cell(&self, page: usize) -> Rect {
        let slot = page + self.offset;
        let (row, raw_col) = (slot / self.columns, slot % self.columns);
        let col = if self.rtl {
            self.columns - 1 - raw_col
        } else {
            raw_col
        };
        let min = pos2(
            self.left + col as f32 * (self.cell_w + GAP),
            PAD + row as f32 * self.pitch,
        );
        Rect::from_min_size(min, self.cell + vec2(0.0, BAND))
    }

    /// The cells covering `pages`, united into one box for scrolling.
    pub(super) fn span(&self, mut pages: Range<usize>) -> Option<Rect> {
        let first = self.cell(pages.next()?);
        Some(pages.fold(first, |box_, page| box_.union(self.cell(page))))
    }

    /// Pages whose cells fall in `rows`.
    pub(super) fn pages(&self, rows: Range<usize>, count: usize) -> Range<usize> {
        let start = (rows.start * self.columns).saturating_sub(self.offset);
        let end = (rows.end * self.columns)
            .saturating_sub(self.offset)
            .min(count);
        start.min(end)..end
    }

    /// Rows meeting the band from `top` to `bottom`.
    pub(super) fn rows(&self, top: f32, bottom: f32) -> Range<usize> {
        let first = ((top - PAD) / self.pitch).floor().max(0.0) as usize;
        let last = ((bottom - PAD) / self.pitch).ceil().max(0.0) as usize + 1;
        first.min(self.rows)..last.min(self.rows)
    }
}

/// Leading blank slot and column order so spreads pair on one row.
///
/// The flag marks spread mode, where the grid always pairs in two.
pub(super) fn spread_align(reading: &Reading) -> (usize, bool, bool) {
    if reading.mode != ViewMode::Spread {
        return (0, false, false);
    }
    let lead = usize::from(reading.document.lead() == 1);
    (lead, reading.document.right_to_left(), true)
}

/// The pages currently shown in the reader: one, or the active spread pair.
pub(super) fn active_pages(
    mode: ViewMode,
    current: usize,
    lead: usize,
    count: usize,
) -> Range<usize> {
    if count == 0 {
        return 0..0;
    }
    let page = current.min(count - 1);
    let (first, shown) = mode.span(page, lead);
    first..first.saturating_add(shown).min(count)
}

pub(super) fn shown_pages(reading: &Reading, count: usize) -> Range<usize> {
    active_pages(
        reading.mode,
        reading.current,
        reading.document.lead(),
        count,
    )
}

/// The page's own shape, fitted and centred in the shared box.
pub(super) fn fitted(boxed: Rect, size: (f32, f32)) -> Rect {
    let (w, h) = (size.0.max(1.0), size.1.max(1.0));
    let scale = (boxed.width() / w).min(boxed.height() / h);
    Rect::from_center_size(boxed.center(), vec2(w * scale, h * scale))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spread_mode_marks_both_pages_respecting_lead_and_end() {
        assert_eq!(active_pages(ViewMode::Single, 2, 0, 10), 2..3);
        assert_eq!(active_pages(ViewMode::Vertical, 2, 0, 10), 2..3);
        assert_eq!(active_pages(ViewMode::Horizontal, 2, 0, 10), 2..3);
        assert_eq!(active_pages(ViewMode::Spread, 0, 0, 5), 0..2);
        assert_eq!(active_pages(ViewMode::Spread, 1, 0, 5), 0..2);
        assert_eq!(active_pages(ViewMode::Spread, 2, 0, 5), 2..4);
        assert_eq!(active_pages(ViewMode::Spread, 4, 0, 5), 4..5);
        assert_eq!(active_pages(ViewMode::Spread, 0, 1, 6), 0..1);
        assert_eq!(active_pages(ViewMode::Spread, 1, 1, 6), 1..3);
        assert_eq!(active_pages(ViewMode::Spread, 2, 1, 6), 1..3);
        assert_eq!(active_pages(ViewMode::Spread, 5, 1, 6), 5..6);
        assert_eq!(active_pages(ViewMode::Spread, 2, usize::MAX, 6), 2..3);
        assert_eq!(active_pages(ViewMode::Spread, 0, 0, 0), 0..0);
    }

    #[test]
    fn spread_grid_pairs_led_and_rtl_pages_and_unites_their_span() {
        let ltr = Grid::new(288.0, Some((100.0, 100.0)), 6, (1, false), true);
        assert_eq!(ltr.rows, 4);
        assert_eq!(ltr.pages(0..1, 6), 0..1);
        assert_eq!(ltr.pages(1..2, 6), 1..3);
        assert_eq!(ltr.pages(3..4, 6), 5..6);
        assert!(ltr.cell(0).left() > ltr.cell(1).left());
        assert_eq!(ltr.cell(1).top(), ltr.cell(2).top());
        assert_eq!(ltr.span(0..0), None);
        assert_eq!(ltr.span(1..3), Some(ltr.cell(1).union(ltr.cell(2))));
        let rtl = Grid::new(288.0, Some((100.0, 100.0)), 6, (1, true), true);
        assert!(rtl.cell(0).left() < rtl.cell(1).left());
        assert_eq!(rtl.cell(1).top(), rtl.cell(2).top());
        assert!(rtl.cell(2).left() < rtl.cell(1).left());
    }

    #[test]
    fn columns_shrink_then_grow_with_the_rail() {
        let (lo, hi) = mareader_settings::ChromeSettings::SIDEBAR_WIDTH;
        // The persisted bounds are two narrowest and three fullest cells.
        assert_eq!(2.0 * MIN_CELL_W + GAP + 2.0 * PAD, lo);
        assert_eq!(MAX_COLUMNS as f32 * CELL_W + 2.0 * GAP + 2.0 * PAD, hi);
        let page = Some((612.0, 792.0));
        // Narrowest: two shrunk cells fill the rail.
        let narrow = Grid::new(lo, page, 6, (0, false), false);
        assert_eq!(narrow.columns, 2);
        assert_eq!(narrow.cell.x, MIN_CELL_W);
        assert_eq!(narrow.cell(0).left(), PAD);
        assert_eq!(narrow.cell(1).right(), lo - PAD);
        // The default rail: two full cells centred.
        let mid = Grid::new(288.0, page, 6, (0, false), false);
        assert_eq!(mid.columns, 2);
        assert_eq!(mid.cell.x, CELL_W);
        assert_eq!(mid.cell(0).left(), 18.0);
        // Wider still two, until three fit at their narrowest.
        let under = Grid::new(335.0, page, 6, (0, false), false);
        assert_eq!(under.columns, 2);
        assert_eq!(under.cell.x, CELL_W);
        // Widest: three full cells, two rows for six pages.
        let wide = Grid::new(hi, page, 6, (0, false), false);
        assert_eq!(wide.columns, 3);
        assert_eq!(wide.cell.x, CELL_W);
        assert_eq!(wide.rows, 2);
        assert_eq!(wide.cell(2).right(), hi - PAD);
        // A spread at the widest rail still pairs two to a row.
        let spread = Grid::new(hi, page, 6, (1, false), true);
        assert_eq!(spread.columns, 2);
        assert_eq!(spread.cell(1).top(), spread.cell(2).top());
    }
}
