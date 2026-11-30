//! The characters on a page and where they sit, for selecting and copying.

use std::ops::Range;

use hayro::hayro_interpret::font::{Glyph, GlyphRun};
use hayro::hayro_interpret::hayro_cmap::BfString;
use hayro::hayro_interpret::{
    BlendMode, ClipPath, Device, DrawMode, DrawProps, Image, ImageDrawProps, SoftMask,
};
use hayro::kurbo::{Affine, BezPath, Point};

use crate::links::Link;

/// Glyph boxes span the em: a fifth below the baseline, the rest above.
const DESCENT: f64 = -200.0;
const ASCENT: f64 = 800.0;
/// The width assumed for a glyph whose font gives none, in em thousandths.
const FALLBACK_ADVANCE: f64 = 500.0;
/// Characters kept per page; past it a page is not text but noise.
pub const MAX_CHARS: usize = 200_000;
/// A page's figures past this many are not listed.
const MAX_FIGURES: usize = 64;
/// Smaller images are rules or icons, not figures, in points.
const MIN_FIGURE: f32 = 24.0;

/// An upright box in page points, origin top left, y down.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Bounds {
    pub x0: f32,
    pub y0: f32,
    pub x1: f32,
    pub y1: f32,
}

impl Bounds {
    pub(crate) fn around(points: impl IntoIterator<Item = Point>) -> Option<Self> {
        let mut out: Option<Self> = None;
        for p in points {
            let (x, y) = (p.x as f32, p.y as f32);
            if !(x.is_finite() && y.is_finite()) {
                return None;
            }
            let b = Self {
                x0: x,
                y0: y,
                x1: x,
                y1: y,
            };
            out = Some(out.map_or(b, |o| o.union(b)));
        }
        out
    }

    pub fn union(self, o: Self) -> Self {
        Self {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    pub fn contains(self, x: f32, y: f32) -> bool {
        (self.x0..=self.x1).contains(&x) && (self.y0..=self.y1).contains(&y)
    }

    pub fn height(self) -> f32 {
        self.y1 - self.y0
    }

    fn centre_x(self) -> f32 {
        (self.x0 + self.x1) / 2.0
    }

    fn centre_y(self) -> f32 {
        (self.y0 + self.y1) / 2.0
    }

    /// How far `v` lies outside `lo..=hi`; zero inside.
    fn gap(v: f32, lo: f32, hi: f32) -> f32 {
        (lo - v).max(v - hi).max(0.0)
    }
}

/// A stretch of a book read aloud may pass over whole.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Passage {
    List,
    Figure,
    Aside,
}

/// A run of a book's characters, and the passages it is in, outer first.
pub type PassageRun = (std::ops::Range<usize>, Vec<(Passage, usize)>);

/// What a page offers besides its pixels: its text and its links.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TextLayer {
    pub text: PageText,
    pub links: Vec<Link>,
    /// A book's: each character's block and byte; a PDF has none.
    pub places: Vec<Option<(u32, u32)>>,
    /// A PDF's images, where they're drawn; a book has none.
    pub figures: Vec<Bounds>,
    /// A book's table cells: runs of characters, and each table's block.
    pub tables: Vec<(std::ops::Range<usize>, u32)>,
    /// A book's lists, figures and asides, each with which one it is.
    pub passages: Vec<PassageRun>,
}

impl TextLayer {
    pub fn bytes(&self) -> usize {
        let places = self.places.len() * size_of::<Option<(u32, u32)>>();
        let figures = self.figures.len() * size_of::<Bounds>();
        let figures = figures + self.tables.len() * size_of::<(std::ops::Range<usize>, u32)>();
        let each = |(_, p): &PassageRun| size_of::<PassageRun>() + size_of_val(p.as_slice());
        let figures = figures + self.passages.iter().map(each).sum::<usize>();
        self.text.bytes() + self.links.len() * size_of::<Link>() + places + figures
    }

    /// Character `i`'s block and byte in a book's text.
    pub fn place(&self, i: usize) -> Option<(usize, usize)> {
        let (block, byte) = self.places.get(i).copied().flatten()?;
        Some((block as usize, byte as usize))
    }

    /// The table block character `i` is a cell of, in a book.
    pub fn table(&self, i: usize) -> Option<usize> {
        let (_, block) = self.tables.iter().find(|(run, _)| run.contains(&i))?;
        Some(*block as usize)
    }

    /// The lists, figures and asides character `i` is in, outer first.
    pub fn passages(&self, i: usize) -> &[(Passage, usize)] {
        let run = self.passages.iter().find(|(run, _)| run.contains(&i));
        run.map_or(&[], |(_, p)| p.as_slice())
    }

    /// The last link listed under a point: later ones are drawn on top.
    pub fn link_at(&self, x: f32, y: f32) -> Option<&Link> {
        self.links.iter().rev().find(|l| l.bounds.contains(x, y))
    }
}

/// One character, its box, its line, and whether a gap precedes it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextChar {
    pub ch: char,
    pub bounds: Bounds,
    pub line: u32,
    /// The page shows a space here without drawing one.
    pub space_before: bool,
}

/// A box grown by the point of slack a pointer gets.
fn slack(b: Bounds) -> Bounds {
    Bounds {
        x0: b.x0 - 1.0,
        y0: b.y0 - 1.0,
        x1: b.x1 + 1.0,
        y1: b.y1 + 1.0,
    }
}

/// A run of characters on one baseline.
#[derive(Debug, Clone, PartialEq)]
struct Line {
    chars: Range<usize>,
    bounds: Bounds,
    /// It goes on from the line before: a copy joins them unbroken.
    wraps: bool,
    /// Wrapped where the page drew no space, though words part there.
    spaced: bool,
}

/// A page's characters in content order, grouped into lines.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PageText {
    chars: Vec<TextChar>,
    lines: Vec<Line>,
    /// Lines run down the page, the first at the right.
    vertical: bool,
}

impl PageText {
    pub fn chars(&self) -> &[TextChar] {
        &self.chars
    }

    pub fn len(&self) -> usize {
        self.chars.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chars.is_empty()
    }

    /// Roughly what the page's text holds in memory.
    pub fn bytes(&self) -> usize {
        self.chars.len() * size_of::<TextChar>() + self.lines.len() * size_of::<Line>()
    }

    /// The character drawn at a point, a little slack included.
    pub fn char_at(&self, x: f32, y: f32) -> Option<usize> {
        self.chars
            .iter()
            .position(|c| slack(c.bounds).contains(x, y))
    }

    /// Whether a point is on a line of text, gaps between words included.
    pub fn on_line(&self, x: f32, y: f32) -> bool {
        self.lines.iter().any(|l| slack(l.bounds).contains(x, y))
    }

    /// Its lines run down the page, read from the right.
    pub fn set_vertical(&mut self) {
        self.vertical = true;
    }

    /// The caret nearest a point, from 0 to `len`, as a drag ends there.
    pub fn caret_at(&self, x: f32, y: f32) -> usize {
        if self.vertical {
            return self.caret_down(x, y);
        }
        let top = self
            .lines
            .iter()
            .map(|l| l.bounds.y0)
            .fold(f32::MAX, f32::min);
        let bottom = self
            .lines
            .iter()
            .map(|l| l.bounds.y1)
            .fold(f32::MIN, f32::max);
        if self.lines.is_empty() || y < top {
            return 0;
        }
        if y > bottom {
            return self.len();
        }
        let line = self.nearest_line(x, y);
        let Some(line) = self.lines.get(line) else {
            return 0;
        };
        let chars = self.chars.get(line.chars.clone()).unwrap_or_default();
        let after = chars.iter().position(|c| x < c.bounds.centre_x());
        line.chars.start + after.unwrap_or(chars.len())
    }

    /// [`Self::caret_at`] for vertical lines: right of all is the start.
    fn caret_down(&self, x: f32, y: f32) -> usize {
        let right = self
            .lines
            .iter()
            .map(|l| l.bounds.x1)
            .fold(f32::MIN, f32::max);
        let left = self
            .lines
            .iter()
            .map(|l| l.bounds.x0)
            .fold(f32::MAX, f32::min);
        if self.lines.is_empty() || x > right {
            return 0;
        }
        if x < left {
            return self.len();
        }
        let score = |l: &Line| {
            let b = l.bounds;
            (Bounds::gap(x, b.x0, b.x1), Bounds::gap(y, b.y0, b.y1))
        };
        let mut best = (0, (f32::MAX, f32::MAX));
        for (i, l) in self.lines.iter().enumerate() {
            let s = score(l);
            if s.0 < best.1.0 || (s.0 == best.1.0 && s.1 < best.1.1) {
                best = (i, s);
            }
        }
        let Some(line) = self.lines.get(best.0) else {
            return 0;
        };
        let chars = self.chars.get(line.chars.clone()).unwrap_or_default();
        let after = chars.iter().position(|c| y < c.bounds.centre_y());
        line.chars.start + after.unwrap_or(chars.len())
    }

    /// Lines containing `y` win, then the closest by height, then by width.
    fn nearest_line(&self, x: f32, y: f32) -> usize {
        let score = |l: &Line| {
            let b = l.bounds;
            let dy = Bounds::gap(y, b.y0, b.y1);
            let dx = Bounds::gap(x, b.x0, b.x1);
            (dy, dx)
        };
        let mut best = (0, (f32::MAX, f32::MAX));
        for (i, l) in self.lines.iter().enumerate() {
            let s = score(l);
            if s.0 < best.1.0 || (s.0 == best.1.0 && s.1 < best.1.1) {
                best = (i, s);
            }
        }
        best.0
    }

    /// The word holding character `at`: a run of one kind on one line.
    pub fn word_at(&self, at: usize) -> Range<usize> {
        let Some(c) = self.chars.get(at) else {
            return at..at;
        };
        let kind = Kind::of(c.ch);
        let same = |i: usize| {
            self.chars
                .get(i)
                .is_some_and(|o| o.line == c.line && Kind::of(o.ch) == kind)
        };
        let mut start = at;
        while start > 0 && same(start - 1) && !self.space_at(start) {
            start -= 1;
        }
        let mut end = at + 1;
        while same(end) && !self.space_at(end) {
            end += 1;
        }
        start..end
    }

    /// The line holding `at` and those it wraps into: a book's paragraph.
    pub fn line_at(&self, at: usize) -> Range<usize> {
        let line = self.chars.get(at).map_or(0, |c| c.line as usize);
        let wraps = |n: usize| self.lines.get(n).is_some_and(|l| l.wraps);
        let mut first = line;
        while first > 0 && wraps(first) {
            first -= 1;
        }
        let mut last = line;
        while wraps(last + 1) {
            last += 1;
        }
        match (self.lines.get(first), self.lines.get(last)) {
            (Some(a), Some(b)) => a.chars.start..b.chars.end,
            _ => at..at,
        }
    }

    /// The page opens mid-paragraph, going on from the page before.
    pub fn continues(&self) -> bool {
        self.lines.first().is_some_and(|l| l.wraps)
    }

    /// Line `line` goes on from the one before, unbroken by a paragraph.
    pub fn wraps(&self, line: u32) -> bool {
        let line = self.lines.get(line as usize);
        line.is_some_and(|l| l.wraps)
    }

    fn space_at(&self, i: usize) -> bool {
        self.chars.get(i).is_some_and(|c| c.space_before)
    }

    /// The text of `range`, gaps as spaces and line ends as newlines.
    pub fn text(&self, range: Range<usize>) -> String {
        let mut out = String::new();
        let mut prev: Option<&TextChar> = None;
        for c in self.chars.get(range).unwrap_or_default() {
            match prev {
                Some(p) if p.line != c.line => {
                    let line = self.lines.get(c.line as usize);
                    let hyphen = matches!(p.ch, '-' | '\u{ad}' | '‐');
                    match line.map_or((false, false), |l| (l.wraps, l.spaced)) {
                        (false, _) => out.push('\n'),
                        (true, true) if !hyphen => out.push(' '),
                        (true, _) => {}
                    }
                }
                Some(_) if c.space_before => out.push(' '),
                _ => {}
            }
            out.push(c.ch);
            prev = Some(c);
        }
        out
    }

    /// Each line's text and box, and whether it goes on from the last.
    pub fn rows(&self) -> impl Iterator<Item = (String, Bounds, bool)> + '_ {
        let row = |l: &Line| (self.text(l.chars.clone()), l.bounds, l.wraps);
        self.lines.iter().map(row)
    }

    /// One box per line touched by `range`, for painting a selection.
    pub fn boxes(&self, range: Range<usize>) -> Vec<Bounds> {
        self.line_boxes(range).collect()
    }

    /// As [`Self::boxes`], one at a time: painting each frame keeps nothing.
    pub fn line_boxes(&self, range: Range<usize>) -> impl Iterator<Item = Bounds> + '_ {
        let mut chars = self.chars.get(range).unwrap_or_default().iter().peekable();
        std::iter::from_fn(move || {
            let first = chars.next()?;
            let mut b = first.bounds;
            while let Some(c) = chars.next_if(|c| c.line == first.line) {
                b = b.union(c.bounds);
            }
            Some(b)
        })
    }

    /// Each line's box, in reading order.
    pub fn line_bounds(&self) -> impl Iterator<Item = Bounds> + '_ {
        self.lines.iter().map(|l| l.bounds)
    }

    /// A page from `(wraps, characters)` lines in reading order.
    pub fn from_lines(lines: impl IntoIterator<Item = (bool, Vec<(char, Bounds)>)>) -> Self {
        let mut out = Self::default();
        for (wraps, line) in lines {
            let room = MAX_CHARS.saturating_sub(out.chars.len());
            let Some(bounds) = line.iter().map(|c| c.1).reduce(Bounds::union) else {
                continue;
            };
            if room == 0 {
                break;
            }
            let index = u32::try_from(out.lines.len()).unwrap_or(u32::MAX);
            let start = out.chars.len();
            out.chars
                .extend(line.into_iter().take(room).map(|(ch, bounds)| TextChar {
                    ch,
                    bounds,
                    line: index,
                    space_before: false,
                }));
            out.lines.push(Line {
                chars: start..out.chars.len(),
                bounds,
                wraps,
                spaced: false,
            });
        }
        out
    }

    /// Groups glyphs into lines and marks the gaps between words.
    #[cfg(test)]
    pub(crate) fn from_glyphs(glyphs: Vec<Placed>) -> Self {
        Self::beside(glyphs, &[])
    }

    /// Lines and word gaps, with the figures text may flow around.
    pub(crate) fn beside(glyphs: Vec<Placed>, figures: &[Bounds]) -> Self {
        let mut chars: Vec<TextChar> = Vec::with_capacity(glyphs.len());
        let mut lines: Vec<Line> = Vec::new();
        let mut prev: Option<Placed> = None;
        // Each line's text size and baseline, to tell wraps from breaks.
        let mut sets: Vec<(f32, f32)> = Vec::new();
        for g in glyphs {
            let (new_line, gap) = match &prev {
                None => (true, false),
                Some(p) => p.follow(&g),
            };
            if new_line {
                lines.push(Line {
                    chars: chars.len()..chars.len(),
                    bounds: g.bounds,
                    wraps: false,
                    spaced: false,
                });
                sets.push((g.size, g.origin.1));
            } else if let Some(set) = sets.last_mut() {
                set.0 = set.0.max(g.size);
            }
            let line = lines.len().saturating_sub(1);
            if let Some(l) = lines.last_mut() {
                l.bounds = l.bounds.union(g.bounds);
                l.chars.end = chars.len() + 1;
            }
            chars.push(TextChar {
                ch: g.ch,
                bounds: g.bounds,
                line: u32::try_from(line).unwrap_or(u32::MAX),
                space_before: gap,
            });
            prev = Some(g);
        }
        let wraps = wrapping(&chars, &lines, &sets, figures);
        for (n, wraps) in wraps.into_iter().enumerate() {
            let before = n.checked_sub(1).and_then(|p| lines.get(p));
            let last = before.and_then(|l| chars.get(l.chars.end.checked_sub(1)?));
            let spaced = last.is_some_and(|c| !spaceless(c.ch) && !c.ch.is_whitespace());
            if let Some(line) = lines.get_mut(n) {
                let first = chars.get(line.chars.start);
                line.wraps = wraps;
                line.spaced = wraps && spaced && first.is_some_and(|c| !spaceless(c.ch));
            }
        }
        Self {
            chars,
            lines,
            vertical: false,
        }
    }
}

/// A line's first word, as written.
fn first_text(text: &[TextChar]) -> String {
    let word = text
        .iter()
        .enumerate()
        .take_while(|(i, c)| !c.ch.is_whitespace() && (*i == 0 || !c.space_before));
    word.map(|(_, c)| c.ch).collect()
}

/// A list mark: a bullet, or a number or letter before `.` or `)`.
fn marker(word: &str) -> bool {
    let bullet = matches!(
        word,
        "•" | "◦" | "▪" | "‣" | "–" | "—" | "-" | "*" | "·" | "●" | "○" | "■"
    );
    let body = word.strip_suffix(['.', ')']).unwrap_or_default();
    let numbered = !body.is_empty() && body.len() <= 3 && body.chars().all(|c| c.is_ascii_digit());
    let lettered = body.chars().count() == 1 && body.chars().all(|c| c.is_ascii_alphabetic());
    bullet || numbered || lettered
}

/// Scripts written without spaces between words.
fn spaceless(c: char) -> bool {
    matches!(c,
        '\u{0E00}'..='\u{0EFF}' // Thai, Lao
        | '\u{1000}'..='\u{109F}' // Myanmar
        | '\u{1780}'..='\u{17FF}' // Khmer
        | '\u{2E80}'..='\u{9FFF}' // CJK, kana
        | '\u{AA60}'..='\u{AA7F}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FF00}'..='\u{FFEF}')
}

/// Lines going on from the last: set alike, close, flush, its word not fitting.
fn wrapping(
    chars: &[TextChar],
    lines: &[Line],
    sets: &[(f32, f32)],
    figures: &[Bounds],
) -> Vec<bool> {
    let alike = |a: f32, b: f32| (a - b).abs() <= 0.15 * a.max(b);
    let get = |n: usize| Some((lines.get(n)?, *sets.get(n)?));
    let text = |l: &Line| chars.get(l.chars.clone()).unwrap_or_default();
    // A wide gap inside a line sets cells apart, as tables do.
    let gapped = |l: &Line, size: f32| {
        text(l)
            .windows(2)
            .any(|w| matches!(w, [a, b] if b.bounds.x0 - a.bounds.x1 > 1.5 * size))
    };
    // The column's right edge: the furthest a running line set alike goes.
    let right = |line: &Line, size: f32| {
        let column = lines.iter().zip(sets).filter(|(l, (s, _))| {
            let near = (l.bounds.x0 - line.bounds.x0).abs() <= 4.0 * size;
            alike(*s, size) && near && !gapped(l, *s)
        });
        let edge = column
            .map(|(l, _)| l.bounds.x1)
            .fold(line.bounds.x1, f32::max);
        // A figure beside the line ends it sooner, less a margin's em.
        let beside = figures.iter().filter(|f| {
            let level = f.y0 < line.bounds.y1 + size && f.y1 > line.bounds.y0 - size;
            level && f.x0 > line.bounds.x0 && f.x0 >= line.bounds.x1 - size
        });
        beside.map(|f| f.x0 - size).fold(edge, f32::min)
    };
    let first_word = |l: &Line| {
        let text = text(l);
        let first = text.first().map_or(0.0, |c| c.bounds.x0);
        let word = text
            .iter()
            .enumerate()
            .take_while(|(i, c)| !c.ch.is_whitespace() && (*i == 0 || !c.space_before));
        word.last().map_or(0.0, |(_, c)| c.bounds.x1 - first)
    };
    let wraps = |n: usize| -> Option<bool> {
        let ((last, (was, base)), (line, (size, below))) = (get(n.checked_sub(1)?)?, get(n)?);
        let em = was.max(size).max(0.1);
        let step = (below - base).abs();
        let close = alike(was, size) && (0.6 * em..=2.0 * em).contains(&step);
        let flush = (line.bounds.x0 - last.bounds.x0) <= 0.6 * em
            && (last.bounds.x0 - line.bounds.x0) <= 4.0 * em;
        let item = marker(&first_text(text(line)));
        if !close || !flush || item || gapped(last, was) || gapped(line, size) {
            return Some(false);
        }
        let hyphen = text(last)
            .iter()
            .rfind(|c| !c.ch.is_whitespace())
            .is_some_and(|c| matches!(c.ch, '-' | '\u{ad}' | '‐'));
        let room = right(last, was) - last.bounds.x1;
        Some(hyphen || first_word(line) + 0.25 * em > room)
    };
    (0..lines.len())
        .map(|n| wraps(n).unwrap_or(false))
        .collect()
}

/// Characters a double click keeps together.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Word,
    Space,
    Mark,
}

impl Kind {
    fn of(c: char) -> Self {
        if c.is_alphanumeric() || c == '_' || c == '\'' || c == '\u{2019}' {
            Self::Word
        } else if c.is_whitespace() {
            Self::Space
        } else {
            Self::Mark
        }
    }
}

/// A character with its box, baseline origin and em size, in page points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placed {
    pub ch: char,
    pub bounds: Bounds,
    pub origin: (f32, f32),
    pub size: f32,
}

impl Placed {
    /// Whether `next` starts a new line, and if a space falls between.
    fn follow(&self, next: &Self) -> (bool, bool) {
        let size = self.size.min(next.size).max(0.1);
        let dy = (next.origin.1 - self.origin.1).abs();
        let back = next.origin.0 < self.bounds.x0 - size;
        if dy > size * 0.5 || back {
            return (true, false);
        }
        let gap = next.origin.0 - self.bounds.x1;
        let blank = self.ch.is_whitespace() || next.ch.is_whitespace();
        (false, gap > size * 0.15 && !blank)
    }
}

/// Collects glyphs as the interpreter draws them; drawing is ignored.
#[derive(Default)]
pub(crate) struct Collector {
    pub glyphs: Vec<Placed>,
    pub figures: Vec<Bounds>,
}

impl Collector {
    fn add(&mut self, transform: Affine, advance: f64, text: BfString) {
        let chars: Vec<char> = match text {
            BfString::Char(c) => vec![c],
            BfString::String(s) => s.chars().collect(),
        };
        let chars: Vec<char> = chars
            .into_iter()
            .flat_map(unligate)
            .filter(|c| !c.is_control())
            .collect();
        let n = chars.len().max(1) as f64;
        let size = (transform * Point::new(0.0, 1000.0)).distance(transform * Point::ORIGIN);
        // A ligature's box is shared evenly by its letters.
        for (i, ch) in chars.into_iter().enumerate() {
            if self.glyphs.len() >= MAX_CHARS {
                return;
            }
            let (a, b) = (advance * i as f64 / n, advance * (i + 1) as f64 / n);
            let corners = [(a, DESCENT), (b, DESCENT), (b, ASCENT), (a, ASCENT)];
            let corners = corners.map(|(x, y)| transform * Point::new(x, y));
            let origin = transform * Point::new(a, 0.0);
            if let Some(bounds) = Bounds::around(corners) {
                self.glyphs.push(Placed {
                    ch,
                    bounds,
                    origin: (origin.x as f32, origin.y as f32),
                    size: size as f32,
                });
            }
        }
    }
}

/// Typeset ligatures as the letters they join, so copies paste plainly.
fn unligate(c: char) -> Vec<char> {
    let letters = match c {
        '\u{FB00}' => "ff",
        '\u{FB01}' => "fi",
        '\u{FB02}' => "fl",
        '\u{FB03}' => "ffi",
        '\u{FB04}' => "ffl",
        '\u{FB05}' | '\u{FB06}' => "st",
        _ => return vec![c],
    };
    letters.chars().collect()
}

impl<'a> Device<'a> for Collector {
    fn draw_path(&mut self, _: &BezPath, _: DrawProps<'a>, _: &DrawMode) {}
    fn push_clip_path(&mut self, _: &ClipPath) {}
    fn push_transparency_group(&mut self, _: f32, _: Option<SoftMask<'a>>, _: BlendMode) {}
    // An image's transform maps its pixel grid onto the page.
    fn draw_image(&mut self, image: Image<'a, '_>, props: ImageDrawProps<'a>) {
        let (w, h) = match &image {
            Image::Raster(r) => (r.width(), r.height()),
            Image::Stencil(s) => (s.width(), s.height()),
        };
        let (w, h) = (f64::from(w), f64::from(h));
        let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
        let corners = corners.map(|(x, y)| props.transform * Point::new(x, y));
        let Some(b) = Bounds::around(corners) else {
            return;
        };
        let big = b.x1 - b.x0 >= MIN_FIGURE && b.y1 - b.y0 >= MIN_FIGURE;
        if big && self.figures.len() < MAX_FIGURES {
            self.figures.push(b);
        }
    }
    fn pop_clip(&mut self) {}
    fn pop_transparency_group(&mut self) {}

    // Invisible text is a scan's OCR layer: selectable, so kept.
    fn draw_glyph_run(&mut self, run: &GlyphRun<'_, 'a>, props: DrawProps<'a>, _: &DrawMode) {
        let glyphs = run.glyphs();
        for (i, g) in glyphs.iter().enumerate() {
            let Some(text) = g.as_unicode() else {
                continue;
            };
            let transform = props.transform * g.transform();
            let advance = match &**g {
                Glyph::Outline(o) => o.advance_width().map(f64::from),
                Glyph::Type3(_) => None,
            };
            // Without a width, the next glyph's start bounds this one.
            let next = glyphs.get(i + 1).map(|n| {
                let at = props.transform * n.transform() * Point::ORIGIN;
                (transform.inverse() * at).x
            });
            let advance = advance
                .filter(|w| w.is_finite() && *w > 0.0)
                .or(next.filter(|w| w.is_finite() && *w > 0.0 && *w < 4000.0))
                .unwrap_or(FALLBACK_ADVANCE);
            self.add(transform, advance, text);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    mod layout;

    pub(super) fn row(text: &str, x: f32, y: f32) -> Vec<Placed> {
        text.chars()
            .enumerate()
            .map(|(i, ch)| {
                let x0 = x + 10.0 * i as f32;
                Placed {
                    ch,
                    bounds: Bounds {
                        x0,
                        y0: y - 10.0,
                        x1: x0 + 10.0,
                        y1: y + 2.0,
                    },
                    origin: (x0, y),
                    size: 12.0,
                }
            })
            .collect()
    }

    pub(super) fn set(lines: &[(bool, &str)]) -> PageText {
        PageText::from_lines(lines.iter().enumerate().map(|(n, (wraps, text))| {
            let y = 20.0 * n as f32;
            let row = row(text, 0.0, y).into_iter().map(|g| (g.ch, g.bounds));
            (*wraps, row.collect())
        }))
    }

    #[test]
    fn set_lines_copy_wrapped_ones_unbroken() {
        let p = set(&[
            (false, "A long para"),
            (true, "graph goes "),
            (true, "on."),
            (false, "Next"),
        ]);
        assert_eq!(p.text(0..p.len()), "A long paragraph goes on.\nNext");
        assert!(!p.continues());
        assert_eq!(p.text(p.word_at(11)), "graph");
        assert_eq!(p.text(p.line_at(13)), "A long paragraph goes on.");
        assert_eq!(p.text(p.line_at(p.len() - 1)), "Next");
        let next = set(&[(true, "going on"), (false, "")]);
        assert!(next.continues());
        assert_eq!(next.len(), 8);
    }
}
