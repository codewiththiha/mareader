use super::*;
use crate::block::{Block, Content, Emphasis, Role, Text};
use crate::flow::PAD;
use crate::flow::{PAGE_HEIGHT, PAGE_WIDTH, Typography};
use crate::fonts::Fonts;
use crate::picture::tests::png;

fn with(blocks: &[Block], typo: &Typography) -> Flow {
    Flow::new(std::sync::Arc::new(blocks.to_vec()), typo, Fonts::bundled())
}

/// Lines joined as a copy joins them.
fn read(lines: &[PageLine]) -> String {
    let mut out = String::new();
    for (i, l) in lines.iter().enumerate() {
        if i > 0 && !l.wraps {
            out.push('\n');
        }
        out.extend(l.chars.iter().map(|c| c.ch));
    }
    out
}

#[test]
fn a_page_reads_back_its_words_with_wrapped_lines_joined() {
    let body = "The river ran slow and brown past the customs house. ".repeat(12);
    let body = body.trim_end();
    let blocks = [
        Block::text(Role::Heading(1), "Chapter one"),
        Block::text(Role::Paragraph, body),
    ];
    let lines = with(&blocks, &Typography::default()).text(0);
    assert!(lines.len() > 3, "{}", lines.len());
    assert_eq!(read(&lines), format!("Chapter one\n{body}"));
    let column = (PAD - 1.0)..=(PAGE_WIDTH - PAD + 1.0);
    for l in &lines {
        let lefts: Vec<f32> = l.chars.iter().map(|c| c.rect[0]).collect();
        assert!(lefts.windows(2).all(|w| w.first() <= w.get(1)), "{lefts:?}");
        let ink = l.chars.iter().filter(|c| !c.ch.is_whitespace());
        for c in ink {
            let [x, y, w, h] = c.rect;
            assert!(column.contains(&x) && column.contains(&(x + w)), "{c:?}");
            assert!(w > 0.0 && h > 0.0 && y >= PAD - 1.0, "{c:?}");
        }
    }
}

#[test]
fn justified_and_hyphenated_lines_box_each_letter_where_drawn() {
    let typo = Typography {
        justify: true,
        hyphenate: true,
        ..Typography::default()
    };
    let mut text = Text::new(Role::Paragraph);
    let words = "extraordinarily incomprehensible things ".repeat(20);
    text.push(&words, Emphasis::default());
    text.push_link("the linked end", Emphasis::default(), 1);
    let f = with(&[Block::new(Content::Text(text))], &typo);
    let lines = f.text(0);
    let read = read(&lines);
    assert_eq!(read, format!("{words}the linked end"));
    assert!(!read.contains(SHY) && !read.contains('-'));
    // Each box of the link starts and ends on letters' edges.
    let links = f.links(0);
    assert!(!links.is_empty());
    for l in &links {
        let [x, y, w, h] = l.rect;
        let middle = |c: &PageChar| c.rect[1] + c.rect[3] / 2.0;
        let on_row = |line: &&PageLine| {
            let first = line.chars.first();
            first.is_some_and(|c| (middle(c) - (y + h / 2.0)).abs() < h / 2.0)
        };
        let row = lines
            .iter()
            .find(on_row)
            .map_or(&[][..], |r| r.chars.as_slice());
        let starts = row.iter().any(|c| (c.rect[0] - x).abs() < 0.5);
        let ends = row
            .iter()
            .any(|c| (c.rect[0] + c.rect[2] - x - w).abs() < 0.5);
        assert!(starts && ends, "{l:?} {row:?}");
    }
}

#[test]
fn letters_are_boxed_as_tall_as_their_font_not_their_line() {
    let body = "Wide spacing leaves gaps between the lines of text. ".repeat(8);
    let tall = |line_height| {
        let typo = Typography {
            line_height,
            ..Typography::default()
        };
        let f = with(&[Block::text(Role::Paragraph, body.trim_end())], &typo);
        let lines = f.text(0);
        let tops: Vec<f32> = lines
            .iter()
            .filter_map(|l| l.chars.first())
            .map(|c| c.rect[1])
            .collect();
        let pitch = tops.get(1).zip(tops.first()).map_or(0.0, |(b, a)| b - a);
        let heights = lines.iter().flat_map(|l| &l.chars).map(|c| c.rect[3]);
        (pitch, heights.fold(0.0, f32::max), typo.font_size)
    };
    let (pitch, height, size) = tall(2.5);
    assert!(pitch > 2.0 * size, "{pitch} {size}");
    assert!(
        height < 0.6 * pitch && height > 0.8 * size,
        "{height} {pitch}"
    );
    // Tight lines never box into their neighbours.
    let (pitch, height, _) = tall(0.8);
    assert!(height <= pitch + 0.01, "{height} {pitch}");
}

#[test]
fn a_paragraph_cut_by_a_page_goes_on_at_the_next() {
    let body = "word ".repeat(1200);
    let f = with(
        &[Block::text(Role::Paragraph, body.trim_end())],
        &Typography::default(),
    );
    assert!(f.page_count() > 1);
    let first = f.text(1).first().map(|l| l.wraps);
    assert_eq!(first, Some(true));
    let lead = f.text(0).first().map(|l| l.wraps);
    assert_eq!(lead, Some(false));
}

#[test]
fn pictures_are_found_where_they_are_drawn() {
    let picture = Picture::probe(png(200, 100)).map(Arc::new);
    assert!(picture.is_ok(), "probe");
    let Ok(picture) = picture else { return };
    let blocks = [
        Block::text(Role::Paragraph, "Above."),
        Block::new(Content::Image {
            picture,
            cover: false,
            width: None,
            links: Vec::new(),
        }),
    ];
    let f = with(&blocks, &Typography::default());
    assert_eq!(f.text(0).len(), 1);
    let shown = f.pictures(0);
    assert_eq!(shown.len(), 1, "{shown:?}");
    let Some(&[x, y, w, h]) = shown.first() else {
        return;
    };
    assert_eq!((w, h), (200.0, 100.0));
    // A point on it finds it; one beside it, nothing.
    let found = f.picture_at(0, x + w / 2.0, y + h / 2.0);
    assert!(found.is_some_and(|p| p.width == 200));
    assert!(f.picture_at(0, x + w + 4.0, y + h / 2.0).is_none());
    assert!(x >= PAD && x + w <= PAGE_WIDTH - PAD, "{x}");
    assert!(y > PAD && y + h < PAGE_HEIGHT - PAD, "{y}");
    // The box holds the picture's pixels on the drawn page.
    let px = f.render(0, 1.0, [0, 0, PAGE_WIDTH as u32, PAGE_HEIGHT as u32]);
    let at = |px: &crate::Pixels, x: f32, y: f32| {
        let i = (y as usize * px.width as usize + x as usize) * 4;
        px.rgba.get(i..i + 3).map(<[u8]>::to_vec)
    };
    let inside = px.as_ref().and_then(|p| at(p, x + w / 2.0, y + h / 2.0));
    assert!(
        inside.as_ref().is_some_and(|c| c != &[255, 255, 255]),
        "{inside:?}"
    );
}

#[test]
fn each_letter_knows_its_block_and_byte_through_soft_hyphens() {
    let typo = Typography {
        justify: true,
        hyphenate: true,
        ..Typography::default()
    };
    let body = "Extraordinarily incomprehensible circumstances. ".repeat(30);
    let blocks = [
        Block::text(Role::Heading(1), "Héading"),
        Block::text(Role::Paragraph, &body),
    ];
    let f = with(&blocks, &typo);
    let texts = ["Héading", body.as_str()];
    let mut seen = 0;
    for c in f.text(0).iter().flat_map(|l| &l.chars) {
        let (block, byte) = c.at.unwrap_or((9, 0));
        let text = texts.get(block).copied().unwrap_or_default();
        let found = text.get(byte..).and_then(|t| t.chars().next());
        assert_eq!(found, Some(c.ch), "{c:?}");
        seen += 1;
    }
    assert!(seen > 400, "{seen}");
}

/// A bare font file holding one table, `tag`.
fn font_with(tag: &[u8; 4]) -> Vec<u8> {
    let mut f = vec![0, 1, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0];
    f.extend_from_slice(tag);
    f.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 28, 0, 0, 0, 4]);
    f.extend_from_slice(&[0; 4]);
    f
}

#[test]
fn colour_fonts_are_told_by_their_tables() {
    for tag in [b"COLR", b"CBDT", b"sbix", b"SVG "] {
        assert!(is_colour(&font_with(tag), 0), "{tag:?}");
    }
    assert!(!is_colour(&font_with(b"glyf"), 0));
    assert!(!is_colour(b"not a font", 0));
}

#[test]
fn plain_text_has_no_colour_runs() {
    let blocks = [Block::text(Role::Paragraph, "Plain words, no emoji.")];
    let f = with(&blocks, &Typography::default());
    assert_eq!(f.text(0).len(), 1);
    assert!(f.emojis(0).is_empty());
    assert!(f.emojis(99).is_empty());
}
