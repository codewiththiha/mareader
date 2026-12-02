//! Integration tests for CBZ and CB7 opening, progressive preview, and tiles.
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::unimplemented,
    clippy::todo,
    clippy::unreachable,
    clippy::indexing_slicing
)]

use std::io::{Cursor, Write as _};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use image::{ImageFormat, Rgba, RgbaImage};
use mareader_comic::{
    Comic, Kind, OpenComic, OpenError, OpenStep, PREVIEW_THRESHOLD, cover, cover_file, describe,
    describe_file, sample, sniff, sniff_file,
};
use mareader_pdf::{Bounds, Tiling};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

type Out = Result<(), Box<dyn std::error::Error>>;

#[test]
fn manga_cbz_renders_tiles_regions_and_cover() -> Out {
    let cbz_bytes = Arc::new(sample::manga_cbz(10, "Blade of Wind"));
    assert_eq!(sniff(&cbz_bytes), Some(Kind::Cbz));
    assert_eq!(sniff(b"%PDF-1.7"), None);

    let manga = Comic::open(Arc::clone(&cbz_bytes))?;
    assert_eq!(manga.kind(), Kind::Cbz);
    assert_eq!(manga.page_count(), 10);
    assert_eq!(manga.raw_title(), Some("Blade of Wind"));
    assert_eq!(manga.raw_author(), Some("Mareader Studio"));
    assert!(manga.right_to_left());
    assert_eq!(manga.lead(), 1);
    assert_eq!(manga.outline().len(), 3);

    // Deep-zoom tiles cover the exact virtual canvas pixel area.
    let size = *manga.page_sizes().first().ok_or("missing size")?;
    let tiling = Tiling::new(size, 8.0);
    let mut area = 0u64;
    for row in 0..tiling.rows() {
        for col in 0..tiling.cols() {
            let tile = manga.render_tile(0, 8.0, col, row)?;
            area += u64::from(tile.width) * u64::from(tile.height);
        }
    }
    assert_eq!(area, u64::from(tiling.width) * u64::from(tiling.height));

    let region = manga.render_region(
        0,
        Bounds {
            x0: 10.0,
            y0: 10.0,
            x1: 90.0,
            y1: 90.0,
        },
        128,
    )?;
    assert!(region.width <= 128 && region.height <= 128);
    assert_eq!(
        describe(&cbz_bytes).and_then(|(t, _)| t),
        Some("Blade of Wind".to_owned())
    );
    let mem_thumb = cover(&cbz_bytes, 160).ok_or("missing mem cover")?;
    assert!(mem_thumb.height <= 160);
    Ok(())
}

#[test]
fn solid_cb7_streams_random_pages_and_covers_from_disk() -> Out {
    let cb7_bytes = Arc::new(sample::cb7(14, "Solid Odyssey"));
    assert_eq!(sniff(&cb7_bytes), Some(Kind::Cb7));

    let solid = Comic::open(Arc::clone(&cb7_bytes))?;
    assert_eq!(solid.kind(), Kind::Cb7);
    assert_eq!(solid.page_count(), 14);
    assert!(!solid.right_to_left());
    assert_eq!(solid.lead(), 1);

    // Random-order reads across solid 7z blocks plus cache-warmed repeats.
    for page in [13, 0, 7, 8, 7, 1] {
        let whole = solid.render(page, 1.0)?;
        assert!(whole.width > 0 && whole.height > 0);
        let paper = solid.paper(page)?;
        assert!(paper.whole.is_some() || paper.edges.is_some());
    }

    let dir = tempfile::tempdir()?;
    let cb7_path = dir.path().join("odyssey.cb7");
    std::fs::write(&cb7_path, cb7_bytes.as_slice())?;
    assert_eq!(sniff_file(&cb7_path), Some(Kind::Cb7));
    assert_eq!(
        describe_file(&cb7_path),
        Some((
            Some("Solid Odyssey".to_owned()),
            Some("Mareader Studio".to_owned())
        ))
    );
    let thumb = cover_file(&cb7_path, 160).ok_or("missing file cover")?;
    assert!(thumb.height <= 160 && thumb.width <= 160);

    let streamed = Comic::open_path(&cb7_path)?;
    assert_eq!(streamed.page_count(), 14);
    assert_eq!(streamed.render(5, 1.0)?, solid.render(5, 1.0)?);
    streamed.rest();
    assert_eq!(streamed.render(5, 1.0)?, solid.render(5, 1.0)?);
    Ok(())
}

#[test]
fn large_comic_emits_fast_target_preview_then_completes_with_shared_cache() -> Out {
    let count = PREVIEW_THRESHOLD + 12;
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default();
    for idx in 0..count {
        let (w, h) = if idx == count - 2 {
            (240, 120)
        } else {
            (120, 180)
        };
        let img = RgbaImage::from_pixel(w, h, Rgba([220, 210, 200, 255]));
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)?;
        zip.start_file(format!("{idx:03}.png"), opts)?;
        zip.write_all(&png)?;
    }
    let bytes = Arc::new(zip.finish()?.into_inner());

    let mut opener = OpenComic::new(bytes, Some(20))?;
    assert!(opener.is_progressive());
    assert_eq!(opener.target_page(), 20);

    let preview = match opener.step()? {
        OpenStep::Preview(doc) => doc,
        other => return Err(format!("expected Preview, got {other:?}").into()),
    };
    assert!(!preview.is_complete());
    assert_eq!(preview.page_count(), count);
    // Render target page during preview so FrameCache warms on shared state.
    let _ = preview.render(20, 1.0)?;

    // Pausing yields `Continue` cooperatively without losing progress.
    let paused = AtomicBool::new(true);
    assert!(matches!(
        opener.step_cancellable(&paused)?,
        OpenStep::Continue
    ));

    let completed = opener.finish()?;
    assert!(completed.is_complete());
    assert!(preview.same_book(&completed));
    assert_eq!(preview.same_page(20, &completed), Some(20));
    // Double-wide splash near the end gets its true aspect ratio on completion.
    let splash = completed
        .page_sizes()
        .get(count - 2)
        .ok_or("missing splash")?;
    assert!(splash.width > splash.height);
    assert_eq!(preview.same_page(count - 2, &completed), None);
    Ok(())
}

#[test]
fn rejects_epub_containers_empty_zips_and_corrupt_inputs() -> Out {
    assert_eq!(
        Comic::open(Arc::new(b"not an archive".to_vec())).err(),
        Some(OpenError::Invalid)
    );

    let mut empty = ZipWriter::new(Cursor::new(Vec::new()));
    empty.start_file("readme.txt", SimpleFileOptions::default())?;
    empty.write_all(b"hello")?;
    let empty_bytes = Arc::new(empty.finish()?.into_inner());
    assert_eq!(sniff(&empty_bytes), None);
    assert_eq!(Comic::open(empty_bytes).err(), Some(OpenError::NoPages));

    let txt: &[(&str, &[u8])] = &[("readme.txt", b"notes")];
    let empty_rar = Arc::new(mareader_rar::sample::rar5_stored(txt));
    assert_eq!(sniff(&empty_rar), None);
    assert_eq!(Comic::open(empty_rar).err(), Some(OpenError::NoPages));

    let mut fake_epub = ZipWriter::new(Cursor::new(Vec::new()));
    fake_epub.start_file("META-INF/container.xml", SimpleFileOptions::default())?;
    fake_epub.write_all(b"<container/>")?;
    fake_epub.start_file("OEBPS/cover.png", SimpleFileOptions::default())?;
    fake_epub.write_all(b"png")?;
    let epub_bytes = Arc::new(fake_epub.finish()?.into_inner());
    assert_eq!(sniff(&epub_bytes), None);
    assert_eq!(Comic::open(epub_bytes).err(), Some(OpenError::Invalid));
    Ok(())
}

#[test]
fn cbr_archive_streams_from_disk_handles_sfx_and_progressive_open() -> Out {
    assert_eq!(Kind::of_name("Volume 01.CBR"), Some(Kind::Cbr));

    let manga = sample::manga_cbr(10, "Rar Chronicle");
    assert_eq!(sniff(&manga), Some(Kind::Cbr));
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("chronicle.cbr");
    std::fs::write(&path, &manga)?;

    assert_eq!(sniff_file(&path), Some(Kind::Cbr));
    let meta = describe_file(&path).ok_or("missing CBR metadata")?;
    assert_eq!(meta.0.as_deref(), Some("Rar Chronicle"));
    assert_eq!(meta.1.as_deref(), Some("Mareader Studio"));

    let art = cover_file(&path, 140).ok_or("missing CBR cover")?;
    assert!(art.width <= 140 && art.height <= 140);

    let doc = Comic::open_path(&path)?;
    assert_eq!(doc.kind(), Kind::Cbr);
    assert_eq!(doc.page_count(), 10);
    assert!(doc.right_to_left());
    let _ = doc.render(9, 1.0)?;
    let _ = doc.render(0, 1.0)?;
    doc.rest();
    let _ = doc.render(4, 1.0)?;

    // Self-extracting `.cbr` archives with an `MZ` stub still sniff and open.
    let mut sfx = vec![0u8; 256];
    if let Some(head) = sfx.get_mut(..2) {
        head.copy_from_slice(b"MZ");
    }
    sfx.extend_from_slice(&sample::cbr(PREVIEW_THRESHOLD + 6, "SFX Issue"));
    let sfx_path = dir.path().join("sfx.cbr");
    std::fs::write(&sfx_path, &sfx)?;
    assert_eq!(sniff_file(&sfx_path), Some(Kind::Cbr));

    let mut opener = OpenComic::open_path(&sfx_path, Some(18))?;
    assert!(opener.is_progressive());
    let preview = match opener.step()? {
        OpenStep::Preview(p) => p,
        other => return Err(format!("expected Preview, got {other:?}").into()),
    };
    let _ = preview.render(18, 1.0)?;
    let done = opener.finish()?;
    assert!(done.is_complete());
    assert!(preview.same_book(&done));
    Ok(())
}
