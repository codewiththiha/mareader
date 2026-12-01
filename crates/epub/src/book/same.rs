//! Cross-snapshot page identity and fallback mapping for [`Book`].

use std::sync::Arc;

use mareader_reflow::{Anchor, Block, BookFace, Content};

use super::{Book, SpinePlace};
use crate::splice::At;
use crate::xhtml::BOOK_FACE;

#[derive(Debug, Clone, PartialEq, Eq)]
enum BlockKey {
    Cover,
    Spine {
        href: String,
        item: usize,
        block: usize,
    },
}

impl Book {
    /// The page of `other` that looks just like page `page`, if any.
    pub fn same_page(&self, page: usize, other: &Self) -> Option<usize> {
        if Arc::ptr_eq(&self.flow, &other.flow) {
            return self.same_spliced_page(page, other);
        }
        let mapped = self.mapped_base_page(page, other)?;
        if !self.page_faces_match(page, other) {
            return None;
        }
        let normal = |book: &Self, page| {
            let excerpts = book.excerpts(page);
            if excerpts.is_empty() {
                return None;
            }
            excerpts
                .into_iter()
                .map(|(block, range)| Some((book.block_key(block)?, range)))
                .collect::<Option<Vec<_>>>()
        };
        let same = normal(self, page)
            .zip(normal(other, mapped))
            .is_some_and(|(a, b)| a == b)
            && self.size(page) == other.size(mapped)
            && self.column(page) == other.column(mapped)
            && self.fixed(page) == other.fixed(mapped)
            && self.turned(page) == other.turned(mapped);
        same.then_some(mapped)
    }

    /// Best-effort same-typography target when `same_page` rejects `page`.
    ///
    /// Keeps the prior raster as a stale fallback until the new page renders.
    pub fn fallback_page(&self, page: usize, other: &Self) -> Option<usize> {
        if Arc::ptr_eq(&self.flow, &other.flow) {
            return None;
        }
        self.mapped_base_page(page, other)
    }

    fn same_spliced_page(&self, page: usize, other: &Self) -> Option<usize> {
        let at = match &self.spliced {
            Some(s) => s.at(page)?,
            None => At::Base(page),
        };
        match (at, &other.spliced) {
            (At::Base(p), None) => (p < other.base_count()).then_some(p),
            (At::Base(p), Some(o)) => {
                let q = *o.from_base.get(p)?;
                (o.at(q) == Some(At::Base(p))).then_some(q)
            }
            (At::Region(r, i), Some(o)) => {
                let region = self.spliced.as_ref()?.region(r)?;
                Some(o.find(region)? + i)
            }
            (At::Region(..), None) => None,
        }
    }

    fn mapped_base_page(&self, page: usize, other: &Self) -> Option<usize> {
        if !Arc::ptr_eq(&self.identity, &other.identity)
            || self.typo != other.typo
            || self.language != other.language
            || self.rtl != other.rtl
        {
            return None;
        }
        if let Some(s) = &self.spliced
            && !matches!(s.at(page), Some(At::Base(_)))
        {
            return None;
        }
        let anchor = self.anchor(page)?;
        let key = self.block_key(anchor.block)?;
        let mapped = other.locate_key(&key, anchor.offset)?;
        if let Some(s) = &other.spliced
            && !matches!(s.at(mapped), Some(At::Base(_)))
        {
            return None;
        }
        Some(mapped)
    }

    fn has_synthetic_cover(&self) -> bool {
        let shifted = self.spine.first().is_none_or(|s| s.blocks.start == 1);
        shifted
            && matches!(
                self.blocks.first().map(|b| &b.content),
                Some(Content::Image { cover: true, .. })
            )
    }

    fn block_key(&self, block: usize) -> Option<BlockKey> {
        if let Some(place) = self.spine_place(Anchor { block, offset: 0 }) {
            return Some(BlockKey::Spine {
                href: place.href,
                item: place.item,
                block: place.block,
            });
        }
        (block == 0 && self.has_synthetic_cover()).then_some(BlockKey::Cover)
    }

    fn locate_key(&self, key: &BlockKey, offset: usize) -> Option<usize> {
        match key {
            BlockKey::Cover => self
                .has_synthetic_cover()
                .then(|| self.locate(Anchor { block: 0, offset })),
            BlockKey::Spine { href, item, block } => self.locate_spine(&SpinePlace {
                href: href.clone(),
                item: *item,
                block: *block,
                offset,
            }),
        }
    }

    fn page_faces_match(&self, page: usize, other: &Self) -> bool {
        let all_same = self.faces.len() == other.faces.len()
            && self
                .faces
                .iter()
                .zip(other.faces.iter())
                .all(|(a, b)| a.family == b.family && face_signature(a) == face_signature(b));
        if all_same {
            return true;
        }
        for (block_idx, _) in self.excerpts(page) {
            let Some(block) = self.blocks.get(block_idx) else {
                continue;
            };
            if !block_faces_match(block, &self.faces, &other.faces) {
                return false;
            }
        }
        true
    }
}

fn face_signature(face: &BookFace) -> (u32, bool, usize) {
    (face.weight.to_bits(), face.italic, face.len())
}

fn family_faces_match(a: &[BookFace], b: &[BookFace], family: &str) -> bool {
    let mut left = a
        .iter()
        .filter(|face| face.family == family)
        .map(face_signature);
    let mut right = b
        .iter()
        .filter(|face| face.family == family)
        .map(face_signature);
    loop {
        match (left.next(), right.next()) {
            (Some(l), Some(r)) if l == r => {}
            (None, None) => return true,
            _ => return false,
        }
    }
}

fn list_faces_match(list: &[String], a: &[BookFace], b: &[BookFace]) -> bool {
    list.iter()
        .filter(|family| family.starts_with(BOOK_FACE))
        .all(|family| family_faces_match(a, b, family))
}

fn text_faces_match(text: &mareader_reflow::Text, a: &[BookFace], b: &[BookFace]) -> bool {
    text.faces.iter().all(|list| list_faces_match(list, a, b))
}

fn block_faces_match(block: &Block, a: &[BookFace], b: &[BookFace]) -> bool {
    if let Some(look) = block.frame.look.as_deref()
        && !list_faces_match(&look.faces, a, b)
    {
        return false;
    }
    match &block.content {
        Content::Text(t) => text_faces_match(t, a, b),
        Content::Table(t) => t
            .rows
            .iter()
            .flat_map(|row| &row.cells)
            .all(|cell| text_faces_match(cell, a, b)),
        Content::Rule | Content::Image { .. } | Content::Space(_) => true,
    }
}

#[cfg(test)]
mod tests;
