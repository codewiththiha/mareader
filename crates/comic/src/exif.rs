//! Header-only image dimension probing, EXIF orientation, and point sizing.

use image::DynamicImage;
use mareader_pdf::PageSize;

use crate::{MAX_IMAGE_PIXELS, MAX_IMAGE_SIDE};

/// Bytes read from an archive entry stream to probe dimensions and EXIF tags.
pub(crate) const PROBE_BYTES: usize = 32 * 1024;
/// Baseline 150-DPI print conversion so single and double pages share height.
const PT_PER_PX: f32 = 72.0 / 150.0;
const MAX_PAGE_PT: f32 = 14_400.0;
/// Default comic trim size (`6.625 × 10.25 in`) before a page header is probed.
pub(crate) const DEFAULT_COMIC_PAGE: PageSize = PageSize {
    width: 477.0,
    height: 738.0,
};

/// Probes rotated pixel `(width, height)` from the leading bytes of an image.
pub(crate) fn probe_dimensions(head: &[u8]) -> Option<(u32, u32)> {
    let dim = imagesize::blob_size(head).ok()?;
    let (w, h) = (
        u32::try_from(dim.width).ok()?,
        u32::try_from(dim.height).ok()?,
    );
    if w == 0 || h == 0 || w > MAX_IMAGE_SIDE || h > MAX_IMAGE_SIDE {
        return None;
    }
    if u64::from(w) * u64::from(h) > MAX_IMAGE_PIXELS {
        return None;
    }
    let orient = orientation(head);
    Some(if matches!(orient, 5..=8) {
        (h, w)
    } else {
        (w, h)
    })
}

/// Converts pixel dimensions into aspect-true PDF user-space points.
pub(crate) fn page_size(px_w: u32, px_h: u32) -> PageSize {
    if px_w == 0 || px_h == 0 {
        return DEFAULT_COMIC_PAGE;
    }
    let (mut w, mut h) = (px_w as f32 * PT_PER_PX, px_h as f32 * PT_PER_PX);
    let long = w.max(h);
    if long > MAX_PAGE_PT {
        let factor = MAX_PAGE_PT / long;
        w *= factor;
        h *= factor;
    }
    let min_side = w.min(h);
    if min_side < 1.0 && min_side > 0.0 {
        let factor = 1.0 / min_side;
        w = (w * factor).min(MAX_PAGE_PT);
        h = (h * factor).min(MAX_PAGE_PT);
    }
    PageSize {
        width: w,
        height: h,
    }
}

/// Reads EXIF orientation (`1..=8`, `1` normal) from JPEG, WebP, or TIFF bytes.
pub(crate) fn orientation(bytes: &[u8]) -> u8 {
    if bytes.starts_with(&[0xFF, 0xD8]) {
        return jpeg_orientation(bytes).unwrap_or(1);
    }
    if bytes.len() >= 12 && bytes.get(..4) == Some(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return webp_orientation(bytes).unwrap_or(1);
    }
    tiff_orientation(bytes).unwrap_or(1)
}

/// Applies EXIF orientation `1..=8` to a decoded image.
pub(crate) fn apply_orientation(img: DynamicImage, orient: u8) -> DynamicImage {
    match orient {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    }
}

fn jpeg_orientation(bytes: &[u8]) -> Option<u8> {
    let mut at = 2usize;
    while let Some(&marker_prefix) = bytes.get(at) {
        if marker_prefix != 0xFF {
            return None;
        }
        while bytes.get(at) == Some(&0xFF) {
            at += 1;
        }
        let marker = *bytes.get(at)?;
        at += 1;
        if marker == 0xD9 || marker == 0xDA {
            return None;
        }
        if marker == 0x01 || (0xD0..=0xD8).contains(&marker) {
            continue;
        }
        let seg_len = usize::from(read_u16_be(bytes, at)?);
        if seg_len < 2 {
            return None;
        }
        let payload = bytes.get(at + 2..at + seg_len)?;
        if marker == 0xE1 && payload.starts_with(b"Exif\0\0") {
            return tiff_orientation(payload.get(6..)?);
        }
        at += seg_len;
    }
    None
}

fn webp_orientation(bytes: &[u8]) -> Option<u8> {
    let mut at = 12usize;
    while at + 8 <= bytes.len() {
        let fourcc = bytes.get(at..at + 4)?;
        let size = usize::try_from(read_u32_le(bytes, at + 4)?).ok()?;
        let data_start = at + 8;
        let data_end = data_start.checked_add(size)?;
        if fourcc == b"EXIF" {
            let chunk = bytes.get(data_start..data_end.min(bytes.len()))?;
            let tiff = chunk.strip_prefix(b"Exif\0\0").unwrap_or(chunk);
            return tiff_orientation(tiff);
        }
        at = data_end.checked_add(size & 1)?;
    }
    None
}

fn tiff_orientation(tiff: &[u8]) -> Option<u8> {
    let little = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let u16_at = |off| {
        if little {
            read_u16_le(tiff, off)
        } else {
            read_u16_be(tiff, off)
        }
    };
    let u32_at = |off| {
        if little {
            read_u32_le(tiff, off)
        } else {
            read_u32_be(tiff, off)
        }
    };
    let ifd0 = usize::try_from(u32_at(4)?).ok()?;
    let entries = usize::from(u16_at(ifd0)?);
    let mut off = ifd0.checked_add(2)?;
    for _ in 0..entries.min(128) {
        let tag = u16_at(off)?;
        let fmt = u16_at(off + 2)?;
        let count = u32_at(off + 4)?;
        if tag == 0x0112 && fmt == 3 && count >= 1 {
            let val = u16_at(off + 8)?;
            if (1..=8).contains(&val) {
                return u8::try_from(val).ok();
            }
        }
        off = off.checked_add(12)?;
    }
    None
}

fn read_u16_be(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*b.get(off)?, *b.get(off + 1)?]))
}

fn read_u16_le(b: &[u8], off: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(off)?, *b.get(off + 1)?]))
}

fn read_u32_be(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *b.get(off)?,
        *b.get(off + 1)?,
        *b.get(off + 2)?,
        *b.get(off + 3)?,
    ]))
}

fn read_u32_le(b: &[u8], off: usize) -> Option<u32> {
    Some(u32::from_le_bytes([
        *b.get(off)?,
        *b.get(off + 1)?,
        *b.get(off + 2)?,
        *b.get(off + 3)?,
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn double_spread_preserves_single_page_height() {
        let single = page_size(1988, 3056);
        let spread = page_size(3976, 3056);
        assert!((single.height - spread.height).abs() < 1e-3);
        assert!((spread.width - single.width * 2.0).abs() < 1e-2);
    }

    #[test]
    fn tiff_orientation_tag_is_detected() {
        // Minimal little-endian TIFF header with 1 IFD entry: tag 0x0112 = 6.
        let tiff = [
            b'I', b'I', 0x2A, 0x00, 0x08, 0x00, 0x00, 0x00, 0x01, 0x00, 0x12, 0x01, 0x03, 0x00,
            0x01, 0x00, 0x00, 0x00, 0x06, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        ];
        assert_eq!(orientation(&tiff), 6);
    }
}
