//! Where pages sit: two scrolling strips and two paged frames.

use std::ops::Range;

use egui::{Align, Pos2, Rect, Vec2, pos2, vec2};
use mareader_session::PageSize;

/// Between pages in a strip unless No Gap; around the content.
pub const GAP: f32 = 12.0;
pub const MARGIN: f32 = 16.0;

use mareader_engine::pane::ViewMode;

/// What a fit measures: what shows together, at zoom 1.
pub fn fit_box(
    mode: ViewMode,
    sizes: &[PageSize],
    (page, lead): (usize, usize),
) -> Option<PageSize> {
    let (start, shown) = mode.span(page, lead);
    let first = *sizes.get(start).or(sizes.first())?;
    let second = sizes.get(start + 1).filter(|_| shown == 2);
    Some(second.map_or(first, |s| PageSize {
        width: first.width + s.width,
        height: first.height.max(s.height),
    }))
}

/// Everything a layout depends on; it rebuilds when one changes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Inputs {
    pub mode: ViewMode,
    /// The pane, and what a pinned bar covers of its top.
    pub frame: Vec2,
    pub inset: f32,
    pub zoom: f32,
    /// The paged modes' first page shown.
    pub focus: usize,
    /// Space between a strip's pages, and air beside the pages.
    pub gap: f32,
    pub margin: f32,
    /// Where vertical pages sit across a wider pane, `margin` off an edge.
    pub align: Align,
    /// A spread's first page sits right, as a right-to-left book's.
    pub rtl: bool,
    /// The pages a book wants alone before spreads pair them.
    pub lead: usize,
}

/// Page rects in content space, for the pages laid out.
#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub inputs: Inputs,
    /// Rects of pages `first..first + rects.len()`.
    first: usize,
    rects: Vec<Rect>,
    pub size: Vec2,
}

impl Layout {
    /// One zoom for every page, so text stays one size.
    pub fn new(sizes: &[PageSize], inputs: Inputs) -> Self {
        let zoom = inputs.zoom;
        let scaled = |s: &PageSize| vec2(s.width, s.height) * zoom;
        let top = inputs.inset + MARGIN;
        let frame = inputs.frame;
        match inputs.mode {
            ViewMode::Vertical => {
                let (gap, side) = (inputs.gap, inputs.margin);
                let widest = sizes.iter().map(|s| scaled(s).x).fold(0.0, f32::max);
                let width = frame.x.max(widest + 2.0 * side);
                let mut y = top;
                let rects = sizes
                    .iter()
                    .map(|s| {
                        let size = scaled(s);
                        let x = match inputs.align {
                            Align::Min => side,
                            Align::Center => (width - size.x) / 2.0,
                            Align::Max => width - side - size.x,
                        };
                        let r = Rect::from_min_size(pos2(x, y), size);
                        y += size.y + gap;
                        r
                    })
                    .collect();
                let size = vec2(width, (y - gap + MARGIN).max(top + MARGIN));
                Self::with(inputs, 0, rects, size)
            }
            ViewMode::Horizontal => {
                let tallest = sizes.iter().map(|s| scaled(s).y).fold(0.0, f32::max);
                let height = frame.y.max(top + tallest + MARGIN);
                let (gap, room) = (inputs.gap, height - top - MARGIN);
                let mut x = MARGIN;
                let rects = sizes
                    .iter()
                    .map(|s| {
                        let size = scaled(s);
                        let r = Rect::from_min_size(pos2(x, top + (room - size.y) / 2.0), size);
                        x += size.x + gap;
                        r
                    })
                    .collect();
                let size = vec2((x - gap + MARGIN).max(2.0 * MARGIN), height);
                Self::with(inputs, 0, rects, size)
            }
            ViewMode::Single | ViewMode::Spread => {
                let (first, count) = inputs.mode.span(inputs.focus, inputs.lead);
                let shown: Vec<Vec2> = sizes.iter().skip(first).take(count).map(scaled).collect();
                let block = vec2(
                    shown.iter().map(|s| s.x).sum::<f32>(),
                    shown.iter().map(|s| s.y).fold(0.0, f32::max),
                ) + 2.0 * vec2(inputs.margin, MARGIN);
                // Centred in what the bar leaves, scrolling once larger.
                let room = vec2(frame.x, frame.y - inputs.inset);
                let at = pos2(
                    ((room.x - block.x) / 2.0).max(0.0) + inputs.margin,
                    inputs.inset + ((room.y - block.y) / 2.0).max(0.0) + MARGIN,
                );
                let mut x = at.x;
                let mut rects: Vec<Rect> = shown
                    .iter()
                    .map(|s| {
                        let r = Rect::from_min_size(pos2(x, at.y), *s);
                        x += s.x;
                        r
                    })
                    .collect();
                if inputs.rtl
                    && let [first, second] = rects.as_mut_slice()
                {
                    // The pair swaps sides, keeping its own widths.
                    let (left, w) = (first.left(), second.width());
                    *second = second.translate(vec2(left - second.left(), 0.0));
                    *first = first.translate(vec2(w, 0.0));
                }
                let size = vec2(frame.x.max(block.x), frame.y.max(inputs.inset + block.y));
                Self::with(inputs, first, rects, size)
            }
        }
    }

    fn with(inputs: Inputs, first: usize, rects: Vec<Rect>, size: Vec2) -> Self {
        Self {
            inputs,
            first,
            rects,
            size,
        }
    }

    pub fn zoom(&self) -> f32 {
        self.inputs.zoom
    }

    /// The pages laid out: all of them in a strip.
    pub fn pages(&self) -> Range<usize> {
        self.first..self.first + self.rects.len()
    }

    pub fn rect(&self, page: usize) -> Option<Rect> {
        self.rects.get(page.checked_sub(self.first)?).copied()
    }

    /// The pages meeting `viewport`, in content space.
    pub fn visible(&self, viewport: Rect) -> Range<usize> {
        let (first, end) = match self.inputs.mode {
            ViewMode::Vertical => (
                self.rects.partition_point(|r| r.bottom() <= viewport.top()),
                self.rects.partition_point(|r| r.top() < viewport.bottom()),
            ),
            ViewMode::Horizontal => (
                self.rects.partition_point(|r| r.right() <= viewport.left()),
                self.rects.partition_point(|r| r.left() < viewport.right()),
            ),
            ViewMode::Single | ViewMode::Spread => {
                let meets = |r: &Rect| r.intersects(viewport);
                let first = self.rects.iter().position(meets);
                let last = self.rects.iter().rposition(meets);
                match (first, last) {
                    (Some(a), Some(b)) => (a, b + 1),
                    _ => (0, 0),
                }
            }
        };
        self.first + first..self.first + end.max(first)
    }

    /// The page at a content point, and the point in page units.
    pub fn locate(&self, p: Pos2) -> Option<(usize, Vec2)> {
        let last = self.rects.len().checked_sub(1)?;
        let gap = self.inputs.gap;
        let i = match self.inputs.mode {
            ViewMode::Vertical => self.rects.partition_point(|r| r.bottom() + gap <= p.y),
            ViewMode::Horizontal => self.rects.partition_point(|r| r.right() + gap <= p.x),
            // A spread's pages touch: the one nearer the point.
            ViewMode::Single | ViewMode::Spread => self
                .rects
                .iter()
                .map(|r| r.distance_sq_to_pos(p))
                .enumerate()
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .map_or(0, |(i, _)| i),
        };
        let i = i.min(last);
        let rect = self.rects.get(i)?;
        Some((self.first + i, (p - rect.min) / self.zoom()))
    }

    /// Where a point `locate` found sits in this layout.
    pub fn place(&self, page: usize, at: Vec2) -> Option<Pos2> {
        Some(self.rect(page)?.min + at * self.zoom())
    }

    /// The scroll offset that starts the view at `page`.
    pub fn reveal(&self, page: usize) -> Option<Vec2> {
        let rect = self.rect(page)?;
        let frame = self.inputs.frame;
        let centred = ((self.size - frame) / 2.0).max(Vec2::ZERO);
        // Only the gap shows above a later page, not its neighbour.
        let before = if page == 0 { MARGIN } else { self.inputs.gap };
        let offset = match self.inputs.mode {
            ViewMode::Vertical => vec2(centred.x, rect.top() - self.inputs.inset - before),
            ViewMode::Horizontal => vec2(rect.left() - before, centred.y),
            ViewMode::Single | ViewMode::Spread => vec2(centred.x, 0.0),
        };
        Some(offset.max(Vec2::ZERO))
    }
}

#[cfg(test)]
mod tests;
