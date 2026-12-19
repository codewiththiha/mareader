use super::*;

mod row;
mod text;

/// Clone text for Parley, inserting replacement characters at every in-flow
/// inline box and moving all byte-based metadata to match the resulting string.
fn with_inline_placeholders(text: &Text) -> Text {
    let mut out = text.clone();
    let mut positions: Vec<usize> = text
        .inlines
        .iter()
        .take(MAX_INLINES)
        .map(|inline| inline.at)
        .chain(
            text.spacers
                .iter()
                .take(MAX_SPACERS)
                .filter(|space| space.width > 0.01)
                .map(|space| space.at),
        )
        .collect();
    positions.retain(|&at| at <= text.text.len() && text.text.is_char_boundary(at));
    positions.sort_unstable();

    let shifted = |offset: usize, inclusive: bool| {
        let count = if inclusive {
            positions.partition_point(|&at| at <= offset)
        } else {
            positions.partition_point(|&at| at < offset)
        };
        offset + 3 * count
    };
    let mut shown = String::with_capacity(text.text.len() + positions.len() * 3);
    let mut previous = 0;
    for &at in &positions {
        shown.push_str(&text.text[previous..at]);
        shown.push('\u{fffc}');
        previous = at;
    }
    shown.push_str(&text.text[previous..]);
    out.text = shown;
    for span in &mut out.spans {
        span.range = shifted(span.range.start, true)..shifted(span.range.end, false);
    }
    for link in &mut out.links {
        link.range = shifted(link.range.start, true)..shifted(link.range.end, false);
    }
    for note in &mut out.ruby {
        note.range = shifted(note.range.start, true)..shifted(note.range.end, false);
    }
    for range in &mut out.combine {
        *range = shifted(range.start, true)..shifted(range.end, false);
    }
    for (n, inline) in out.inlines.iter_mut().enumerate() {
        let at = inline.at;
        let rank = text
            .inlines
            .iter()
            .take(n)
            .filter(|prior| prior.at == at)
            .count();
        inline.at = shifted(at, false) + 3 * rank;
    }
    for (n, space) in out.spacers.iter_mut().enumerate() {
        let at = space.at;
        let inline_rank = text
            .inlines
            .iter()
            .take(MAX_INLINES)
            .filter(|i| i.at == at)
            .count();
        let spacer_rank = text
            .spacers
            .iter()
            .take(n)
            .filter(|s| s.width > 0.01 && s.at == at)
            .count();
        space.at = shifted(at, false) + 3 * (inline_rank + spacer_rank);
    }
    out.initial = shifted(out.initial, false);
    out
}

pub(super) fn layout_text(
    fonts: &mut Fonts,
    text: &Text,
    style: Style<'_>,
    (width, beside): (Option<f32>, Option<Beside>),
) -> Para {
    let hyphenated = style.hyphens.map(|lang| hyphen::hyphenate(text, lang));
    let text = hyphenated.as_ref().map_or(text, |h| &h.text);
    // Parley 0.13 uses U+FFFC; remap byte offsets without mutating source.
    let text = with_inline_placeholders(text);
    let text = &text;
    let Fonts { fonts, layout } = fonts;
    let ink = Ink {
        tone: style.tone,
        code: false,
        colour: None,
        shadow: None,
        hidden: false,
    };
    let (shown, small) = cased(text);
    let mut b = layout.ranged_builder(fonts, &shown, 1.0, false);
    b.set_base_direction(match style.dir {
        Dir::Auto => BaseDirection::Auto,
        Dir::Ltr => BaseDirection::Ltr,
        Dir::Rtl => BaseDirection::Rtl,
    });
    b.push_default(StyleProperty::FontFamily(FontFamily::List(Cow::Borrowed(
        style.faces,
    ))));
    b.push_default(StyleProperty::FontSize(style.size));
    b.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
        style.line_height,
    )));
    b.push_default(StyleProperty::FontWeight(FontWeight::new(style.weight)));
    b.push_default(StyleProperty::Brush(ink));
    if style.letter != 0.0 {
        b.push_default(StyleProperty::LetterSpacing(style.letter));
    }
    if style.word != 0.0 {
        b.push_default(StyleProperty::WordSpacing(style.word));
    }
    if style.pre {
        b.push_default(StyleProperty::OverflowWrap(OverflowWrap::Anywhere));
    }
    for note in &text.ruby {
        // Room above the base for its note.
        let tall = LineHeight::FontSizeRelative(style.line_height + RUBY_ROOM);
        b.push(StyleProperty::LineHeight(tall), note.range.clone());
    }
    text::spans(&mut b, text, style, ink);
    text::small_caps(&mut b, small, style, text);
    let (upright, combine) = match style.turned {
        true => (
            upright_runs(&shown, style.orient),
            (text.combine.iter())
                .map(|r| clip(&shown, r.clone()))
                .filter(|r| !r.is_empty())
                .collect(),
        ),
        false => (Vec::new(), Vec::new()),
    };
    if style.turned {
        turned_features(&mut b, text, (&upright, &combine));
    }
    text::inlines(&mut b, text, style, &shown);
    text::finish(
        b,
        &shown,
        text,
        style,
        hyphenated.as_ref(),
        (width, beside),
        (upright, combine),
    )
}
impl Cursor {
    pub(super) fn break_page(&mut self) {
        self.settle();
        if !self.page.is_empty() {
            // A box running on is cut here and goes on overleaf.
            for open in self.open.iter_mut().rev() {
                if let Some(deco) = open.deco(self.y, false) {
                    let at = open.deco_at.min(self.deco.len());
                    self.deco.insert(at, deco);
                }
                (open.top, open.continued, open.centre, open.deco_at) = (0.0, true, None, 0);
            }
            self.pages.push(std::mem::take(&mut self.page));
            self.decos.push(std::mem::take(&mut self.deco));
        }
        (self.y, self.float_bottom, self.float_depth) = (0.0, 0.0, 0);
    }

    /// Ends cells spanning down early: what follows starts below them.
    pub(super) fn settle(&mut self) {
        for h in std::mem::take(&mut self.hangs) {
            self.y = self.y.max(h.bottom);
        }
    }

    /// A row of `grid` ended: the cells it ends sit across their rows.
    pub(super) fn row_done(&mut self, grid: usize) {
        let mut y = self.y;
        for mut h in std::mem::take(&mut self.hangs) {
            h.rows = h.rows.saturating_sub(1);
            if h.grid == grid && h.rows > 0 {
                self.hangs.push(h);
                continue;
            }
            // Taller than its rows: the last of them grows.
            let room = self.y - h.bottom;
            y = y.max(h.bottom);
            let shift = match h.valign {
                _ if room <= 0.0 => continue,
                VAlign::Top => continue,
                VAlign::Middle => room / 2.0,
                VAlign::Bottom => room,
            };
            for i in &h.pieces {
                if let Some(p) = self.page.get_mut(*i) {
                    p.dy += shift;
                }
            }
            for d in self.deco.get_mut(h.decos).unwrap_or_default() {
                d.rect[1] += shift;
            }
        }
        self.y = y;
    }

    /// Places `units` of block `block` at the cursor.
    pub(super) fn place(&mut self, block: &Set, index: usize, units: Range<usize>) {
        let (Some(&(top, _)), Some(&(_, bottom))) = (
            block.units.get(units.start),
            units.end.checked_sub(1).and_then(|u| block.units.get(u)),
        ) else {
            return;
        };
        let off = block.rel_offset();
        self.page.push(Piece {
            block: index,
            units,
            dx: off[0],
            dy: self.y - top + off[1],
        });
        self.y += bottom - top;
    }

    /// How many of the open boxes `boxes` is still in.
    pub(super) fn common(&self, boxes: &[Placed]) -> usize {
        let same = |(o, b): &(&OpenBox, &Placed)| o.placed.key == b.key;
        self.open.iter().zip(boxes).take_while(same).count()
    }

    /// Closes the open boxes after the first `keep`, below what is placed.
    pub(super) fn close(&mut self, keep: usize) {
        while self.open.len() > keep {
            let Some(open) = self.open.pop() else {
                break;
            };
            if self.open.len() < self.float_depth {
                let visual = open.placed.height.is_some()
                    || open.placed.fill.is_some()
                    || open.placed.fill_rgba.is_some()
                    || open.placed.edges.iter().any(|e| e.draws());
                if visual && self.float_bottom > self.y {
                    self.y = self.float_bottom;
                    self.float_bottom = 0.0;
                }
                self.float_depth = self.open.len();
            }
            let mut bottom = self.y + open.placed.bottom;
            if let (Some((pieces, decos)), Some(share)) = (open.centre, open.placed.centre) {
                // Its content sits mid-way down the height it fills.
                let fill = (share * self.height).min(self.height - open.top);
                let shift = ((fill - (bottom - open.top)) / 2.0).max(0.0);
                for piece in self.page.iter_mut().skip(pieces) {
                    piece.dy += shift;
                }
                for deco in self.deco.iter_mut().skip(decos) {
                    deco.rect[1] += shift;
                }
                self.y += shift;
                bottom += 2.0 * shift;
            }
            if let Some(least) = open.placed.height.filter(|_| !open.continued) {
                // A set height holds the box open below short content.
                let floor = open.top + open.placed.inside_top + least;
                self.y = self.y.max(floor.min(self.height));
                bottom = bottom.max(self.y + open.placed.bottom);
            }
            if let Some(deco) = open.deco(bottom, true) {
                let at = open.deco_at.min(self.deco.len());
                self.deco.insert(at, deco);
            }
        }
    }

    /// Opens what `boxes` holds past the open ones; a block goes in next.
    pub(super) fn open(&mut self, boxes: &[Placed]) {
        let fresh = boxes.get(self.open.len()..).unwrap_or_default();
        // A box opening atop a page keeps its border on the page.
        let need = fresh.iter().map(|b| b.top - self.y).fold(0.0, f32::max);
        self.y += need;
        let empty = self.page.is_empty() && self.height.is_finite();
        for b in fresh {
            let centre =
                (empty && b.centre.is_some()).then_some((self.page.len(), self.deco.len()));
            self.open.push(OpenBox {
                placed: b.clone(),
                top: self.y - b.top,
                continued: false,
                centre,
                deco_at: self.deco.len(),
            });
        }
    }
}
/// Places grid row `row` whole, cells side by side; false if too tall.
pub(super) fn place_row(
    c: &mut Cursor,
    blocks: &[Set],
    row: Range<usize>,
    (height, typo): (f32, &Typography),
) -> bool {
    let Some((first, cell)) = blocks.get(row.start).and_then(|b| Some((b, b.cell()?))) else {
        return false;
    };
    let members = blocks.get(row.clone()).unwrap_or_default();
    let Some(measure) = row::measure(members, typo, height, cell) else {
        return false;
    };
    let need = measure.need;
    if c.hangs.iter().any(|h| h.grid != cell.grid) {
        c.settle();
    }
    let outer = first.boxes.get(..cell.depth).unwrap_or(&first.boxes);
    c.close(c.common(outer));
    if first.break_before {
        c.break_page();
    }
    if first.clear {
        c.y = c.y.max(c.float_bottom);
    }
    if !c.page.is_empty() {
        c.y += cell.before.max(0.0);
        if c.y + need > height {
            c.break_page();
        }
    }
    c.open(outer);
    row::place(c, row, members, cell, measure);
    true
}

/// Places a float; pairs a spanning float with an adjacent disjoint sibling.
pub(super) fn place_float_group(
    c: &mut Cursor,
    blocks: &[Set],
    first: Range<usize>,
    room: (f32, &Typography),
) -> usize {
    c.settle();
    let head = blocks.get(first.start);
    let f1 = head.and_then(|b| b.float());
    let depth = f1.map_or(0, |f| f.depth);
    let outer_keys: Vec<usize> = head
        .map(|b| b.boxes.get(..depth).unwrap_or(&b.boxes))
        .map(|outer| {
            c.close(c.common(outer));
            outer.iter().map(|p| p.key).collect()
        })
        .unwrap_or_default();
    let (pages, top) = (c.pages.len(), c.y);
    let lead = if c.page.is_empty() {
        0.0
    } else {
        head.map_or(0.0, |b| gap(b, room.1))
    };
    let own = head.and_then(|b| b.boxes.get(depth)).map_or(0.0, |p| p.top);
    let visual_top = (top + lead - own).max(top);
    for k in first.clone() {
        place_block(c, blocks, k, room);
    }
    c.close(depth.min(c.open.len()));
    if c.pages.len() > pages
        && let Some(f1) = f1
        && let Some(end2) = paired_float(blocks, first.end, f1)
    {
        merge_sibling_float(
            c,
            blocks,
            first.end..end2,
            (pages, visual_top, depth),
            &outer_keys,
            room,
        );
        return end2;
    }
    c.float_bottom = c.float_bottom.max(c.y);
    c.float_depth = depth;
    if c.pages.len() == pages {
        let next_gap = blocks.get(first.end).map_or(0.0, |b| gap(b, room.1));
        c.y = (visual_top - next_gap).max(top);
    } else if c.page.first().is_some_and(|p| p.block == first.start) {
        // The whole float went overleaf: text starts beside it there.
        c.y = 0.0;
    }
    first.end
}

fn paired_float(blocks: &[Set], start: usize, f1: FloatAt) -> Option<usize> {
    let b = blocks.get(start)?;
    if b.cell().is_some() || b.clear {
        return None;
    }
    let f2 = b.float()?;
    let disjoint = f1.x + f1.width <= f2.x + 1.0 || f2.x + f2.width <= f1.x + 1.0;
    if f2.key == f1.key || f2.depth != f1.depth || !disjoint {
        return None;
    }
    let end = (start..blocks.len())
        .find(|&j| blocks.get(j).and_then(|x| x.float()).map(|f| f.key) != Some(f2.key))
        .unwrap_or(blocks.len())
        .max(start + 1);
    Some(end)
}

fn merge_sibling_float(
    c: &mut Cursor,
    blocks: &[Set],
    second: Range<usize>,
    (start_page, start_y, depth): (usize, f32, usize),
    outer_keys: &[usize],
    room: (f32, &Typography),
) {
    let mut sub = Cursor {
        height: room.0,
        y: start_y,
        ..Cursor::default()
    };
    for k in second {
        place_block(&mut sub, blocks, k, room);
    }
    sub.close(depth.min(sub.open.len()));
    let last_y = sub.y;
    let mut slices: Vec<_> = sub.pages.into_iter().zip(sub.decos).collect();
    if !sub.page.is_empty() || !sub.deco.is_empty() {
        slices.push((sub.page, sub.deco));
    }
    let total = slices.len();
    for (offset, (pieces, decos)) in slices.into_iter().enumerate() {
        let decos = decos
            .into_iter()
            .filter(|d| !outer_keys.contains(&d.box_key));
        let target = start_page + offset;
        if let (Some(p), Some(d)) = (c.pages.get_mut(target), c.decos.get_mut(target)) {
            p.extend(pieces);
            d.extend(decos);
        } else {
            while target > c.pages.len() {
                c.break_page();
            }
            c.page.extend(pieces);
            c.deco.extend(decos);
            if offset + 1 == total {
                c.y = c.y.max(last_y);
            }
        }
    }
    c.float_bottom = c.float_bottom.max(c.y);
    c.float_depth = depth;
}

/// A book's box open on the page being filled.
pub(super) struct OpenBox {
    pub(super) placed: Placed,
    pub(super) top: f32,
    /// Begun on an earlier page: no top border here.
    pub(super) continued: bool,
    /// Centring, begun on a fresh page: the pieces and borders before it.
    pub(super) centre: Option<(usize, usize)>,
    /// Index in `Cursor::deco` where this box paints (behind descendants).
    pub(super) deco_at: usize,
}

impl OpenBox {
    /// Its borders down to `bottom`; open there unless `closed`.
    pub(super) fn deco(&self, bottom: f32, closed: bool) -> Option<Deco> {
        let (mut border, mut edges) = (self.placed.border, self.placed.edges);
        if self.continued {
            (border[0], edges[0]) = (0.0, Edge::None);
        }
        if !closed {
            (border[2], edges[2]) = (0.0, Edge::None);
        }
        let edged = border
            .iter()
            .zip(&edges)
            .any(|(w, e)| *w > 0.0 && e.draws());
        let p = &self.placed;
        let finished = p.finish.as_ref().is_some_and(|f| f.shows());
        let drawn = edged
            || p.fill.is_some()
            || p.fill_rgba.is_some()
            || p.backdrop.is_some()
            || finished
            || p.interaction.is_some();
        let rect = [p.x, self.top, p.width, bottom - self.top];
        drawn.then(|| Deco {
            rect: rect.map(|v| if v.is_finite() { v } else { 0.0 }),
            border,
            edges,
            colours: p.colours,
            fill: p.fill,
            fill_rgba: p.fill_rgba,
            backdrop: p.backdrop.clone(),
            em: p.em,
            radius: p.radius,
            finish: p.finish.clone(),
            continued: [self.continued, !closed],
            box_key: p.key,
            clip: p.clip,
            transform: p.transform,
            interaction: p.interaction.clone(),
            z: 0,
        })
    }
}

/// Box `b` in the room at `x`, `width` across: margins, width, centring.
pub(super) fn place(b: &Arc<Boxed>, (x, width): (f32, f32), em: f32) -> Placed {
    let inside = (b.border[1] + b.border[3] + b.padding[1] + b.padding[3]) * em;
    let v_inside = (b.border[0] + b.border[2] + b.padding[0] + b.padding[2]) * em;
    let side = |m: Option<Length>| m.map(|l| resolve(l, width, em));
    let (left, right) = (side(b.margin[0]), side(b.margin[1]));
    let allow_overflow = left.is_some_and(|l| l < 0.0) || right.is_some_and(|r| r < 0.0);
    let content = match b.width {
        Some(l) => {
            let raw = resolve(l, width, em);
            let inner = if b.border_box {
                (raw - inside).max(0.0)
            } else {
                raw
            };
            if allow_overflow {
                inner
            } else {
                inner.min((width - inside).max(0.0))
            }
        }
        None => width - left.unwrap_or(0.0) - right.unwrap_or(0.0) - inside,
    };
    let outer = content.max(0.0) + inside;
    let left = match (left, right, b.width) {
        (l, _, None) => l.unwrap_or(0.0),
        (None, None, Some(_)) => ((width - outer) / 2.0).max(0.0),
        (None, Some(r), Some(_)) => (width - outer - r).max(0.0),
        (Some(l), _, Some(_)) => l,
    };
    let height = b.height.map(|h| {
        let px = h * em;
        if b.border_box {
            (px - v_inside).max(0.0)
        } else {
            px
        }
    });
    Placed {
        key: Arc::as_ptr(b) as usize,
        x: x + left,
        width: outer,
        border: b.border.map(|w| w * em),
        padding: b.padding.map(|w| w * em),
        edges: b.edges,
        colours: b.colours,
        top: b.top * em,
        bottom: b.bottom * em,
        centre: b.centre,
        inside_top: (b.border[0] + b.padding[0]) * em,
        height,
        fill: b.fill,
        fill_rgba: b.fill_rgba,
        backdrop: b.backdrop.clone(),
        em,
        radius: b.radius.map_or(0.0, |r| resolve(r, outer, em).max(0.0)),
        finish: b.finish.clone(),
        whole: b.whole,
        clip: b.clip,
        multicol: b.multicol.clone(),
        transform: b.transform,
        interaction: b.interaction.clone(),
    }
}
