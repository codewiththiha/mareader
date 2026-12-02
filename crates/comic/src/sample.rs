//! Deterministic in-memory CBZ, CB7, and CBR sample comic generators.

use std::io::{Cursor, Write as _};

use image::{ImageFormat, Rgba, RgbaImage};
use sevenz_rust2::{ArchiveEntry, ArchiveWriter, SourceReader};
use zip::ZipWriter;
use zip::write::SimpleFileOptions;

/// Builds a multi-chapter CBZ archive with `pages` crisp illustrated panels.
pub fn cbz(pages: usize, title: &str) -> Vec<u8> {
    cbz_with_mode(pages, title, false)
}

/// Builds a right-to-left manga CBZ archive with `ComicInfo.xml` metadata.
pub fn manga_cbz(pages: usize, title: &str) -> Vec<u8> {
    cbz_with_mode(pages, title, true)
}

/// Builds a multi-chapter RAR5 CBR archive with `pages` comic panels.
pub fn cbr(pages: usize, title: &str) -> Vec<u8> {
    cbr_with_mode(pages, title, false)
}

/// Builds a right-to-left manga RAR5 CBR archive with `ComicInfo.xml` metadata.
pub fn manga_cbr(pages: usize, title: &str) -> Vec<u8> {
    cbr_with_mode(pages, title, true)
}

fn cbr_with_mode(pages: usize, title: &str, rtl: bool) -> Vec<u8> {
    let count = pages.max(1);
    let mut owned: Vec<(String, Vec<u8>)> = Vec::with_capacity(count + 1);
    owned.push((
        "ComicInfo.xml".to_owned(),
        comic_info_xml(title, count, rtl).into_bytes(),
    ));
    for idx in 0..count {
        let chapter = idx / 4 + 1;
        let name = format!("Chapter {chapter:02}/{:04}.png", idx + 1);
        owned.push((name, panel_png(idx, count)));
    }
    let refs: Vec<(&str, &[u8])> = owned
        .iter()
        .map(|(name, body)| (name.as_str(), body.as_slice()))
        .collect();
    mareader_rar::sample::rar5_stored(&refs)
}

fn cbz_with_mode(pages: usize, title: &str, rtl: bool) -> Vec<u8> {
    let count = pages.max(1);
    let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
    let opts = SimpleFileOptions::default();

    let xml = comic_info_xml(title, count, rtl);
    if zip.start_file("ComicInfo.xml", opts).is_ok() {
        let _ = zip.write_all(xml.as_bytes());
    }

    for idx in 0..count {
        let chapter = idx / 4 + 1;
        let name = format!("Chapter {chapter:02}/{:04}.png", idx + 1);
        let png = panel_png(idx, count);
        if zip.start_file(name, opts).is_ok() {
            let _ = zip.write_all(&png);
        }
    }

    zip.finish().map_or_else(|_| Vec::new(), Cursor::into_inner)
}

/// Builds a solid LZMA2 CB7 archive with `pages` illustrated comic panels.
pub fn cb7(pages: usize, title: &str) -> Vec<u8> {
    cb7_solid(pages, title, true)
}

/// Builds either a solid or non-solid CB7 archive for tests and benchmarks.
pub fn cb7_solid(pages: usize, title: &str, solid: bool) -> Vec<u8> {
    let count = pages.max(1);
    let Ok(mut writer) = ArchiveWriter::new(Cursor::new(Vec::new())) else {
        return Vec::new();
    };
    let xml = comic_info_xml(title, count, false).into_bytes();
    let _ = writer.push_archive_entry(
        ArchiveEntry::new_file("ComicInfo.xml"),
        Some(Cursor::new(xml)),
    );

    if solid {
        // Pack 6 pages per solid block to exercise multi-block seeks.
        let mut start = 0usize;
        while start < count {
            let end = (start + 6).min(count);
            let mut entries = Vec::with_capacity(end - start);
            let mut readers = Vec::with_capacity(end - start);
            for idx in start..end {
                let chapter = idx / 4 + 1;
                let name = format!("Chapter {chapter:02}/{:04}.png", idx + 1);
                let png = panel_png(idx, count);
                entries.push(ArchiveEntry::new_file(&name));
                readers.push(SourceReader::new(Cursor::new(png)));
            }
            let _ = writer.push_archive_entries(entries, readers);
            start = end;
        }
    } else {
        for idx in 0..count {
            let chapter = idx / 4 + 1;
            let name = format!("Chapter {chapter:02}/{:04}.png", idx + 1);
            let png = panel_png(idx, count);
            let _ =
                writer.push_archive_entry(ArchiveEntry::new_file(&name), Some(Cursor::new(png)));
        }
    }

    writer
        .finish()
        .map_or_else(|_| Vec::new(), Cursor::into_inner)
}

fn comic_info_xml(title: &str, count: usize, rtl: bool) -> String {
    let escaped = title
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;");
    let manga = if rtl { "YesAndRightToLeft" } else { "No" };
    let mut marks = String::new();
    for idx in (0..count).step_by(4) {
        let ch = idx / 4 + 1;
        let kind = if idx == 0 {
            r#" Type="FrontCover""#
        } else {
            ""
        };
        marks.push_str(&format!(
            "    <Page Image=\"{idx}\"{kind} Bookmark=\"Chapter {ch}\" />\n"
        ));
    }
    format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <ComicInfo>\n\
           <Title>{escaped}</Title>\n\
           <Writer>Mareader Studio</Writer>\n\
           <Manga>{manga}</Manga>\n\
           <Pages>\n{marks}  </Pages>\n\
         </ComicInfo>\n"
    )
}

fn panel_png(index: usize, total: usize) -> Vec<u8> {
    let (w, h) = (320u32, 480u32);
    let mut img = RgbaImage::from_pixel(w, h, Rgba([248, 245, 238, 255]));
    let accent = match index % 4 {
        0 => [44, 82, 130, 255],
        1 => [148, 66, 52, 255],
        2 => [47, 108, 92, 255],
        _ => [112, 74, 136, 255],
    };
    let ink = Rgba([28, 28, 32, 255]);
    let tone = Rgba(accent);

    // Draw two crisp framed comic panels with distinct proportions per page.
    let split_y = 180 + ((index * 29) % 100) as u32;
    fill_box(&mut img, 20, 20, w - 20, split_y, tone);
    stroke_box(&mut img, 20, 20, w - 20, split_y, 3, ink);
    fill_box(
        &mut img,
        20,
        split_y + 14,
        w - 20,
        h - 28,
        Rgba([234, 229, 218, 255]),
    );
    stroke_box(&mut img, 20, split_y + 14, w - 20, h - 28, 3, ink);

    // Speech-balloon card in upper panel and progress bar along bottom margin.
    fill_box(&mut img, 42, 42, 196, 98, Rgba([255, 255, 255, 255]));
    stroke_box(&mut img, 42, 42, 196, 98, 2, ink);
    let bar_w = (((index + 1) as u32 * (w - 40)) / total.max(1) as u32).max(6);
    fill_box(&mut img, 20, h - 16, 20 + bar_w, h - 10, tone);

    let mut out = Vec::new();
    let _ = img.write_to(&mut Cursor::new(&mut out), ImageFormat::Png);
    out
}

fn fill_box(img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, px: Rgba<u8>) {
    for y in y0..y1.min(img.height()) {
        for x in x0..x1.min(img.width()) {
            img.put_pixel(x, y, px);
        }
    }
}

fn stroke_box(img: &mut RgbaImage, x0: u32, y0: u32, x1: u32, y1: u32, t: u32, px: Rgba<u8>) {
    fill_box(img, x0, y0, x1, y0 + t, px);
    fill_box(img, x0, y1.saturating_sub(t), x1, y1, px);
    fill_box(img, x0, y0, x0 + t, y1, px);
    fill_box(img, x1.saturating_sub(t), y0, x1, y1, px);
}
