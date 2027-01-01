//! One opened PDF: its pages' sizes up front, rasters on demand.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use hayro::hayro_interpret::{
    Context, InterpreterCache, InterpreterSettings, RenderContent, TransformExt as _,
    interpret_page,
};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{Affine, Rect};
use hayro::vello_cpu::color::palette::css::{TRANSPARENT, WHITE};
use hayro::vello_cpu::color::{AlphaColor, Srgb};
use hayro::vello_cpu::{Pixmap, RasterizerSettings, RenderContext, Resources, TargetInit};
use hayro::{PixmapSettings, RenderCache, RenderSettings};

use crate::cache::finish;
use crate::check;
pub use crate::check::OpenError;
use crate::dest::{self, PageIds, Targets};
use crate::links;
use crate::outline::{self, OutlineEntry};
use crate::strings::decode_text;
use crate::text::{Bounds, Collector, PageText, TextLayer};

/// More pages than this is treated as a broken file.
pub const MAX_PAGES: usize = 100_000;
/// A raster's longest side; larger pages render at a lower scale.
pub const MAX_RASTER_SIDE: u32 = 4096;
/// A raster's pixel count, so a long strip can't take 4096².
pub const MAX_RASTER_PIXELS: u64 = 4096 * 4096;

/// What a page render clears to before drawing.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Clear {
    /// White paper under the ink.
    #[default]
    Opaque,
    /// Nothing painted: glyphs arrive as premultiplied alpha.
    Transparent,
}

impl Clear {
    fn color(self) -> AlphaColor<Srgb> {
        match self {
            Clear::Opaque => WHITE,
            Clear::Transparent => TRANSPARENT,
        }
    }
}
/// A region is drawn no larger than this many pixels per point.
pub(crate) const REGION_SCALE: f32 = 8.0;

/// PDF user space allows at most 14,400 points a side.
const MAX_PAGE_PT: f32 = 14_400.0;
/// US Letter, for pages whose boxes are unusable.
const FALLBACK: PageSize = PageSize {
    width: 612.0,
    height: 792.0,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum RenderError {
    #[error("there is no page {0}")]
    NoPage(usize),
    #[error("the page couldn't be drawn")]
    Failed,
}

/// A page's size in points, its rotation applied.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PageSize {
    pub width: f32,
    pub height: f32,
}

impl PageSize {
    /// `scale`, lowered so the page's raster fits the size caps.
    pub fn fit_scale(self, scale: f32) -> f32 {
        fit_scale(self, scale)
    }

    pub(crate) fn sane(width: f32, height: f32) -> Self {
        let ok = |v: f32| v.is_finite() && v >= 1.0;
        if ok(width) && ok(height) {
            Self {
                width: width.min(MAX_PAGE_PT),
                height: height.min(MAX_PAGE_PT),
            }
        } else {
            FALLBACK
        }
    }
}

/// Premultiplied RGBA8, `width × height`, opaque white under the page.
#[derive(Clone, PartialEq, Eq)]
pub struct Raster {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for Raster {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Raster({}×{})", self.width, self.height)
    }
}

impl Raster {
    pub fn bytes(&self) -> usize {
        self.pixels.len()
    }
}

/// An open PDF. `Send + Sync`: workers share one through an `Arc`.
pub struct Document {
    pdf: Pdf,
    cut_short: bool,
    sizes: Vec<PageSize>,
    title: Option<String>,
    author: Option<String>,
    outline: Vec<OutlineEntry>,
    page_ids: PageIds,
}

impl std::fmt::Debug for Document {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Document({} pages)", self.sizes.len())
    }
}

impl Document {
    /// Parses the file and measures every page; never panics.
    pub fn open(bytes: Arc<Vec<u8>>) -> Result<Self, OpenError> {
        catch_unwind(AssertUnwindSafe(|| Self::parse(bytes))).unwrap_or(Err(OpenError::Damaged))
    }

    fn parse(bytes: Arc<Vec<u8>>) -> Result<Self, OpenError> {
        let cut_short = check::cut_short(&bytes);
        let pdf = Pdf::new(Arc::clone(&bytes)).map_err(|e| check::diagnose(&bytes, &e))?;
        let pages = pdf.pages();
        if pages.is_empty() && cut_short {
            return Err(OpenError::CutShort);
        }
        if pages.is_empty() {
            return Err(OpenError::NoPages);
        }
        if pages.len() > MAX_PAGES {
            return Err(OpenError::TooManyPages);
        }
        let sizes = pages
            .iter()
            .map(|p| {
                let (w, h) = p.render_dimensions();
                PageSize::sane(w, h)
            })
            .collect();
        let title = pdf.metadata().title.as_deref().map(decode_text);
        let author = pdf.metadata().author.as_deref().map(decode_text);
        let page_ids = dest::page_ids(&pdf);
        let outline = outline::read(&pdf, &page_ids);
        Ok(Self {
            pdf,
            cut_short,
            sizes,
            title,
            author,
            outline,
            page_ids,
        })
    }

    /// Opened, but with no end marker: pages may be missing.
    pub fn cut_short(&self) -> bool {
        self.cut_short
    }

    pub fn page_count(&self) -> usize {
        self.sizes.len()
    }

    pub fn page_sizes(&self) -> &[PageSize] {
        &self.sizes
    }

    /// Chapters in reading order; empty when the file has none.
    pub fn outline(&self) -> &[OutlineEntry] {
        &self.outline
    }

    /// The `/Title` as written; see `display_name` for what to show.
    pub fn raw_title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The `/Author` as written, if any.
    pub fn raw_author(&self) -> Option<&str> {
        self.author.as_deref()
    }

    /// The scale `render` really uses: `scale`, lowered to fit the caps.
    pub fn fitted_scale(&self, page: usize, scale: f32) -> Option<f32> {
        let size = self.sizes.get(page)?;
        Some(fit_scale(*size, scale))
    }

    /// Opens a reusable render and text cache bound to this document.
    pub fn session(&self) -> crate::cache::RenderSession<'_> {
        crate::cache::RenderSession::new(self)
    }

    pub(crate) fn size_at(&self, page: usize) -> Result<PageSize, RenderError> {
        self.sizes
            .get(page)
            .copied()
            .ok_or(RenderError::NoPage(page))
    }

    /// Draws page `page` (0-based) at `scale` pixels per point.
    pub fn render(&self, page: usize, scale: f32, clear: Clear) -> Result<Raster, RenderError> {
        self.session().render(page, scale, clear)
    }

    /// Tile `col`, `row` of `page` split at `scale`; see [`crate::Tiling`].
    pub fn render_tile(
        &self,
        page: usize,
        scale: f32,
        col: u32,
        row: u32,
        clear: Clear,
    ) -> Result<Raster, RenderError> {
        self.session().render_tile(page, scale, col, row, clear)
    }

    /// Box `at` of page `page`, `side` pixels on its long edge at most.
    pub fn render_region(
        &self,
        page: usize,
        at: Bounds,
        side: u32,
        clear: Clear,
    ) -> Result<Raster, RenderError> {
        self.session().render_region(page, at, side, clear)
    }

    /// Page `page`'s characters and links; never panics.
    pub fn text_layer(&self, page: usize) -> Result<TextLayer, RenderError> {
        self.session().text_layer(page)
    }

    pub(crate) fn read_layer_with<'a>(
        &'a self,
        index: usize,
        cache: &InterpreterCache<'a>,
    ) -> Result<TextLayer, RenderError> {
        let pages = self.pdf.pages();
        let page = pages.get(index).ok_or(RenderError::NoPage(index))?;
        let (w, h) = page.render_dimensions();
        // Form fields draw their values, but pdf.js doesn't select them.
        let settings = InterpreterSettings {
            render_content: RenderContent::PAGE,
            ..InterpreterSettings::default()
        };
        let start = page.initial_transform(true).to_kurbo();
        let bbox = Rect::new(0.0, 0.0, f64::from(w), f64::from(h));
        let mut cx = Context::new(start, bbox, cache, page.xref(), settings);
        let mut collector = Collector::default();
        interpret_page(page, &mut cx, &mut collector);
        let links = Targets::new(&self.pdf, &self.page_ids)
            .map(|t| links::read(page, index, &t))
            .unwrap_or_default();
        Ok(TextLayer {
            text: PageText::beside(collector.glyphs, &collector.figures),
            links,
            places: Vec::new(),
            figures: collector.figures,
            tables: Vec::new(),
            passages: Vec::new(),
        })
    }

    pub(crate) fn raster_with<'a>(
        &'a self,
        page: usize,
        scale: f32,
        cache: &RenderCache<'a>,
        clear: Clear,
    ) -> Result<Raster, RenderError> {
        let page = self
            .pdf
            .pages()
            .get(page)
            .ok_or(RenderError::NoPage(page))?;
        let settings = PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: clear.color(),
        };
        let interpreter = InterpreterSettings::default();
        let pixmap = hayro::render(
            page,
            cache,
            &interpreter,
            &RenderSettings::default(),
            &settings,
        );
        finish(pixmap)
    }

    /// hayro's `render`, shifted so the tile's corner is the origin.
    pub(crate) fn tile_with<'a>(
        &'a self,
        page: usize,
        scale: f32,
        [x, y, w, h]: [u32; 4],
        cache: &RenderCache<'a>,
        clear: Clear,
    ) -> Result<Raster, RenderError> {
        let page = self
            .pdf
            .pages()
            .get(page)
            .ok_or(RenderError::NoPage(page))?;
        let (Ok(w), Ok(h)) = (u16::try_from(w), u16::try_from(h)) else {
            return Err(RenderError::Failed);
        };
        let mut ctx = RenderContext::new(w, h);
        let shift = Affine::translate((-f64::from(x), -f64::from(y)));
        let transform =
            shift * Affine::scale(f64::from(scale)) * page.initial_transform(true).to_kurbo();
        let interpreter = InterpreterSettings::default();
        let settings = RenderSettings::default();
        hayro::render_into(page, cache, &interpreter, &settings, &mut ctx, transform);
        ctx.flush();
        let mut pixmap = Pixmap::new(w, h);
        let raster = RasterizerSettings {
            target_init: TargetInit::Clear(clear.color()),
            ..Default::default()
        };
        ctx.render_with(&mut pixmap, &mut Resources::default(), raster);
        finish(pixmap)
    }
}

/// Lowers `scale` until the raster fits the side and pixel caps.
fn fit_scale(size: PageSize, scale: f32) -> f32 {
    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let side = MAX_RASTER_SIDE as f32 / size.width.max(size.height);
    let area = (MAX_RASTER_PIXELS as f32 / (size.width * size.height)).sqrt();
    scale.min(side).min(area).max(1.0 / 64.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample;
    use crate::tiles::Tiling;

    type Out = Result<(), Box<dyn std::error::Error>>;

    fn sample_doc(pages: usize) -> Result<Document, OpenError> {
        Document::open(Arc::new(sample::pdf(pages, "Sample")))
    }

    fn image_only_pdf() -> Vec<u8> {
        const WIDTH: usize = 1263;
        const HEIGHT: usize = 16;
        let mut image = format!(
            "<< /Type /XObject /Subtype /Image /Width {WIDTH} /Height {HEIGHT} \
             /ColorSpace /DeviceGray /BitsPerComponent 8 /Length {} >>\nstream\n",
            WIDTH * HEIGHT
        )
        .into_bytes();
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                image.push(((x * 17 + (x / 31) * 29 + y * 3) & 255) as u8);
            }
        }
        image.extend_from_slice(b"\nendstream");
        let content = b"q 303.12 0 0 488.5 0 0 cm /Im0 Do Q\n";
        let mut content_object = format!("<< /Length {} >>\nstream\n", content.len()).into_bytes();
        content_object.extend_from_slice(content);
        content_object.extend_from_slice(b"endstream");
        let objects = [
            b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 303.12 488.5] \
              /Resources << /XObject << /Im0 4 0 R >> >> /Contents 5 0 R >>"
                .to_vec(),
            image,
            content_object,
        ];
        let mut pdf = b"%PDF-1.4\n".to_vec();
        let mut offsets = Vec::with_capacity(objects.len());
        for (index, object) in objects.iter().enumerate() {
            offsets.push(pdf.len());
            pdf.extend_from_slice(format!("{} 0 obj\n", index + 1).as_bytes());
            pdf.extend_from_slice(object);
            pdf.extend_from_slice(b"\nendobj\n");
        }
        let xref = pdf.len();
        pdf.extend_from_slice(
            format!("xref\n0 {}\n0000000000 65535 f \n", objects.len() + 1).as_bytes(),
        );
        for offset in offsets {
            pdf.extend_from_slice(format!("{offset:010} 00000 n \n").as_bytes());
        }
        pdf.extend_from_slice(
            format!(
                "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n",
                objects.len() + 1
            )
            .as_bytes(),
        );
        pdf
    }

    #[test]
    fn a_figures_page_paints_its_picture_cells() -> Out {
        let doc = Document::open(Arc::new(sample::figures(2, "Figures")))?;
        for clear in [Clear::Opaque, Clear::Transparent] {
            let r = doc.render(0, 1.0, clear)?;
            // Cell centres in pixmap px; figure box y flipped.
            let cell = |col: u32, row: u32| -> [u8; 4] {
                let x = 72 + col * 60 + 30;
                let y = 792 - (360 - row * 40 - 20);
                let i = (y * r.width + x) as usize * 4;
                r.pixels[i..i + 4].try_into().unwrap()
            };
            let near = |got: [u8; 4], want: [u8; 3]| {
                got[..3].iter().zip(want).all(|(g, w)| g.abs_diff(w) <= 8)
            };
            assert!(
                near(cell(0, 0), [40, 40, 180]),
                "{clear:?} first cell must be its dark blue"
            );
            assert!(
                near(cell(3, 3), [220, 220, 180]),
                "{clear:?} last cell must be its pale corner"
            );
            assert_eq!(cell(1, 1)[3], 255, "{clear:?} picture cells are opaque");
        }
        Ok(())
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
        let r = sample_doc(2)?.render(1, 0.5, Clear::Opaque)?;
        assert_eq!((r.width, r.height), (306, 396));
        assert_eq!(r.bytes(), 306 * 396 * 4);
        assert!(dark(&r), "the page has text");
        assert!(r.pixels.as_chunks::<4>().0.iter().all(|p| p[3] == 255));
        Ok(())
    }

    #[test]
    fn huge_scales_stay_under_the_caps() -> Out {
        let doc = sample_doc(1)?;
        let r = doc.render(0, 1000.0, Clear::Opaque)?;
        assert!(r.width.max(r.height) <= MAX_RASTER_SIDE);
        assert!(u64::from(r.width) * u64::from(r.height) <= MAX_RASTER_PIXELS);
        for bad in [f32::NAN, -1.0, 0.0, f32::INFINITY] {
            assert!(doc.render(0, bad, Clear::Opaque).is_ok());
        }
        Ok(())
    }

    #[test]
    fn a_tile_matches_its_part_of_the_whole_page() -> Out {
        let doc = sample_doc(1)?;
        let whole = doc.render(0, 2.0, Clear::Opaque)?;
        let tiling = Tiling::new(doc.page_sizes()[0], 2.0);
        assert_eq!((tiling.width, tiling.height), (whole.width, whole.height));
        let [x, y, w, h] = tiling.rect(1, 1).ok_or("no tile")?;
        let tile = doc.render_tile(0, 2.0, 1, 1, Clear::Opaque)?;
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
            dark(&doc.render_tile(0, 2.0, 0, 0, Clear::Opaque)?),
            "the title's tile has ink"
        );
        assert!(doc.render_tile(0, 2.0, 2, 0, Clear::Opaque).is_err());
        Ok(())
    }

    #[test]
    fn image_tiles_match_the_whole_page_exactly() -> Out {
        let doc = Document::open(Arc::new(image_only_pdf()))?;
        let whole = doc.render(0, 4.0, Clear::Opaque)?;
        let tiling = Tiling::new(doc.page_sizes()[0], 4.0);
        for row in 0..tiling.rows() {
            for col in 0..tiling.cols() {
                let [x, y, w, h] = tiling.rect(col, row).ok_or("missing tile")?;
                let tile = doc.render_tile(0, 4.0, col, row, Clear::Opaque)?;
                assert_eq!((tile.width, tile.height), (w, h));
                for yy in 0..h {
                    for xx in 0..w {
                        let a = ((yy * tile.width + xx) * 4) as usize;
                        let b = (((y + yy) * whole.width + x + xx) * 4) as usize;
                        assert_eq!(
                            &tile.pixels[a..a + 4],
                            &whole.pixels[b..b + 4],
                            "tile {col},{row} pixel {xx},{yy}"
                        );
                    }
                }
            }
        }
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
        assert_eq!(
            sample_doc(1)?.render(5, 1.0, Clear::Opaque),
            Err(RenderError::NoPage(5))
        );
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
                    let _ = doc.render(0, 0.25, Clear::Opaque);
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
        let raster = doc.render_region(0, found, 4096, Clear::Opaque)?;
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
        assert!(
            doc.render_region(0, off, 4096, Clear::Opaque).is_err(),
            "off the page"
        );
        Ok(())
    }
}
