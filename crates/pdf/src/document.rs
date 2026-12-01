//! One opened PDF: its pages' sizes up front, rasters on demand.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;

use hayro::hayro_interpret::{
    Context, InterpreterCache, InterpreterSettings, TransformExt as _, interpret_page,
};
use hayro::hayro_syntax::Pdf;
use hayro::kurbo::{Affine, Rect};
use hayro::vello_cpu::color::palette::css::WHITE;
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
    pub fn render(&self, page: usize, scale: f32) -> Result<Raster, RenderError> {
        self.session().render(page, scale)
    }

    /// Tile `col`, `row` of `page` split at `scale`; see [`crate::Tiling`].
    pub fn render_tile(
        &self,
        page: usize,
        scale: f32,
        col: u32,
        row: u32,
    ) -> Result<Raster, RenderError> {
        self.session().render_tile(page, scale, col, row)
    }

    /// Box `at` of page `page`, `side` pixels on its long edge at most.
    pub fn render_region(&self, page: usize, at: Bounds, side: u32) -> Result<Raster, RenderError> {
        self.session().render_region(page, at, side)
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
            render_annotations: false,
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
    ) -> Result<Raster, RenderError> {
        let page = self
            .pdf
            .pages()
            .get(page)
            .ok_or(RenderError::NoPage(page))?;
        let settings = PixmapSettings {
            x_scale: scale,
            y_scale: scale,
            bg_color: WHITE,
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
            target_init: TargetInit::Clear(WHITE),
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
mod tests;
