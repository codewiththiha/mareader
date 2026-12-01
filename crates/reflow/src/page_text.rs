//! A page's characters, pictures and colour glyphs where they are drawn.
use std::ops::Range;
use std::sync::Arc;

use parley::{BreakReason, PositionedLayoutItem};
use skrifa::{FontRef, Tag};

use crate::block::PassageKind;
use crate::flow::{Draw, Flow, Laid, Para};
use crate::hyphen::SHY;
use crate::picture::Picture;

/// One character's box on a page, in page units.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageChar {
    pub ch: char,
    /// Left, top, width, height: its font's ascent to descent.
    pub rect: [f32; 4],
    /// Its block and byte in the book's text; none in a table.
    pub at: Option<(usize, usize)>,
}

/// One line of a page's text, in reading order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageLine {
    pub chars: Vec<PageChar>,
    /// It goes on from the line before, which wrapped rather than ended.
    pub wraps: bool,
    /// The table block it is a cell line of, if any.
    pub table: Option<usize>,
    /// The lists, figures and asides it is in, outer first: kind and which.
    pub passages: Vec<(PassageKind, usize)>,
}

impl Flow {
    /// Page `page`'s text by line; list markers are left out.
    pub fn text(&self, page: usize) -> Vec<PageLine> {
        let mut out: Vec<PageLine> = Vec::new();
        self.each_para(page, |para, range, place| {
            let passages = self.passages(place.1);
            lines(para, range, (place, &passages), &mut out)
        });
        // Turned or fitted pages show their letters elsewhere than laid.
        if self.turned(page) || self.is_fixed(page) {
            for c in out.iter_mut().flat_map(|l| l.chars.iter_mut()) {
                c.rect = self.shown_rect(page, c.rect);
            }
        }
        out
    }

    /// Page `page`'s colour glyphs, emoji mostly: boxes the theme spares.
    pub fn emojis(&self, page: usize) -> Vec<[f32; 4]> {
        let mut out = Vec::new();
        self.each_para(page, |para, range, ((x, y), _)| {
            colour_runs(para, range, (x, y), &mut out);
        });
        out.into_iter().map(|r| self.shown_rect(page, r)).collect()
    }

    /// The passages block `source` is in: each kind, and which one.
    fn passages(&self, source: Source) -> Vec<(PassageKind, usize)> {
        let (Source::Text(b) | Source::Table(b)) = source;
        let Some(block) = self.source().get(b) else {
            return Vec::new();
        };
        let passages = block.frame.passages.iter();
        passages.map(|p| (p.kind, Arc::as_ptr(p).addr())).collect()
    }

    /// Each paragraph's lines on page `page`, with where they are drawn.
    fn each_para(&self, page: usize, mut visit: impl FnMut(&Para, Range<usize>, Origin)) {
        let (left, top) = self.origin(page);
        for piece in self.pages.get(page).map_or(&[][..], Vec::as_slice) {
            let Some(set) = self.blocks.get(piece.block).filter(|s| !s.hidden) else {
                continue;
            };
            let x = left + set.x + piece.dx;
            let y = top + piece.dy;
            match (&set.draw, &*self.laid(piece.block)) {
                (Draw::Text { pad, .. }, Laid::Text { para, .. }) => {
                    let at = (x + pad, y);
                    visit(para, piece.units.clone(), (at, Source::Text(set.source)));
                }
                (Draw::Table(grid), Laid::Table(rows)) => {
                    let [pad_x, pad_y] = grid.pad;
                    for r in piece.units.clone() {
                        let (Some(&(top, _)), Some(cells)) = (set.units.get(r), rows.get(r)) else {
                            continue;
                        };
                        for (c, cell) in cells.iter().enumerate() {
                            let at = (x + c as f32 * grid.column + pad_x, y + top + pad_y);
                            visit(cell, 0..cell.layout.len(), (at, Source::Table(set.source)));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// The picture drawn at a point of page `page`, in page units.
    pub fn picture_at(&self, page: usize, x: f32, y: f32) -> Option<Arc<Picture>> {
        let shown = self.shown(page).into_iter();
        shown.rev().find_map(|([x0, y0, w, h], picture)| {
            let inside = (x0..=x0 + w).contains(&x) && (y0..=y0 + h).contains(&y);
            inside.then_some(picture)
        })
    }

    /// Page `page`'s pictures keeping colours, black art aside:
    /// left, top, width, height in page units.
    pub fn pictures(&self, page: usize) -> Vec<[f32; 4]> {
        let shown = self.shown(page).into_iter();
        shown
            .filter(|(_, p)| !p.ink())
            .map(|(rect, _)| rect)
            .collect()
    }

    /// Page `page`'s pictures where drawn, those in lines of text too.
    fn shown(&self, page: usize) -> Vec<([f32; 4], Arc<Picture>)> {
        let (left, top) = self.origin(page);
        let pieces = self.pages.get(page).map_or(&[][..], Vec::as_slice);
        let mut out = Vec::new();
        crate::raster_fx::piece_pictures(&self.blocks, pieces, (left, top), &mut out);
        self.each_para(page, |para, range, ((x, y), _)| {
            if para.pictures.is_empty() {
                return;
            }
            for line in range.filter_map(|n| para.layout.get(n)) {
                for item in line.items() {
                    let PositionedLayoutItem::InlineBox(b) = item else {
                        continue;
                    };
                    let idx = usize::try_from(b.id).ok();
                    let veiled = idx.and_then(|i| para.veiled.get(i)).is_some_and(|v| *v);
                    let picture = idx.filter(|_| !veiled).and_then(|i| para.pictures.get(i));
                    if let Some(picture) = picture {
                        out.push(([x + b.x, y + b.y, b.width, b.height], Arc::clone(picture)));
                    }
                }
            }
        });
        let (pw, ph) = self.page_size();
        let decos = self.decos.get(page).map_or(&[][..], Vec::as_slice);
        crate::raster_fx::deco_pictures(
            decos,
            (&self.blocks, pieces),
            ((left, top), pw * ph * 0.5),
            &mut out,
        );
        for (rect, _) in &mut out {
            *rect = self.shown_rect(page, *rect);
        }
        out
    }
}

/// Where lines are drawn, and the block they come from.
type Origin = ((f32, f32), Source);

/// A block lines come from: a text's keep places, a table's cells don't.
#[derive(Clone, Copy)]
enum Source {
    Text(usize),
    Table(usize),
}

/// The runs of lines `range` drawn from colour fonts, boxed line-tall.
fn colour_runs(para: &Para, range: Range<usize>, (x, y): (f32, f32), out: &mut Vec<[f32; 4]>) {
    for line in range.filter_map(|n| para.layout.get(n)) {
        let m = line.metrics();
        let (top, height) = (y + m.block_min_coord, m.block_max_coord - m.block_min_coord);
        for item in line.items() {
            let PositionedLayoutItem::GlyphRun(run) = item else {
                continue;
            };
            let font = run.run().font();
            if is_colour(font.data.as_ref(), font.index) {
                out.push([x + run.offset(), top, run.advance(), height]);
            }
        }
    }
}

/// Whether a font draws in colour: layered, bitmap or SVG glyphs.
fn is_colour(data: &[u8], index: u32) -> bool {
    let Ok(font) = FontRef::from_index(data, index) else {
        return false;
    };
    [*b"COLR", *b"CBDT", *b"sbix", *b"SVG "]
        .iter()
        .any(|tag| font.table_data(Tag::new(tag)).is_some())
}

/// Lines `range` of `para`, its origin at `x, y`, each char boxed.
fn lines(
    para: &Para,
    range: Range<usize>,
    (place, passages): (Origin, &[(PassageKind, usize)]),
    out: &mut Vec<PageLine>,
) {
    let ((x, y), source_block) = place;
    let (block, table) = match source_block {
        Source::Text(b) => (Some(b), None),
        Source::Table(b) => (None, Some(b)),
    };
    let layout = &para.layout;
    // Soft hyphens were put into the text; offsets skip them.
    let marks = &para.marks;
    let source = |i: usize| i - SHY.len_utf8() * marks.partition_point(|&m| m < i);
    for n in range {
        let Some(line) = layout.get(n) else {
            continue;
        };
        let m = line.metrics();
        // Clusters left to right, as drawn; then back into text order.
        let mut at = x + m.inline_min_coord + m.offset;
        let mut clusters = Vec::new();
        for run in line.runs() {
            let f = run.font_metrics();
            // The letters' own height: line spacing is gap, not text.
            let top = (m.baseline - f.ascent).max(m.block_min_coord);
            let bottom = (m.baseline + f.descent).min(m.block_max_coord);
            let (top, height) = if bottom > top {
                (y + top, bottom - top)
            } else {
                (y + m.block_min_coord, m.block_max_coord - m.block_min_coord)
            };
            for c in run.visual_clusters() {
                // What draws no glyph takes no room, but a ligature shares.
                let drawn = c.is_ligature_continuation() || c.glyphs().next().is_some();
                let w = if drawn { c.advance() } else { 0.0 };
                clusters.push((c.text_range(), at, w, top, height));
                at += w;
            }
        }
        clusters.sort_by_key(|(r, ..)| r.start);
        let mut chars = Vec::new();
        for (r, left, w, top, height) in clusters {
            let start = r.start;
            let s = para.text.get(r).unwrap_or_default();
            let kept: Vec<(usize, char)> = s
                .char_indices()
                .filter(|&(_, c)| c != SHY && c != '\n')
                .collect();
            let share = w / kept.len().max(1) as f32;
            for (i, (byte, ch)) in kept.into_iter().enumerate() {
                let rect = [left + share * i as f32, top, share, height];
                let at = block.map(|b| (b, source(start + byte)));
                chars.push(PageChar { ch, rect, at });
            }
        }
        let wrapped = |b| matches!(b, BreakReason::Regular | BreakReason::Emergency);
        let before = n.checked_sub(1).and_then(|p| layout.get(p));
        let wraps = before.is_some_and(|l| wrapped(l.break_reason()));
        out.push(PageLine {
            chars,
            wraps,
            table,
            passages: passages.to_vec(),
        });
    }
}

#[cfg(test)]
mod tests;
