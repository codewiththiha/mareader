use super::*;
use crate::block::{Columns, Flex, Inline, Row};
use crate::picture::tests::png;

mod boxes;
mod floats;
mod layout;
mod pages;
mod tables;
mod text;

fn para(words: usize) -> Block {
    Block::text(Role::Paragraph, &vec!["word"; words].join(" "))
}

fn heading(text: &str) -> Block {
    Block::text(Role::Heading(1), text)
}

fn picture(w: u32, h: u32) -> Arc<Picture> {
    let p = Picture::probe(png(w, h)).map(Arc::new);
    assert!(p.is_ok(), "probe");
    p.unwrap_or_else(|_| Arc::new(Picture::empty()))
}

fn image(w: u32, h: u32, cover: bool) -> Block {
    let picture = picture(w, h);
    Block::new(Content::Image {
        picture,
        cover,
        width: None,
        links: Vec::new(),
    })
}

fn flow(blocks: &[Block]) -> Flow {
    let blocks = Arc::new(blocks.to_vec());
    Flow::new(blocks, &Typography::default(), Fonts::bundled())
}

fn room() -> f32 {
    PAGE_HEIGHT - 2.0 * PAD
}

fn designed(mut block: Block, boxes: &[Arc<Boxed>], cell: Option<Cell>) -> Block {
    let look = Look {
        designed: true,
        ..Look::default()
    };
    block.frame.look = Some(Arc::new(look));
    block.frame.boxes = boxes.iter().cloned().collect();
    block.frame.cell = cell;
    block
}

fn design_em(f: &Flow) -> f32 {
    let em = Typography::default().font_size;
    (f.width / DESIGN_EMS).clamp(em, em * MAX_DESIGN_SCALE)
}

fn floated(block: Block, right: bool) -> Block {
    let mut block = designed(block, &[], None);
    block.frame.float = Some(Arc::new(Floated { right, depth: 0 }));
    block
}

fn first_glyph(f: &Flow, block: usize) -> f32 {
    let Laid::Text { para, .. } = &*f.laid(block) else {
        return -1.0;
    };
    let line = para.layout.lines().next();
    let runs = line.into_iter().flat_map(|l| l.items());
    let mut offsets = runs.filter_map(|item| match item {
        PositionedLayoutItem::GlyphRun(run) => Some(run.offset()),
        PositionedLayoutItem::InlineBox(_) => None,
    });
    offsets.next().unwrap_or(-1.0)
}

fn line_lefts(f: &Flow, block: usize) -> Vec<f32> {
    match &*f.laid(block) {
        Laid::Text { para, .. } => {
            let lines = para.layout.lines();
            lines.map(|l| l.metrics().inline_min_coord).collect()
        }
        _ => Vec::new(),
    }
}

fn span(f: &Flow, page: usize, block: usize) -> (f32, f32) {
    let piece = f
        .pages
        .get(page)
        .and_then(|p| p.iter().find(|p| p.block == block));
    let set = f.blocks.get(block);
    let (Some(piece), Some(set)) = (piece, set) else {
        return (f32::NAN, f32::NAN);
    };
    let top = set.units.get(piece.units.start).map_or(0.0, |u| u.0) + piece.dy;
    (top, top + span_height(set, piece.units.clone()))
}

fn row_of(columns: &Arc<Columns>, widths: Vec<Option<Length>>, starts: Vec<u16>) -> Arc<GridRow> {
    let n = widths.len();
    let spans = (0..n)
        .map(|i| {
            starts
                .get(i + 1)
                .map_or(1, |s| s - starts.get(i).copied().unwrap_or(0))
        })
        .collect();
    Arc::new(GridRow {
        widths,
        valign: vec![VAlign::Top; n],
        starts,
        spans,
        columns: Arc::clone(columns),
        ..GridRow::default()
    })
}

fn at(row: &Arc<GridRow>, column: u16) -> Option<Cell> {
    let row = Arc::clone(row);
    Some(Cell {
        row,
        column,
        depth: 0,
    })
}

fn words(text: &str, cell: Option<Cell>) -> Block {
    designed(Block::text(Role::Paragraph, text), &[], cell)
}

fn across(f: &Flow, i: usize) -> (f32, f32) {
    f.blocks
        .get(i)
        .map_or((f32::NAN, f32::NAN), |s| (s.x, s.width))
}

fn tops(f: &Flow) -> Vec<f32> {
    let page = f.pages.first().cloned().unwrap_or_default();
    page.iter()
        .map(|p| {
            let top = f.blocks.get(p.block).and_then(|s| s.units.first());
            top.map_or(0.0, |u| u.0) + p.dy
        })
        .collect()
}

fn with(blocks: &[Block], typo: Typography) -> Flow {
    Flow::new(Arc::new(blocks.to_vec()), &typo, Fonts::bundled())
}

fn book() -> Vec<Block> {
    let mut blocks: Vec<Block> = (0..60).map(|i| para(40 + i * 9)).collect();
    blocks.insert(20, heading("Middle"));
    blocks
}

fn first_para<R>(f: &Flow, see: impl FnOnce(&Para) -> R) -> Option<R> {
    let n = f
        .blocks
        .iter()
        .position(|s| matches!(s.draw, Draw::Text { .. }))?;
    match &*f.laid(n) {
        Laid::Text { para, .. } => Some(see(para)),
        _ => None,
    }
}

fn right_edges(p: &Para) -> Vec<f32> {
    p.layout
        .lines()
        .map(|l| {
            l.items()
                .filter_map(|i| match i {
                    parley::PositionedLayoutItem::GlyphRun(g) => Some(g.offset() + g.advance()),
                    parley::PositionedLayoutItem::InlineBox(_) => None,
                })
                .fold(0.0, f32::max)
        })
        .collect()
}

fn left_ink(px: &crate::Pixels) -> Option<u32> {
    let width = px.width.max(1) as usize;
    px.rgba
        .iter()
        .skip(3)
        .step_by(4)
        .enumerate()
        .filter(|(_, a)| **a > 128)
        .map(|(i, _)| (i % width) as u32)
        .min()
}

fn plain_count(blocks: &Arc<Vec<Block>>) -> usize {
    let typo = Typography::default();
    Flow::new(Arc::clone(blocks), &typo, Fonts::bundled()).page_count()
}

fn linked(before: &str, link: &str, target: u32) -> Block {
    let mut t = Text::new(Role::Paragraph);
    t.push(before, Emphasis::default());
    t.push_link(link, Emphasis::default(), target);
    t.push(" after.", Emphasis::default());
    Block::new(Content::Text(t))
}

fn kept(f: &Flow) -> Vec<usize> {
    let recent = f
        .relay
        .recent
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    let mut kept: Vec<usize> = recent.laid.keys().copied().collect();
    kept.sort_unstable();
    kept
}

fn directed(text: &str, dir: Dir) -> Block {
    let mut b = Block::text(Role::Paragraph, text);
    b.frame.dir = dir;
    b
}

fn turned(text: &str) -> Block {
    let mut b = Block::text(Role::Paragraph, text);
    b.frame.turned = true;
    b
}

#[test]
fn a_pane_sized_page_centres_a_column_no_longer_than_its_line() {
    let typo = |book_layout| Typography {
        sheet: Some((900.0, 700.0)),
        margins: (40.0, 30.0),
        max_line: 500.0,
        book_layout,
        ..Typography::default()
    };
    let blocks = Arc::new((0..40).map(|_| para(12)).collect::<Vec<_>>());
    let f = Flow::new(Arc::clone(&blocks), &typo(false), Fonts::bundled());
    assert_eq!(f.page_size(), (900.0, 700.0));
    assert_eq!(f.text_area(0), [200.0, 40.0, 500.0, 620.0]);
    assert_eq!(f.column(1), (200.0, 500.0));
    assert!(f.page_count() > 1);
    assert!((0..f.page_count()).all(|p| f.depth(p) <= 620.5));
    let book = Flow::new(blocks, &typo(true), Fonts::bundled());
    assert_eq!((book.column(0).0, book.column(1).0), (215.0, 185.0));
    let narrow = Typography {
        sheet: Some((400.0, 700.0)),
        ..typo(false)
    };
    let f = Flow::new(Arc::new(vec![para(3)]), &narrow, Fonts::bundled());
    assert_eq!(f.column(0), (30.0, 340.0));
}

#[test]
fn styled_prose_keeps_its_boxes_at_the_readers_size() {
    let framed = Arc::new(Boxed {
        border: [0.1; 4],
        edges: [Edge::Solid; 4],
        padding: [0.0, 1.0, 0.0, 1.0],
        ..Boxed::default()
    });
    let moved = Arc::new(Boxed {
        margin: [Some(Length::Em(6.0)), Some(Length::Em(6.0))],
        ..Boxed::default()
    });
    let prose = |boxes: &[Arc<Boxed>]| {
        let mut b = para(3);
        b.frame.look = Some(Arc::new(Look::default()));
        b.frame.boxes = boxes.iter().cloned().collect();
        b
    };
    let f = flow(&[prose(&[Arc::clone(&moved), framed]), prose(&[moved])]);
    let em = Typography::default().font_size;
    let set = |i: usize| f.blocks.get(i).map(|s| (s.x, s.width, s.boxes.len()));
    let inset = 7.1 * em;
    let framed_at = set(0).unwrap_or_default();
    assert!((framed_at.0 - inset).abs() < 0.5, "{framed_at:?}");
    let inner = f.width - 12.0 * em - 2.2 * em;
    assert!((framed_at.1 - inner).abs() < 0.5, "{framed_at:?}");
    assert_eq!(framed_at.2, 2);
    let moved_at = set(1).unwrap_or_default();
    assert!((moved_at.0 - 6.0 * em).abs() < 0.5, "{moved_at:?}");
    assert!((moved_at.1 - (f.width - 12.0 * em)).abs() < 0.5);
    let decos = f.decos.first().map_or(0, Vec::len);
    assert_eq!(decos, 1);
    let off = Flow::new(
        Arc::new(vec![prose(&[Arc::new(Boxed {
            border: [0.1; 4],
            edges: [Edge::Solid; 4],
            ..Boxed::default()
        })])]),
        &Typography {
            design: Design::Off,
            ..Typography::default()
        },
        Fonts::bundled(),
    );
    assert_eq!(off.decos.first().map_or(0, Vec::len), 0);
}

#[test]
fn overrides_put_the_readers_type_and_spacing_over_the_books() {
    let styled = || {
        let mut b = para(1);
        b.frame.look = Some(Arc::new(Look {
            size: 0.5,
            line_height: Some(1.0),
            indent: 2.0,
            justify: true,
            ..Look::default()
        }));
        b
    };
    let typo = |override_font, override_layout| Typography {
        block_gap: 2.0,
        override_font,
        override_layout,
        ..Typography::default()
    };
    let em = Typography::default().font_size;
    let set = |t: &Typography| {
        let f = Flow::new(Arc::new(vec![styled(), styled()]), t, Fonts::bundled());
        let second = f.blocks.get(1);
        let tall = second.map_or(0.0, |s| span_height(s, 0..s.units.len()));
        let left = first_glyph(&f, 1);
        (tall, second.and_then(|s| s.before), left)
    };
    let (tall, before, left) = set(&typo(false, false));
    assert!((tall - 0.5 * em).abs() < 1.0, "{tall}");
    assert_eq!((before, left), (Some(em), 2.0 * em));
    let (tall, _, _) = set(&typo(true, false));
    assert!((tall - em).abs() < 1.0, "{tall}");
    let (tall, before, left) = set(&typo(true, true));
    assert!((tall - em * 1.7).abs() < 1.0, "{tall}");
    assert_eq!((before, left), (Some(2.0 * em), 0.0));
    let floor = Typography {
        min_size: 12.0,
        ..typo(false, false)
    };
    let (tall, _, _) = set(&floor);
    assert!((tall - 12.0).abs() < 1.0, "{tall}");
}

#[test]
fn long_paragraphs_split_between_lines() {
    let f = flow(&[para(4000)]);
    assert!(f.page_count() > 3, "{}", f.page_count());
    let lines: Vec<usize> = f
        .pages
        .iter()
        .flatten()
        .flat_map(|p| p.units.clone())
        .collect();
    let total = f.blocks.first().map_or(0, |b| b.units.len());
    assert_eq!(lines, (0..total).collect::<Vec<_>>());
}

#[test]
fn a_heading_never_ends_a_page() {
    let mut blocks = Vec::new();
    for i in 0..40 {
        blocks.push(heading(&format!("Chapter {i}")));
        blocks.push(para(90 + i * 13));
    }
    let f = flow(&blocks);
    for page in &f.pages {
        let last = page.last().and_then(|p| f.blocks.get(p.block));
        assert!(last.is_some_and(|s| !s.keep_with_next));
    }
}

#[test]
fn images_shrink_to_the_column_and_the_page_never_split() {
    let f = flow(&[
        image(100, 50, false),
        image(4000, 1000, false),
        image(500, 9000, false),
    ]);
    let rect = |i: usize| match f.blocks.get(i).map(|s| &s.draw) {
        Some(Draw::Image { rect, .. }) => *rect,
        _ => [0.0; 4],
    };
    assert_eq!(rect(0), [0.0, 0.0, 100.0, 50.0]);
    let column = PAGE_WIDTH - 2.0 * PAD;
    assert!((rect(1)[2] - column).abs() < 0.01, "{:?}", rect(1));
    assert!((rect(2)[3] - room()).abs() < 0.01, "{:?}", rect(2));
    assert_eq!(f.page_count(), 2);
}

#[test]
fn tables_split_between_rows() {
    let cell = |s: &str| {
        let mut t = Text::new(Role::Paragraph);
        t.push(s, Emphasis::default());
        t
    };
    let rows = (0..120)
        .map(|i| Row {
            cells: vec![cell(&format!("row {i}")), cell("a longer second cell")],
            head: i == 0,
        })
        .collect();
    let f = flow(&[Block::new(Content::Table(Table { rows, rule: None }))]);
    assert!(f.page_count() >= 2, "{}", f.page_count());
    let rows: Vec<usize> = f
        .pages
        .iter()
        .flatten()
        .flat_map(|p| p.units.clone())
        .collect();
    assert_eq!(rows, (0..120).collect::<Vec<_>>());
}
