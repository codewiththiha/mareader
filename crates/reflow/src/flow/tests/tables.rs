//! Table spanning, float exclusions, pagination, and ruby layout.

use super::*;

#[test]
fn the_column_scale_widens_the_column_and_page_within_its_range() {
    let blocks = book();
    let scaled = |column_scale| {
        let typo = Typography {
            column_scale,
            ..Typography::default()
        };
        with(&blocks, typo)
    };
    let (plain, wide, narrow) = (scaled(1.0), scaled(1.4), scaled(0.6));
    let width = PAGE_WIDTH - 2.0 * PAD;
    assert_eq!(plain.page_size(), (PAGE_WIDTH, PAGE_HEIGHT));
    assert_eq!(wide.column(0), (PAD, width * 1.4));
    assert_eq!(wide.page_size().0, 2.0 * PAD + width * 1.4);
    assert!(wide.page_count() < plain.page_count());
    assert!(narrow.page_count() > plain.page_count());
    assert_eq!(scaled(9.0).column(0), wide.column(0));
    assert_eq!(scaled(f32::NAN).column(0), plain.column(0));
}

#[test]
fn book_layout_moves_each_column_toward_the_spine() {
    let blocks = book();
    let plain = with(&blocks, Typography::default());
    let typo = Typography {
        book_layout: true,
        ..Typography::default()
    };
    let bound = with(&blocks, typo);
    assert_eq!(plain.column(0), (PAD, PAGE_WIDTH - 2.0 * PAD));
    assert_eq!(plain.column(1), plain.column(0));
    let width = PAGE_WIDTH - GUTTER - EDGE;
    assert_eq!(bound.column(0), (EDGE, width));
    assert_eq!(bound.column(1), (GUTTER, width));
    let region = [0, 0, PAGE_WIDTH as u32, PAGE_HEIGHT as u32];
    let ink = |f: &Flow, page| f.render(page, 1.0, region).as_ref().and_then(left_ink);
    let (even, odd) = (ink(&bound, 2), ink(&bound, 3));
    assert!(
        even.is_some_and(|x| x.abs_diff(EDGE as u32) < 4),
        "{even:?}"
    );
    assert!(
        odd.is_some_and(|x| x.abs_diff(GUTTER as u32) < 4),
        "{odd:?}"
    );
    assert!(ink(&plain, 3).is_some_and(|x| x.abs_diff(PAD as u32) < 4));
}

#[test]
fn bands_hold_each_page_s_text_and_the_gap_its_cut_swallowed() {
    let f = with(&book(), Typography::default());
    let bands = f.bands();
    assert_eq!(bands.len(), f.page_count());
    let first = bands.first().copied();
    assert!(first.is_some_and(|b| b.y == 0.0), "the first keeps its pad");
    let last = bands.last().copied();
    let foot = last.map(|b| b.y + b.height);
    assert!(foot.is_some_and(|y| y <= PAGE_HEIGHT), "{last:?}");
    for (n, band) in bands.iter().enumerate() {
        assert_eq!((band.x, band.width), f.column(n));
        assert!(band.height > 0.0 && band.y + band.height <= PAGE_HEIGHT);
        let Some(piece) = f.pages.get(n).and_then(|p| p.first()) else {
            continue;
        };
        let lead = PAD - band.y;
        match (n, piece.units.start) {
            (0, _) => assert_eq!(lead, PAD),
            (_, 0) => assert!((lead - 17.0).abs() < 0.01, "{n}: {lead}"),
            _ => assert_eq!(lead, 0.0, "{n}"),
        }
    }
}

#[test]
fn bigger_type_takes_more_pages_and_anchors_keep_the_place() {
    let blocks = book();
    let small = with(&blocks, Typography::default());
    let big = with(
        &blocks,
        Typography {
            font_size: 24.0,
            ..Typography::default()
        },
    );
    assert!(big.page_count() > small.page_count());
    for page in [1, 3, small.page_count() / 2, small.page_count() - 1] {
        let Some(anchor) = small.anchor(page) else {
            continue;
        };
        let found = big.locate(anchor);
        assert!(big.anchor(found).is_some_and(|a| a <= anchor), "{page}");
        let next = big.anchor(found + 1);
        assert!(next.is_none_or(|a| a > anchor), "{page}: {next:?}");
    }
    assert_eq!(
        small.locate(Anchor {
            block: 9999,
            offset: 0
        }),
        small.page_count() - 1
    );
}

#[test]
fn justified_lines_reach_the_column_edge_but_the_last() {
    let column = PAGE_WIDTH - 2.0 * PAD;
    let blocks = [para(120)];
    let ragged = with(&blocks, Typography::default());
    let justified = with(
        &blocks,
        Typography {
            justify: true,
            ..Typography::default()
        },
    );
    let edges = first_para(&justified, right_edges).unwrap_or_default();
    let (last, full) = edges.split_last().unwrap_or((&0.0, &[]));
    assert!(full.len() > 2, "{edges:?}");
    let reach = |e: &f32| *e > column - 0.5 && *e < column + 17.0 * 0.5;
    assert!(full.iter().all(reach), "{edges:?}");
    assert!(*last < column - 1.0, "{edges:?}");
    let ragged = first_para(&ragged, right_edges).unwrap_or_default();
    assert!(ragged.iter().any(|e| *e < column - 1.0), "{ragged:?}");
}

#[test]
fn hyphenation_breaks_long_words_and_marks_those_lines() {
    let long = "Incomprehensibilities characteristically internationalisation ";
    let blocks = [Block::text(Role::Paragraph, &long.repeat(12))];
    let marks = |hyphenate| {
        let f = with(
            &blocks,
            Typography {
                hyphenate,
                ..Typography::default()
            },
        );
        first_para(&f, |p| p.hyphens.len()).unwrap_or(0)
    };
    assert_eq!(marks(false), 0);
    assert!(marks(true) > 0);
    let f = with(
        &blocks,
        Typography {
            hyphenate: true,
            ..Typography::default()
        },
    );
    let starts = f
        .blocks
        .first()
        .map(|s| s.starts.clone())
        .unwrap_or_default();
    let text = long.repeat(12);
    assert!(
        starts
            .iter()
            .all(|&s| text.is_char_boundary(s) && s < text.len())
    );
}

#[test]
fn spacing_indent_and_weight_take_effect() {
    let blocks = [para(200)];
    let lines = |typo: Typography| {
        let f = with(&blocks, typo);
        first_para(&f, |p| p.layout.len()).unwrap_or(0)
    };
    let base = lines(Typography::default());
    let letters = lines(Typography {
        letter_spacing: 0.15,
        ..Typography::default()
    });
    let words = lines(Typography {
        word_spacing: 8.0,
        ..Typography::default()
    });
    assert!(letters > base && words > base, "{base} {letters} {words}");
    let f = with(
        &blocks,
        Typography {
            indent: 2.0,
            ..Typography::default()
        },
    );
    let first = first_para(&f, |p| {
        p.layout.get(0)?.items().find_map(|i| match i {
            parley::PositionedLayoutItem::GlyphRun(g) => Some(g.offset()),
            parley::PositionedLayoutItem::InlineBox(_) => None,
        })
    })
    .flatten();
    assert!(first.is_some_and(|x| (x - 34.0).abs() < 0.5), "{first:?}");
    assert_eq!(bolder(400.0), 700.0);
    assert_eq!(bolder(600.0), 900.0);
    assert_eq!(bolder(200.0), 400.0);
}

#[test]
fn links_box_their_words_on_every_line_they_cross() {
    let words = vec!["linked"; 60].join(" ");
    let mut second = linked("Next ", "chapter", 9);
    second.break_before = true;
    let f = flow(&[linked("Before the link ", &words, 7), second]);
    let links = f.links(0);
    assert!(links.len() > 2, "{links:?}");
    assert!(links.iter().all(|l| l.target == 7));
    let right = PAGE_WIDTH - PAD + 1.0;
    for l in &links {
        let [x, y, w, h] = l.rect;
        assert!(x >= PAD - 1.0 && x + w <= right && w > 0.0, "{l:?}");
        assert!(y >= PAD - 1.0 && h > 0.0, "{l:?}");
    }
    let first = links.first().map(|l| l.rect);
    assert!(first.is_some_and(|[x, ..]| x > PAD + 40.0), "{first:?}");
    let tops: Vec<f32> = links.iter().map(|l| l.rect[1]).collect();
    assert!(tops.windows(2).all(|w| w.first() < w.get(1)), "{tops:?}");
    let next = f.links(1);
    assert_eq!(next.iter().map(|l| l.target).collect::<Vec<_>>(), [9]);
}

#[test]
fn layouts_are_laid_for_the_pages_drawn_and_no_others() {
    let f = flow(&book());
    assert!(kept(&f).is_empty(), "nothing is kept at open");
    let region = [0, 0, PAGE_WIDTH as u32, PAGE_HEIGHT as u32];
    assert!(f.render(2, 1.0, region).is_some());
    let on_page: Vec<usize> = f
        .pages
        .get(2)
        .into_iter()
        .flatten()
        .map(|p| p.block)
        .collect();
    assert!(!on_page.is_empty());
    assert_eq!(kept(&f), on_page);
}

#[test]
fn a_page_laid_again_draws_and_reads_the_same() {
    let f = flow(&book());
    let region = [0, 0, PAGE_WIDTH as u32, PAGE_HEIGHT as u32];
    let see = |f: &Flow| (f.render(1, 1.0, region), f.text(1), f.links(1));
    let first = see(&f);
    *f.relay
        .recent
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = Recent::default();
    assert_eq!(see(&f), first);
    assert!(first.1.len() > 10);
}

#[test]
fn kept_layouts_stay_under_the_cap_and_the_used_stay() {
    let mut recent = Recent::default();
    let laid = || Arc::new(Laid::None);
    let quarter = MAX_LAID / 4;
    for block in 0..4 {
        recent.put(block, laid(), quarter);
    }
    assert!(recent.get(0).is_some());
    recent.put(4, laid(), quarter);
    assert!(recent.bytes <= MAX_LAID / 2);
    let mut kept: Vec<usize> = recent.laid.keys().copied().collect();
    kept.sort_unstable();
    assert_eq!(kept, [0, 4]);
    recent.put(5, laid(), 2 * MAX_LAID);
    assert!(recent.get(5).is_some());
}

#[test]
fn a_missing_face_falls_back_down_its_stack() {
    let blocks = book();
    let mut faces = Faces::default();
    faces
        .body
        .insert(0, Family::Named("No Such Face 7f3a".into()));
    let typo = Typography {
        faces,
        ..Typography::default()
    };
    let missing = Flow::new(Arc::new(blocks.clone()), &typo, Fonts::system());
    let plain = with(&blocks, Typography::default());
    assert_eq!(missing.page_count(), plain.page_count());
    let pages = |f: &Flow| f.pages.clone();
    assert_eq!(pages(&missing), pages(&plain));
}
