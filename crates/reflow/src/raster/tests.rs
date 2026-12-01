use std::sync::Arc;

use crate::block::{Block, Content, Emphasis, Role, Row, Table, Text};
use crate::flow::{Flow, PAGE_HEIGHT, PAGE_WIDTH, Typography};
use crate::fonts::Fonts;
use crate::picture::Picture;
use crate::picture::tests::png;

fn sample() -> Flow {
    let h = Block::text(Role::Heading(1), "Chapter One");
    let mut p = Text::new(Role::Paragraph);
    p.push(
        "It was a bright cold day in April, and ",
        Emphasis::default(),
    );
    p.push(
        "the clocks were striking thirteen.",
        Emphasis {
            italic: true,
            ..Emphasis::default()
        },
    );
    let blocks = [h, Block::new(Content::Text(p))];
    Flow::new(
        Arc::new(blocks.to_vec()),
        &Typography::default(),
        Fonts::bundled(),
    )
}

fn ink(px: &super::Pixels) -> usize {
    let (pixels, _) = px.rgba.as_chunks::<4>();
    pixels
        .iter()
        .filter(|&&[r, .., a]| a > 128 && r < 128)
        .count()
}

fn pixel(p: &super::Pixels, x: u32, y: u32) -> Option<[u8; 4]> {
    let at = ((y * p.width + x) * 4) as usize;
    p.rgba.get(at..at + 4)?.try_into().ok()
}

#[test]
fn a_page_draws_dark_text_on_clear() {
    let f = sample();
    let (w, h) = (PAGE_WIDTH as u32 / 2, PAGE_HEIGHT as u32 / 2);
    let px = f.render(0, 0.5, [0, 0, w, h]);
    let px = px.as_ref();
    assert_eq!(px.map(|p| (p.width, p.height)), Some((w, h)));
    let dark = px.map_or(0, ink);
    assert!(dark > 200, "{dark} dark pixels");
    // The corner is margin: clear, so the paper shows through.
    assert_eq!(px.and_then(|p| pixel(p, 0, 0)), Some([0, 0, 0, 0]));
}

#[test]
fn a_books_colour_draws_its_glyphs_and_their_lines() {
    let mut p = Text::new(Role::Paragraph);
    let red = Emphasis {
        underline: true,
        colour: Some([204, 0, 0]),
        ..Emphasis::default()
    };
    p.push("Plain words, then ", Emphasis::default());
    p.push("a red run with a line under it.", red);
    let blocks = Arc::new(vec![Block::new(Content::Text(p))]);
    let f = Flow::new(blocks, &Typography::default(), Fonts::bundled());
    let px = f.render(0, 1.0, [0, 0, 794, 300]);
    let (pixels, _) = px
        .as_ref()
        .map_or(&[][..], |p| p.rgba.as_slice())
        .as_chunks::<4>();
    // Premultiplied: a solid red pixel is red over nothing else.
    let red = pixels
        .iter()
        .filter(|&&[r, g, b, a]| a == 255 && r > 150 && g < 40 && b < 40);
    let black = pixels
        .iter()
        .filter(|&&[r, g, b, a]| a == 255 && r < 40 && g < 40 && b < 40);
    let (red, black) = (red.count(), black.count());
    assert!(red > 100 && black > 100, "{red} red, {black} black pixels");
}

#[test]
fn a_books_grid_and_marker_colours_draw() {
    let red = Some([204, 0, 0]);
    let mut item = Block::text(Role::Paragraph, "An item in a list");
    item.frame.marker = Some("•".into());
    item.frame.marker_colour = red;
    let cells = ["a", "b"].map(|s| Text {
        text: s.into(),
        ..Text::new(Role::Paragraph)
    });
    let row = Row {
        cells: cells.to_vec(),
        head: false,
    };
    let table = Table {
        rows: vec![row.clone(), row],
        rule: red,
    };
    let blocks = Arc::new(vec![item, Block::new(Content::Table(table))]);
    let f = Flow::new(blocks, &Typography::default(), Fonts::bundled());
    let px = f.render(0, 1.0, [0, 0, 794, 400]);
    let (pixels, _) = px
        .as_ref()
        .map_or(&[][..], |p| p.rgba.as_slice())
        .as_chunks::<4>();
    let red = |&&[r, g, b, a]: &&[u8; 4]| a > 200 && r > 150 && g < 40 && b < 40;
    // A bullet and a grid of thin lines, all red.
    let reds = pixels.iter().filter(red).count();
    assert!(reds > 300, "{reds} red pixels");
}

/// The ink a space in box `b` draws, all alphas added up.
fn box_ink(b: crate::block::Boxed) -> u64 {
    use crate::block::Look;
    let mut block = Block::new(Content::Space(4.0));
    let look = Look {
        designed: true,
        ..Look::default()
    };
    block.frame.look = Some(Arc::new(look));
    block.frame.boxes = crate::thin_vec![Arc::new(b)];
    let f = Flow::new(
        Arc::new(vec![block]),
        &Typography::default(),
        Fonts::bundled(),
    );
    let px = f.render(0, 1.0, [0, 0, 794, 400]);
    let rgba = px.as_ref().map_or(&[][..], |p| p.rgba.as_slice());
    rgba.as_chunks::<4>()
        .0
        .iter()
        .map(|p| u64::from(p[3]))
        .sum()
}

#[test]
fn shadows_gradients_frames_and_outlines_draw() {
    use crate::block::{
        Boxed, Edge, Finish, Frame9, Gradient, GradientShape, Layer, Outline, Shadow, Tile,
    };
    let base = Boxed {
        border: [0.5; 4],
        edges: [Edge::Clear; 4],
        padding: [1.0; 4],
        ..Boxed::default()
    };
    let with = |f: Finish| Boxed {
        finish: Some(Arc::new(f)),
        ..base.clone()
    };
    // A see-through border takes room and draws nothing.
    assert_eq!(box_ink(base.clone()), 0);
    let shadow = Finish {
        shadows: vec![Shadow {
            at: [0.5, 0.5],
            blur: 0.5,
            spread: 0.0,
            strength: 0.8,
            inset: false,
            colour: None,
        }],
        ..Finish::default()
    };
    let ramp = Gradient {
        shape: GradientShape::Linear(90.0),
        stops: vec![(None, 1.0), (None, 0.0)],
        repeating: false,
    };
    let outline = Outline {
        width: 0.1,
        offset: 0.2,
        edge: Edge::Dashed,
        colour: None,
    };
    let picture = Picture::probe(png(30, 30)).ok().map(Arc::new);
    let frame = picture.map(|picture| Frame9 {
        picture,
        slice: [1.0 / 3.0; 4],
        fill: false,
        width: [0.5; 4],
        outset: [0.0; 4],
        tile: [Tile::Round; 2],
    });
    let finish_of = |layers, outline, frame| Finish {
        layers,
        outline,
        frame,
        ..Finish::default()
    };
    let grad = finish_of(vec![Layer::Gradient(ramp)], None, None);
    let cases = [
        ("shadow", shadow.clone()),
        ("gradient", grad),
        ("outline", finish_of(Vec::new(), Some(outline), None)),
        ("frame", finish_of(Vec::new(), None, frame)),
    ];
    for (name, finish) in cases {
        let ink = box_ink(with(finish));
        assert!(ink > 2000, "{name}: {ink}");
    }
    let full = box_ink(with(shadow.clone()));
    let half = box_ink(with(Finish {
        opacity: 0.5,
        ..shadow
    }));
    assert!(half > 0 && half * 10 < full * 7, "{half} of {full}");
}

#[test]
fn gradient_stops_spread_as_css_places_them() {
    use crate::block::{Gradient, GradientShape, Length};
    let g = Gradient {
        shape: GradientShape::Linear(180.0),
        stops: vec![
            (None, 1.0),
            (None, 0.5),
            (Some(Length::Percent(80.0)), 0.2),
            (Some(Length::Percent(40.0)), 0.0),
            (None, 0.1),
        ],
        repeating: false,
    };
    let stops = super::gradient_stops(&g, 100.0, 16.0);
    let at: Vec<f32> = stops.iter().map(|s| (s.0 * 100.0).round()).collect();
    assert_eq!(at, [0.0, 40.0, 80.0, 80.0, 100.0]);
}

#[test]
fn a_tile_matches_the_same_area_of_the_whole_page() {
    let f = sample();
    let whole = f.render(0, 1.0, [0, 0, 794, 400]);
    let tile = f.render(0, 1.0, [64, 64, 256, 128]);
    assert!(whole.is_some() && tile.is_some(), "both draw");
    let (Some(whole), Some(tile)) = (whole, tile) else {
        return;
    };
    let row = |p: &super::Pixels, x: u32, y: u32, n: u32| {
        let at = ((y * p.width + x) * 4) as usize;
        p.rgba.get(at..at + (n * 4) as usize).map(<[u8]>::to_vec)
    };
    for y in (0..128).step_by(9) {
        assert_eq!(
            row(&whole, 64, 64 + y, 256),
            row(&tile, 0, y, 256),
            "row {y}"
        );
    }
}

#[test]
fn out_of_range_requests_draw_nothing() {
    let f = sample();
    assert!(f.render(9, 1.0, [0, 0, 10, 10]).is_none());
    assert!(f.render(0, 1.0, [0, 0, 0, 10]).is_none());
    assert!(f.render(0, f32::NAN, [0, 0, 10, 10]).is_none());
    assert!(f.render(0, f32::INFINITY, [0, 0, 10, 10]).is_none());
}

#[test]
fn images_draw_their_pixels_and_junk_draws_a_box() {
    let good = Picture::probe(png(200, 100)).map(Arc::new);
    let blocks: Vec<Block> = good
        .into_iter()
        .chain([Arc::new(Picture::empty())])
        .map(|picture| {
            Block::new(Content::Image {
                picture,
                cover: false,
                width: None,
                links: Vec::new(),
            })
        })
        .collect();
    let f = Flow::new(Arc::new(blocks), &Typography::default(), Fonts::bundled());
    let px = f.render(0, 1.0, [0, 0, 794, 400]);
    // Left of the picture is red, right is blue; below, a grey box.
    let red = px.as_ref().and_then(|p| pixel(p, 72 + 5, 72 + 50));
    assert!(red.is_some_and(|[r, _, b, _]| r > 200 && b < 60), "{red:?}");
    let blue = px.as_ref().and_then(|p| pixel(p, 72 + 195, 72 + 50));
    assert!(
        blue.is_some_and(|[r, _, b, _]| r < 60 && b > 200),
        "{blue:?}"
    );
    let gap = 17;
    let grey = px.as_ref().and_then(|p| pixel(p, 72, 72 + 100 + gap));
    assert!(grey.is_some_and(|[.., a]| a > 10 && a < 50), "{grey:?}");
}
