//! Words above the reader's level, shaded on the pages on screen;
//! see `docs/study.md` section Vocabulary.

use std::collections::HashSet;
use std::ops::Range;

use egui::{CursorIcon, Id, Pos2, Rect, Ui};
use mareader_pdf::TextLayer;
use mareader_settings::Reserved;

use crate::selection::Pages;
use crate::study::marks::Under;

use mareader_engine::vocab::ShadingSource;

/// How long the pointer rests on a word before it is looked up.
const DWELL: f64 = 0.16;
/// How much stronger the word under the pointer is drawn.
const HOVER_LIFT: f32 = 0.2;

/// The page's colour for CEFR band 1 (A1) through 6 (C2).
pub fn level_color(band: u8) -> mareader_appearance::Rgb {
    use mareader_appearance::Rgb;
    match band {
        1 => Rgb(0x5b, 0x8f, 0x3a),
        2 => Rgb(0x7c, 0x9a, 0x2e),
        3 => Rgb(0xc2, 0x8a, 0x12),
        4 => Rgb(0xd0, 0x6a, 0x1c),
        5 => Rgb(0xc2, 0x41, 0x2d),
        _ => Rgb(0x9b, 0x2c, 0x5a),
    }
}

/// Parses a CEFR label ("A1".."C2") into its band 1..=6.
pub fn cefr_band(label: &str) -> Option<u8> {
    match label {
        "A1" => Some(1),
        "A2" => Some(2),
        "B1" => Some(3),
        "B2" => Some(4),
        "C1" => Some(5),
        "C2" => Some(6),
        _ => None,
    }
}

/// How shading looks and acts in a pane, from the settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Look {
    /// The reader's band; words above it are shaded.
    pub level: u8,
    /// A click on a shaded word explains it.
    pub click: bool,
    /// Resting on a shaded word looks it up.
    pub hover: bool,
    pub ink: Reserved,
    pub opacity: f32,
}

/// A shaded word on screen.
#[derive(Clone, Debug, PartialEq)]
pub struct Shaded {
    pub page: usize,
    /// Its characters in the page's text layer.
    pub chars: Range<usize>,
    /// The word's highest known CEFR band.
    pub band: u8,
    bounds: Rect,
    /// Its line boxes in [`Shading`]'s list.
    rects: Range<usize>,
}

impl Shaded {
    pub fn bounds(&self) -> Rect {
        self.bounds
    }
}

/// A word recalled in study mode, by its page and first character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Settled {
    pub page: usize,
    pub start: usize,
}

/// What study mode keeps unshaded in a pane, and why.
///
/// A word goes unshaded when this run recalled it here, or when every heart of
/// it is spent in the book. One with a recall under way keeps its shade.
#[derive(Debug, Default)]
pub struct Skips {
    /// Spots this run has recalled, which have had their turn on this page.
    settled: Vec<Settled>,
    /// Words with no hearts left, normalized, by lemma.
    spent_out: HashSet<String>,
    /// Spots whose recall is open or waiting without its field.
    live: Vec<Settled>,
}

impl Skips {
    /// The skips of a pane: what it recalled this run, what it spent out, and
    /// what still has a recall under way.
    pub fn new(settled: Vec<Settled>, spent_out: HashSet<String>, live: Vec<Settled>) -> Self {
        Self {
            settled,
            spent_out,
            live,
        }
    }

    /// Whether the word at `chars` of `page`, as `layer` prints it, is shaded
    /// no more.
    pub fn hides(&self, layer: &TextLayer, page: usize, chars: &Range<usize>) -> bool {
        let at = |w: &Settled| w.page == page && w.start == chars.start;
        if self.live.iter().any(at) {
            return false;
        }
        self.settled.iter().any(at) || self.spent_out_at(layer, chars)
    }

    /// Whether every heart of this word is spent in the book it is read in.
    fn spent_out_at(&self, layer: &TextLayer, chars: &Range<usize>) -> bool {
        if self.spent_out.is_empty() {
            return false;
        }
        let Some(text) = layer.text.chars().get(chars.clone()) else {
            return false;
        };
        let word: String = text.iter().map(|c| c.ch).collect();
        self.spent_out.contains(&mareader_cefr::normalize(&word))
    }
}

/// The shaded words on screen, their line boxes in one list.
#[derive(Debug, Default)]
pub struct Shading {
    words: Vec<Shaded>,
    rects: Vec<Rect>,
}

impl Shading {
    /// Word `w`'s line boxes.
    pub fn rects_of(&self, w: &Shaded) -> &[Rect] {
        self.rects.get(w.rects.clone()).unwrap_or_default()
    }

    #[cfg(test)]
    pub(crate) fn push_for_test(&mut self, page: usize, chars: Range<usize>, boxes: &[Rect]) {
        let start = self.rects.len();
        self.rects.extend_from_slice(boxes);
        if let Some(bounds) = boxes.iter().copied().reduce(|a, b| a.union(b)) {
            self.words.push(Shaded {
                page,
                chars,
                band: 3,
                bounds,
                rects: start..self.rects.len(),
            });
        }
    }
}

impl std::ops::Deref for Shading {
    type Target = [Shaded];
    fn deref(&self) -> &[Shaded] {
        &self.words
    }
}

/// The shaded words on the pages on screen, skipping what `skips` hides.
pub fn place(
    vocab: &mut dyn ShadingSource,
    look: &Look,
    pages: &Pages<'_>,
    skips: &Skips,
) -> Shading {
    let mut out = Shading::default();
    for sheet in pages.sheets.iter().filter(|s| s.shown.is_positive()) {
        let Some(layer) = pages.texts.get(pages.doc, sheet.page) else {
            continue;
        };
        let words = vocab.page(pages.doc, sheet.page, &layer, look.level);
        for (chars, boxes, band) in &words.words {
            if skips.hides(&layer, sheet.page, chars) {
                continue;
            }
            let start = out.rects.len();
            let boxes = words.boxes.get(boxes.clone()).unwrap_or_default();
            let on_screen = boxes
                .iter()
                .map(|b| sheet.to_screen(*b).intersect(sheet.shown));
            out.rects.extend(on_screen.filter(|r| r.is_positive()));
            let rects = out.rects.get(start..).unwrap_or_default();
            if let Some(bounds) = rects.iter().copied().reduce(|a, b| a.union(b)) {
                out.words.push(Shaded {
                    page: sheet.page,
                    chars: chars.clone(),
                    band: *band,
                    bounds,
                    rects: start..out.rects.len(),
                });
            }
        }
    }
    out
}

/// Each shaded word in the reserved look, wiped or drawn back as it goes.
pub fn add(
    shaded: &Shading,
    look: &Look,
    hovered: Option<usize>,
    focus: &crate::focus_ring::PaneFocus,
    under: &mut Under,
) {
    for (i, word) in shaded.iter().enumerate() {
        let (alpha, progress) = focus.vocab_mod(word.page, word.chars.start);
        let tracked = focus.is_vocab_tracked(word.page, word.chars.start);
        let lift = if hovered == Some(i) && !tracked {
            HOVER_LIFT
        } else {
            0.0
        };
        let eff_opacity = (look.opacity + lift) * alpha;
        if eff_opacity <= 0.002 || progress <= 0.002 {
            continue;
        }
        let rects = shaded.rects_of(word);
        for visible in focus.slice_vocab(word.page, word.chars.start, rects, progress) {
            under.add(visible, look.ink.pen, look.ink.color, eff_opacity);
        }
    }
}

/// The shaded word under `p`.
pub fn hit(shaded: &Shading, p: Pos2) -> Option<usize> {
    let on = |w: &Shaded| shaded.rects_of(w).iter().any(|r| r.contains(p));
    shaded.iter().position(on)
}

/// The shaded word the pointer rests on, if it is free to rest.
pub fn hovered(ui: &Ui, shaded: &Shading) -> Option<usize> {
    let (pos, down) = ui.input(|i| (i.pointer.hover_pos(), i.pointer.any_down()));
    let pos = pos.filter(|_| !down && ui.rect_contains_pointer(ui.clip_rect()))?;
    hit(shaded, pos)
}

/// What a rest is on, when it began and whether it was told.
type Rest = Option<((usize, usize), f64, bool)>;

/// The word the pointer has rested on long enough, once per rest.
pub fn dwell(
    ui: &Ui,
    id: Id,
    shaded: &[Shaded],
    hovered: Option<usize>,
    look: &Look,
) -> Option<usize> {
    if hovered.is_some() && look.click {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let now = ui.input(|i| i.time);
    let on = hovered.and_then(|i| Some((i, shaded.get(i)?)));
    let key = on.map(|(_, w)| (w.page, w.chars.start));
    let rest: Rest = ui.data(|d| d.get_temp(id)).flatten();
    let (since, told) = match rest {
        Some((k, since, told)) if Some(k) == key => (since, told),
        _ => (now, false),
    };
    let (Some(key), Some((index, _)), true) = (key, on, look.hover) else {
        ui.data_mut(|d| d.insert_temp::<Rest>(id, None));
        return None;
    };
    let ready = !told && now - since >= DWELL;
    ui.data_mut(|d| d.insert_temp::<Rest>(id, Some((key, since, told || ready))));
    if !told && !ready {
        ui.ctx()
            .request_repaint_after_secs((DWELL - (now - since)) as f32);
    }
    ready.then_some(index)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use mareader_pdf::{Bounds, PageText, TextLayer};

    use super::*;

    fn layer(words: &str) -> TextLayer {
        let box_ = Bounds {
            x0: 0.0,
            y0: 0.0,
            x1: 10.0,
            y1: 20.0,
        };
        let chars = words.chars().map(|ch| (ch, box_));
        let text = PageText::from_lines([(false, chars.collect())]);
        TextLayer {
            text,
            ..TextLayer::default()
        }
    }

    #[test]
    fn a_word_with_every_heart_spent_is_not_shaded() {
        let page = layer("a quick fox");
        let spent_out: HashSet<String> = ["quick".to_owned()].into();
        let skips = Skips::new(Vec::new(), spent_out, Vec::new());
        assert!(skips.hides(&page, 0, &(2..7)), "quick is out");
        assert!(!skips.hides(&page, 0, &(8..11)), "the fox still shades");
        let none = Skips::default();
        assert!(!none.hides(&page, 0, &(2..7)), "nothing spent, no skips");
    }

    #[test]
    fn a_word_with_a_recall_under_way_keeps_its_shade() {
        let page = layer("a quick fox");
        let spent_out: HashSet<String> = ["quick".to_owned()].into();
        let live = vec![Settled { page: 0, start: 2 }];
        let skips = Skips::new(Vec::new(), spent_out, live);
        assert!(!skips.hides(&page, 0, &(2..7)), "its ring needs a word");
        assert!(!skips.hides(&page, 0, &(8..11)), "the fox is not skipped");
    }

    #[test]
    fn a_word_recalled_here_is_shaded_no_more_on_that_page_only() {
        let page = layer("a quick fox");
        let settled = vec![Settled { page: 0, start: 2 }];
        let skips = Skips::new(settled, HashSet::default(), Vec::new());
        assert!(skips.hides(&page, 0, &(2..7)), "its turn is over here");
        assert!(!skips.hides(&page, 1, &(2..7)), "but not on page 1");
        assert!(!skips.hides(&page, 0, &(8..11)), "nor for the fox");
    }
}
