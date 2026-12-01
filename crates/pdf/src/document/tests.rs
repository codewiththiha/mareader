use super::*;
use crate::sample;
use crate::tiles::Tiling;

type Out = Result<(), Box<dyn std::error::Error>>;

fn sample_doc(pages: usize) -> Result<Document, OpenError> {
    Document::open(Arc::new(sample::pdf(pages, "Sample")))
}

fn dark(r: &Raster) -> bool {
    r.pixels.as_chunks::<4>().0.iter().any(|[r, ..]| *r < 128)
}

#[test]
fn a_sample_opens_with_its_page_sizes_and_title() -> Out {
    let doc = sample_doc(3)?;
    assert_eq!(doc.page_count(), 3);
    let letter = PageSize {
        width: 612.0,
        height: 792.0,
    };
    assert_eq!(doc.page_sizes().first(), Some(&letter));
    assert_eq!(doc.raw_title(), Some("Sample"));
    Ok(())
}

#[test]
fn a_page_renders_at_the_scale_asked_with_ink_on_it() -> Out {
    let r = sample_doc(2)?.render(1, 0.5)?;
    assert_eq!((r.width, r.height), (306, 396));
    assert_eq!(r.bytes(), 306 * 396 * 4);
    assert!(dark(&r), "the page has text");
    assert!(r.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
    Ok(())
}

#[test]
fn huge_scales_stay_under_the_caps() -> Out {
    let doc = sample_doc(1)?;
    let r = doc.render(0, 1000.0)?;
    assert!(r.width.max(r.height) <= MAX_RASTER_SIDE);
    assert!(u64::from(r.width) * u64::from(r.height) <= MAX_RASTER_PIXELS);
    for bad in [f32::NAN, -1.0, 0.0, f32::INFINITY] {
        assert!(doc.render(0, bad).is_ok());
    }
    Ok(())
}

#[test]
fn a_tile_matches_its_part_of_the_whole_page() -> Out {
    let doc = sample_doc(1)?;
    let whole = doc.render(0, 2.0)?;
    let tiling = Tiling::new(doc.page_sizes()[0], 2.0);
    assert_eq!((tiling.width, tiling.height), (whole.width, whole.height));
    let [x, y, w, h] = tiling.rect(1, 1).ok_or("no tile")?;
    let tile = doc.render_tile(0, 2.0, 1, 1)?;
    assert_eq!((tile.width, tile.height), (w, h));
    let mut off = 0usize;
    for row in 0..h {
        for col in 0..w {
            let at = |r: &Raster, x: u32, y: u32| (y * r.width + x) as usize * 4;
            let a = &tile.pixels[at(&tile, col, row)..][..4];
            let b = &whole.pixels[at(&whole, x + col, y + row)..][..4];
            let diff = a.iter().zip(b).map(|(a, b)| a.abs_diff(*b)).max();
            off += usize::from(diff.unwrap_or(0) > 2);
        }
    }
    assert!(off < 20, "{off} pixels differ");
    assert!(
        dark(&doc.render_tile(0, 2.0, 0, 0)?),
        "the title's tile has ink"
    );
    assert!(doc.render_tile(0, 2.0, 2, 0).is_err());
    Ok(())
}

#[test]
fn a_page_reads_back_its_lines_words_and_links() -> Out {
    let doc = sample_doc(12)?;
    let layer = doc.text_layer(1)?;
    let text = layer.text.text(0..layer.text.len());
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines.first(), Some(&"Page 2 of 12"));
    assert!(lines.contains(&"Sphinx of black quartz, judge my vow."));
    assert!(lines.contains(&"Next chapter, page 6 github.com/codewiththiha/mareader2"));
    let targets: Vec<_> = layer.links.iter().map(|l| l.target.clone()).collect();
    let web = crate::LinkTarget::Web(sample::WEB_LINK.into());
    assert_eq!(targets, [crate::LinkTarget::Page(5), web]);
    for link in &layer.links {
        let b = link.bounds;
        let hit = layer.text.char_at(b.x0 + 3.0, (b.y0 + b.y1) / 2.0);
        assert!(hit.is_some(), "{b:?}");
    }
    assert_eq!(doc.text_layer(99).err(), Some(RenderError::NoPage(99)));
    Ok(())
}

#[test]
fn a_missing_page_is_an_error() -> Out {
    assert_eq!(sample_doc(1)?.render(5, 1.0), Err(RenderError::NoPage(5)));
    Ok(())
}

#[test]
fn garbage_and_truncation_are_refused_not_panics() {
    let junk = Document::open(Arc::new(b"not a pdf".to_vec()));
    assert_eq!(junk.err(), Some(OpenError::NotPdf));
    let empty = Document::open(Arc::new(Vec::new()));
    assert_eq!(empty.err(), Some(OpenError::EmptyFile));
    let full = sample::pdf(2, "Cut");
    for cut in [0, 9, full.len() / 3, full.len() / 2, full.len() - 10] {
        let part = full.get(..cut).unwrap_or_default().to_vec();
        match Document::open(Arc::new(part)) {
            Ok(doc) => {
                assert!(doc.cut_short(), "a part says so");
                let _ = doc.render(0, 0.25);
            }
            Err(e) => assert!(cut == 0 || e == OpenError::CutShort, "{cut}: {e}"),
        }
    }
}

#[test]
fn a_file_missing_only_its_end_marker_opens_cut_short() -> Out {
    let mut bytes = sample::pdf(3, "Partial");
    assert!(!sample_doc(3)?.cut_short());
    bytes.truncate(bytes.len() - b"%%EOF\n".len());
    let doc = Document::open(Arc::new(bytes))?;
    assert!(doc.cut_short());
    assert_eq!(doc.page_count(), 3);
    Ok(())
}

#[test]
fn bad_page_boxes_fall_back_to_letter() {
    assert_eq!(PageSize::sane(f32::NAN, 10.0), FALLBACK);
    assert_eq!(PageSize::sane(0.0, 10.0), FALLBACK);
    assert_eq!(PageSize::sane(1e9, 100.0).width, MAX_PAGE_PT);
}

#[test]
fn a_page_s_figures_are_found_and_drawn_large() -> Out {
    let doc = Document::open(Arc::new(sample::figures(1, "Figures")))?;
    let layer = doc.text_layer(0)?;
    let [x, y, w, h] = sample::FIGURE.map(|v| v as f32);
    let top = 792.0 - y - h;
    let found = layer.figures.first().copied().ok_or("no figure")?;
    let near = |a: f32, b: f32| (a - b).abs() < 0.5;
    assert!(near(found.x0, x) && near(found.y0, top), "{found:?}");
    assert!(
        near(found.x1, x + w) && near(found.y1, top + h),
        "{found:?}"
    );
    let raster = doc.render_region(0, found, 4096)?;
    assert_eq!((raster.width, raster.height), (1920, 1280));
    let px = |x: u32, y: u32| {
        let i = ((y * raster.width + x) * 4) as usize;
        raster.pixels.get(i..i + 3).map(<[u8]>::to_vec)
    };
    assert_eq!(px(20, 20), Some(vec![40, 40, 180]));
    assert_eq!(px(1900, 1260), Some(vec![220, 220, 180]));
    let off = Bounds {
        x0: 900.0,
        y0: 0.0,
        x1: 1000.0,
        y1: 10.0,
    };
    assert!(doc.render_region(0, off, 4096).is_err(), "off the page");
    Ok(())
}
