//! Opened comic document, tile/region rendering, cover art, and sniffing.

use std::io::Cursor;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::{
    fs::File,
    io::{BufReader, Read as _},
    path::Path,
};

use mareader_pdf::{
    Bounds, MAX_RASTER_SIDE, OutlineEntry, PageSize, Paper, Raster, RenderError, SAMPLE_SIDE,
    Tiling,
};

use crate::archive::{Backend, RawSource, SharedBytes, Stream};
use crate::cbr::is_cbr_reader;
use crate::cbz::is_cbz_stream;
use crate::info::ComicInfo;
use crate::open::OpenComic;
use crate::raster::{Frame, FrameCache, decode_frame, resample_rect};
use crate::{Kind, OpenError};

const REGION_SCALE: f32 = 8.0;

pub(crate) struct SharedComic {
    pub backend: Backend,
    pub frames: FrameCache,
}

/// An opened CBZ, CB7, or CBR comic archive; `Send + Sync` behind `Arc`.
pub struct Comic {
    pub(crate) shared: Arc<SharedComic>,
    pub(crate) sizes: Vec<PageSize>,
    pub(crate) complete: bool,
}

impl std::fmt::Debug for Comic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Comic({:?}, {} pages, complete={})",
            self.kind(),
            self.sizes.len(),
            self.complete
        )
    }
}

impl Comic {
    /// Opens a comic from memory and resolves all page sizes synchronously.
    pub fn open(bytes: Arc<Vec<u8>>) -> Result<Self, OpenError> {
        catch_unwind(AssertUnwindSafe(|| OpenComic::new(bytes, None)?.finish()))
            .unwrap_or(Err(OpenError::Invalid))
    }

    /// Streams a comic from `path` on desktop without reading the full file.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn open_path(path: &Path) -> Result<Self, OpenError> {
        catch_unwind(AssertUnwindSafe(|| {
            OpenComic::open_path(path, None)?.finish()
        }))
        .unwrap_or(Err(OpenError::Invalid))
    }

    pub fn kind(&self) -> Kind {
        self.shared.backend.kind()
    }

    pub fn page_count(&self) -> usize {
        self.sizes.len()
    }

    pub fn page_sizes(&self) -> &[PageSize] {
        &self.sizes
    }

    pub fn outline(&self) -> &[OutlineEntry] {
        self.shared.backend.outline()
    }

    pub fn raw_title(&self) -> Option<&str> {
        self.shared.backend.info().title.as_deref()
    }

    pub fn raw_author(&self) -> Option<&str> {
        self.shared.backend.info().author.as_deref()
    }

    pub fn right_to_left(&self) -> bool {
        self.shared.backend.info().right_to_left
    }

    pub fn lead(&self) -> usize {
        self.shared.backend.info().lead()
    }

    pub fn is_complete(&self) -> bool {
        self.complete
    }

    /// Drops transient decoded page frames and solid block buffers at rest.
    pub fn rest(&self) {
        self.shared.frames.clear();
        self.shared.backend.rest();
    }

    /// True when `self` and `other` view the same opened comic archive.
    pub fn same_book(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }

    /// Preserves cached page rasters when preview finishes with identical size.
    pub fn same_page(&self, page: usize, other: &Self) -> Option<usize> {
        if !self.same_book(other) {
            return None;
        }
        (self.sizes.get(page) == other.sizes.get(page)).then_some(page)
    }

    /// Renders `page` (0-based) at `scale` pixels per point.
    pub fn render(&self, page: usize, scale: f32) -> Result<Raster, RenderError> {
        let size = self.size_at(page)?;
        let scale = size.fit_scale(scale);
        let w = ((size.width * scale) as u32).max(1);
        let h = ((size.height * scale) as u32).max(1);
        self.draw_guarded(page, w, h, [0, 0, w, h])
    }

    /// Renders tile `(col, row)` of `page` split at `scale`.
    pub fn render_tile(
        &self,
        page: usize,
        scale: f32,
        col: u32,
        row: u32,
    ) -> Result<Raster, RenderError> {
        let size = self.size_at(page)?;
        let tiling = Tiling::new(size, scale);
        let rect = tiling.rect(col, row).ok_or(RenderError::Failed)?;
        self.draw_guarded(page, tiling.width, tiling.height, rect)
    }

    /// Renders region `at` of `page`, capped at `side` pixels on its long edge.
    pub fn render_region(&self, page: usize, at: Bounds, side: u32) -> Result<Raster, RenderError> {
        let size = self.size_at(page)?;
        let x0 = at.x0.clamp(0.0, size.width);
        let y0 = at.y0.clamp(0.0, size.height);
        let (w, h) = (at.x1.min(size.width) - x0, at.y1.min(size.height) - y0);
        if !(w >= 1.0 && h >= 1.0) {
            return Err(RenderError::Failed);
        }
        let scale = (side.min(MAX_RASTER_SIDE) as f32 / w.max(h)).min(REGION_SCALE);
        let full_w = ((size.width * scale).round() as u32).max(1);
        let full_h = ((size.height * scale).round() as u32).max(1);
        let rx = ((x0 * scale).round() as u32).min(full_w.saturating_sub(1));
        let ry = ((y0 * scale).round() as u32).min(full_h.saturating_sub(1));
        let rw = ((w * scale).round() as u32).clamp(1, full_w - rx);
        let rh = ((h * scale).round() as u32).clamp(1, full_h - ry);
        self.draw_guarded(page, full_w, full_h, [rx, ry, rw, rh])
    }

    /// Samples `page` at `SAMPLE_SIDE` to detect dominant paper/margin tones.
    pub fn paper(&self, page: usize) -> Result<Paper, RenderError> {
        let size = self.size_at(page)?;
        let scale = SAMPLE_SIDE / size.width.max(size.height).max(1.0);
        Ok(Paper::detect(&self.render(page, scale)?))
    }

    fn size_at(&self, page: usize) -> Result<PageSize, RenderError> {
        let Some(&size) = self.sizes.get(page) else {
            return Err(RenderError::NoPage(page));
        };
        Ok(size)
    }

    fn draw_guarded(
        &self,
        page: usize,
        full_w: u32,
        full_h: u32,
        rect: [u32; 4],
    ) -> Result<Raster, RenderError> {
        catch_unwind(AssertUnwindSafe(|| {
            let frame = self.frame_of(page)?;
            resample_rect(&frame, full_w, full_h, rect)
        }))
        .unwrap_or(Err(RenderError::Failed))
    }

    fn frame_of(&self, page: usize) -> Result<Arc<Frame>, RenderError> {
        if let Some(hit) = self.shared.frames.get(page) {
            return Ok(hit);
        }
        let encoded = self
            .shared
            .backend
            .read_page(page)
            .map_err(|_| RenderError::Failed)?;
        let frame = Arc::new(decode_frame(&encoded)?);
        self.shared.frames.insert(page, Arc::clone(&frame));
        Ok(frame)
    }
}

/// Inspects bytes to see whether they hold a CBZ, CB7, or CBR comic archive.
pub fn sniff(bytes: &[u8]) -> Option<Kind> {
    if bytes.starts_with(&[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C]) {
        return Some(Kind::Cb7);
    }
    if mareader_rar::sniff(bytes).is_some() {
        let mut cursor = Cursor::new(bytes);
        if is_cbr_reader(&mut cursor) {
            return Some(Kind::Cbr);
        }
    }
    if bytes.starts_with(b"PK\x03\x04") {
        let shared = SharedBytes(Arc::new(bytes.to_vec()));
        let mut stream = Stream::Bytes(Cursor::new(shared));
        if is_cbz_stream(&mut stream) {
            return Some(Kind::Cbz);
        }
    }
    None
}

/// Inspects a file header and archive directory without reading the whole file.
#[cfg(not(target_arch = "wasm32"))]
pub fn sniff_file(path: &Path) -> Option<Kind> {
    let mut file = File::open(path).ok()?;
    let mut magic = [0u8; 8];
    let n = file.read(&mut magic).ok()?;
    let head = magic.get(..n)?;
    if head.starts_with(&[b'7', b'z', 0xBC, 0xAF, 0x27, 0x1C]) {
        return Some(Kind::Cb7);
    }
    if maybe_cbr_head(head) {
        let reopened = File::open(path).ok()?;
        let mut reader = BufReader::with_capacity(32 * 1024, reopened);
        if is_cbr_reader(&mut reader) {
            return Some(Kind::Cbr);
        }
    }
    if head.starts_with(b"PK\x03\x04") {
        let reopened = File::open(path).ok()?;
        let mut stream = Stream::File(BufReader::with_capacity(32 * 1024, reopened));
        if is_cbz_stream(&mut stream) {
            return Some(Kind::Cbz);
        }
    }
    None
}

#[cfg(not(target_arch = "wasm32"))]
fn maybe_cbr_head(head: &[u8]) -> bool {
    head.starts_with(b"Rar!\x1a\x07") || head.starts_with(b"MZ") || head.starts_with(b"\x7fELF")
}

/// Renders only the cover page of `bytes` to fit `side` pixels.
pub fn cover(bytes: &Arc<Vec<u8>>, side: u32) -> Option<Raster> {
    catch_unwind(AssertUnwindSafe(|| {
        cover_from_source(RawSource::from_bytes(Arc::clone(bytes)), side)
    }))
    .ok()
    .flatten()
}

/// Streams only the cover page from `path` without reading other pages.
#[cfg(not(target_arch = "wasm32"))]
pub fn cover_file(path: &Path, side: u32) -> Option<Raster> {
    catch_unwind(AssertUnwindSafe(|| {
        cover_from_source(RawSource::from_path(path).ok()?, side)
    }))
    .ok()
    .flatten()
}

fn cover_from_source(source: RawSource, side: u32) -> Option<Raster> {
    let backend = Backend::open(source).ok()?;
    let page = backend
        .info()
        .front_cover
        .unwrap_or(0)
        .min(backend.page_count().saturating_sub(1));
    let encoded = backend.read_page(page).ok()?;
    let frame = decode_frame(&encoded).ok()?;
    let long = frame.width.max(frame.height).max(1);
    let scale = (side.max(1) as f32 / long as f32).min(1.0);
    let w = ((frame.width as f32 * scale).round() as u32).max(1);
    let h = ((frame.height as f32 * scale).round() as u32).max(1);
    resample_rect(&frame, w, h, [0, 0, w, h]).ok()
}

/// Reads `ComicInfo.xml` title and author without decoding any page images.
pub fn describe(bytes: &Arc<Vec<u8>>) -> Option<(Option<String>, Option<String>)> {
    catch_unwind(AssertUnwindSafe(|| {
        let backend = Backend::open(RawSource::from_bytes(Arc::clone(bytes))).ok()?;
        let info = backend.info();
        Some((info.title.clone(), info.author.clone()))
    }))
    .ok()
    .flatten()
}

/// Streams `ComicInfo.xml` title and author from `path` without reading pages.
#[cfg(not(target_arch = "wasm32"))]
pub fn describe_file(path: &Path) -> Option<(Option<String>, Option<String>)> {
    catch_unwind(AssertUnwindSafe(|| {
        let backend = Backend::open(RawSource::from_path(path).ok()?).ok()?;
        let info = backend.info();
        Some((info.title.clone(), info.author.clone()))
    }))
    .ok()
    .flatten()
}

/// The series `bytes` belongs to: its name, number and count as written.
pub fn series_of(bytes: &Arc<Vec<u8>>) -> Option<(String, Option<String>, Option<String>)> {
    catch_unwind(AssertUnwindSafe(|| {
        let backend = Backend::open(RawSource::from_bytes(Arc::clone(bytes))).ok()?;
        series_of_info(backend.info())
    }))
    .ok()
    .flatten()
}

/// The series the file at `path` belongs to, without reading pages.
#[cfg(not(target_arch = "wasm32"))]
pub fn series_of_file(path: &Path) -> Option<(String, Option<String>, Option<String>)> {
    catch_unwind(AssertUnwindSafe(|| {
        let backend = Backend::open(RawSource::from_path(path).ok()?).ok()?;
        series_of_info(backend.info())
    }))
    .ok()
    .flatten()
}

fn series_of_info(info: &ComicInfo) -> Option<(String, Option<String>, Option<String>)> {
    let name = info.series.clone()?;
    Some((name, info.number.clone(), info.count.clone()))
}
