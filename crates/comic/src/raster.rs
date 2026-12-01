//! Decoded RGBA8 page cache and direct sub-rectangle area/bilinear resampler.

use std::collections::VecDeque;
use std::io::Cursor;
use std::sync::{Arc, Mutex, PoisonError};

use image::{ImageReader, Limits};
use mareader_pdf::{Raster, RenderError};

use crate::exif::{apply_orientation, orientation};
use crate::{MAX_IMAGE_PIXELS, MAX_IMAGE_SIDE};

/// Maximum decoded frames retained per open comic (avoids tile re-decodes).
const MAX_CACHED_FRAMES: usize = 4;
/// Maximum total decoded RGBA8 bytes retained per open comic (96 MiB).
const MAX_FRAME_CACHE_BYTES: usize = 96 << 20;
const MAX_DECODE_ALLOC: u64 = 512 << 20;

/// One decoded comic page composited as opaque premultiplied RGBA8 over white.
pub(crate) struct Frame {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

/// Bounded LRU cache of decoded comic pages shared across tile worker bursts.
#[derive(Default)]
pub(crate) struct FrameCache {
    entries: Mutex<Inner>,
}

#[derive(Default)]
struct Inner {
    items: VecDeque<(usize, Arc<Frame>)>,
    bytes: usize,
}

impl FrameCache {
    pub(crate) fn get(&self, page: usize) -> Option<Arc<Frame>> {
        let mut g = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        let pos = g.items.iter().position(|(p, _)| *p == page)?;
        let item = g.items.remove(pos)?;
        let frame = Arc::clone(&item.1);
        g.items.push_back(item);
        Some(frame)
    }

    pub(crate) fn insert(&self, page: usize, frame: Arc<Frame>) {
        let len = frame.pixels.len();
        if len > MAX_FRAME_CACHE_BYTES {
            return;
        }
        let mut g = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(pos) = g.items.iter().position(|(p, _)| *p == page)
            && let Some((_, old)) = g.items.remove(pos)
        {
            g.bytes = g.bytes.saturating_sub(old.pixels.len());
        }
        g.bytes += len;
        g.items.push_back((page, frame));
        while g.items.len() > MAX_CACHED_FRAMES || g.bytes > MAX_FRAME_CACHE_BYTES {
            let Some((_, old)) = g.items.pop_front() else {
                g.bytes = 0;
                break;
            };
            g.bytes = g.bytes.saturating_sub(old.pixels.len());
        }
    }

    pub(crate) fn clear(&self) {
        let mut g = self.entries.lock().unwrap_or_else(PoisonError::into_inner);
        g.items.clear();
        g.items.shrink_to_fit();
        g.bytes = 0;
    }
}

/// Decodes raw image bytes with magic-byte sniffing, limits, and EXIF rotation.
pub(crate) fn decode_frame(bytes: &[u8]) -> Result<Frame, RenderError> {
    let orient = orientation(bytes);
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|_| RenderError::Failed)?;
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_IMAGE_SIDE);
    limits.max_image_height = Some(MAX_IMAGE_SIDE);
    limits.max_alloc = Some(MAX_DECODE_ALLOC);
    reader.limits(limits);

    let decoded = reader.decode().map_err(|_| RenderError::Failed)?;
    let oriented = apply_orientation(decoded, orient);
    let rgba = oriented.into_rgba8();
    let (width, height) = (rgba.width(), rgba.height());
    if width == 0 || height == 0 || u64::from(width) * u64::from(height) > MAX_IMAGE_PIXELS {
        return Err(RenderError::Failed);
    }
    let mut pixels = rgba.into_raw();
    premultiply_over_white(&mut pixels);
    Ok(Frame {
        width,
        height,
        pixels,
    })
}

fn premultiply_over_white(pixels: &mut [u8]) {
    let (chunks, _) = pixels.as_chunks_mut::<4>();
    for [r, g, b, a_byte] in chunks {
        let a = u16::from(*a_byte);
        if a == 255 {
            continue;
        }
        let blend = |c: u8| ((u16::from(c) * a + 255 * (255 - a) + 127) / 255) as u8;
        *r = blend(*r);
        *g = blend(*g);
        *b = blend(*b);
        *a_byte = 255;
    }
}

/// Resamples `rect = [rx, ry, rw, rh]` inside a `full_w × full_h` page.
pub(crate) fn resample_rect(
    frame: &Frame,
    full_w: u32,
    full_h: u32,
    rect: [u32; 4],
) -> Result<Raster, RenderError> {
    let [rx, ry, rw, rh] = rect;
    if rw == 0 || rh == 0 || full_w == 0 || full_h == 0 {
        return Err(RenderError::Failed);
    }
    if rx.saturating_add(rw) > full_w || ry.saturating_add(rh) > full_h {
        return Err(RenderError::Failed);
    }
    if full_w == frame.width
        && full_h == frame.height
        && rx == 0
        && ry == 0
        && rw == full_w
        && rh == full_h
    {
        return Ok(Raster {
            width: rw,
            height: rh,
            pixels: frame.pixels.clone(),
        });
    }
    if full_w < frame.width || full_h < frame.height {
        Ok(box_downsample_rect(frame, full_w, full_h, rect))
    } else {
        Ok(bilinear_rect(frame, full_w, full_h, rect))
    }
}

/// Anti-aliased box filter for downscaled fits, thumbnails, and paper samples.
fn box_downsample_rect(
    frame: &Frame,
    full_w: u32,
    full_h: u32,
    [rx, ry, rw, rh]: [u32; 4],
) -> Raster {
    let (sw, sh) = (u64::from(frame.width), u64::from(frame.height));
    let (fw, fh) = (u64::from(full_w), u64::from(full_h));
    let row_stride = frame.width as usize * 4;
    let mut out = vec![255u8; rw as usize * rh as usize * 4];

    let x_spans: Vec<(usize, usize, usize)> = (0..rw)
        .map(|dx| {
            let gx = u64::from(rx + dx);
            let x0 = ((gx * sw) / fw) as usize;
            let x1 = (((gx + 1) * sw).div_ceil(fw) as usize).clamp(x0 + 1, frame.width as usize);
            let step = ((x1 - x0) / 8).max(1);
            (x0, x1, step)
        })
        .collect();

    for dy in 0..rh {
        let gy = u64::from(ry + dy);
        let y0 = ((gy * sh) / fh) as usize;
        let y1 = (((gy + 1) * sh).div_ceil(fh) as usize).clamp(y0 + 1, frame.height as usize);
        let y_step = ((y1 - y0) / 8).max(1);
        let dst_row = dy as usize * rw as usize * 4;

        for (dx, &(x0, x1, x_step)) in x_spans.iter().enumerate() {
            let (mut sr, mut sg, mut sb, mut count) = (0u32, 0u32, 0u32, 0u32);
            let mut sy = y0;
            while sy < y1 {
                let base = sy * row_stride;
                let mut sx = x0;
                while sx < x1 {
                    if let Some(px) = frame.pixels.get(base + sx * 4..base + sx * 4 + 3) {
                        sr += u32::from(px.first().copied().unwrap_or(255));
                        sg += u32::from(px.get(1).copied().unwrap_or(255));
                        sb += u32::from(px.get(2).copied().unwrap_or(255));
                        count += 1;
                    }
                    sx += x_step;
                }
                sy += y_step;
            }
            if count > 0
                && let Some(dst) = out.get_mut(dst_row + dx * 4..dst_row + dx * 4 + 4)
            {
                let half = count / 2;
                if let [r, g, b, a] = dst {
                    *r = ((sr + half) / count) as u8;
                    *g = ((sg + half) / count) as u8;
                    *b = ((sb + half) / count) as u8;
                    *a = 255;
                }
            }
        }
    }

    Raster {
        width: rw,
        height: rh,
        pixels: out,
    }
}

/// Fixed-point bilinear filter for 1:1 crops and deep-zoom tiles.
fn bilinear_rect(frame: &Frame, full_w: u32, full_h: u32, [rx, ry, rw, rh]: [u32; 4]) -> Raster {
    let (sw, sh) = (u64::from(frame.width), u64::from(frame.height));
    let (fw, fh) = (u64::from(full_w), u64::from(full_h));
    let max_x = frame.width.saturating_sub(1) as usize;
    let max_y = frame.height.saturating_sub(1) as usize;
    let stride = frame.width as usize * 4;
    let mut out = vec![255u8; rw as usize * rh as usize * 4];

    let x_map: Vec<(usize, usize, u32)> = (0..rw)
        .map(|dx| {
            let num = (2 * u64::from(rx + dx) + 1) * sw * 128;
            let fp = (num / fw).saturating_sub(128);
            let x0 = ((fp >> 8) as usize).min(max_x);
            let x1 = (x0 + 1).min(max_x);
            let fx = (fp & 255) as u32;
            (x0, x1, fx)
        })
        .collect();

    for dy in 0..rh {
        let num = (2 * u64::from(ry + dy) + 1) * sh * 128;
        let fp = (num / fh).saturating_sub(128);
        let y0 = ((fp >> 8) as usize).min(max_y);
        let y1 = (y0 + 1).min(max_y);
        let fy = (fp & 255) as u32;
        let wy0 = 256 - fy;
        let r0 = y0 * stride;
        let r1 = y1 * stride;
        let dst_row = dy as usize * rw as usize * 4;

        for (dx, &(x0, x1, fx)) in x_map.iter().enumerate() {
            let wx0 = 256 - fx;
            let [r00, g00, b00] = sample_rgb(&frame.pixels, r0 + x0 * 4);
            let [r10, g10, b10] = sample_rgb(&frame.pixels, r0 + x1 * 4);
            let [r01, g01, b01] = sample_rgb(&frame.pixels, r1 + x0 * 4);
            let [r11, g11, b11] = sample_rgb(&frame.pixels, r1 + x1 * 4);
            if let Some([r, g, b, a]) = out.get_mut(dst_row + dx * 4..dst_row + dx * 4 + 4) {
                *r = bilerp(r00, r10, r01, r11, wx0, fx, wy0, fy);
                *g = bilerp(g00, g10, g01, g11, wx0, fx, wy0, fy);
                *b = bilerp(b00, b10, b01, b11, wx0, fx, wy0, fy);
                *a = 255;
            }
        }
    }

    Raster {
        width: rw,
        height: rh,
        pixels: out,
    }
}

fn sample_rgb(pixels: &[u8], off: usize) -> [u32; 3] {
    match pixels.get(off..off + 3) {
        Some(&[r, g, b]) => [u32::from(r), u32::from(g), u32::from(b)],
        _ => [255, 255, 255],
    }
}

#[allow(clippy::too_many_arguments)]
fn bilerp(c00: u32, c10: u32, c01: u32, c11: u32, wx0: u32, wx1: u32, wy0: u32, wy1: u32) -> u8 {
    let top = c00 * wx0 + c10 * wx1;
    let bot = c01 * wx0 + c11 * wx1;
    ((top * wy0 + bot * wy1 + 32_768) >> 16) as u8
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quadrant_frame() -> Frame {
        let (width, height) = (8u32, 8u32);
        let mut pixels = Vec::with_capacity(8 * 8 * 4);
        for y in 0..height {
            for x in 0..width {
                let rgba = match (x >= 4, y >= 4) {
                    (false, false) => [220, 30, 30, 255],
                    (true, false) => [30, 200, 60, 255],
                    (false, true) => [30, 80, 220, 255],
                    (true, true) => [240, 210, 40, 255],
                };
                pixels.extend_from_slice(&rgba);
            }
        }
        Frame {
            width,
            height,
            pixels,
        }
    }

    fn px(r: &Raster, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * r.width + x) * 4) as usize;
        [
            r.pixels.get(i).copied().unwrap_or(0),
            r.pixels.get(i + 1).copied().unwrap_or(0),
            r.pixels.get(i + 2).copied().unwrap_or(0),
            r.pixels.get(i + 3).copied().unwrap_or(0),
        ]
    }

    #[test]
    fn resample_preserves_all_four_quadrants_across_downscale_and_upscale() {
        let frame = quadrant_frame();
        for side in [4u32, 8, 16, 24] {
            let out =
                resample_rect(&frame, side, side, [0, 0, side, side]).unwrap_or_else(|_| Raster {
                    width: 0,
                    height: 0,
                    pixels: Vec::new(),
                });
            let end = side - 1;
            assert_eq!(px(&out, 0, 0), [220, 30, 30, 255]);
            assert_eq!(px(&out, end, 0), [30, 200, 60, 255]);
            assert_eq!(px(&out, 0, end), [30, 80, 220, 255]);
            assert_eq!(px(&out, end, end), [240, 210, 40, 255]);
        }
        let br_tile = resample_rect(&frame, 32, 32, [16, 16, 16, 16]).unwrap_or_else(|_| Raster {
            width: 0,
            height: 0,
            pixels: Vec::new(),
        });
        assert_eq!(px(&br_tile, 15, 15), [240, 210, 40, 255]);
    }
}
