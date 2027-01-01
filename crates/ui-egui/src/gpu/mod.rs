//! Our GPU work in egui's frame (ADR 0003): pages, the glass and grain.

mod buffers;
mod glass;
mod grain;
mod page_pass;

use std::sync::Arc;

use eframe::egui_wgpu::{self, wgpu};
use mareader_pdf::Paper;
use mareader_session::Raster;

pub use glass::{Glass, Look, MAX_SLOTS, Reach};
pub use grain::{GrainCallback, GrainPass, crawl_offset};
pub use page_pass::{Anchor, GpuPage, PagePass, PagesCallback, Quad};

/// A mostly opaque raster's own paper, without asking the document pool to
/// sample it. Transparent glyph-only pages deliberately have no such ground.
fn raster_paper(raster: &Raster) -> Option<[f32; 3]> {
    let total = raster.width as usize * raster.height as usize;
    if total == 0 || raster.pixels.len() < total * 4 {
        return None;
    }
    let opaque = raster
        .pixels
        .as_chunks::<4>()
        .0
        .iter()
        .take(total)
        .filter(|pixel| pixel[3] == 255)
        .count();
    if opaque * 2 < total {
        return None;
    }
    let paper = Paper::detect(raster);
    let colour = paper.edges.or(paper.whole)?;
    Some([
        f32::from(colour.0) / 255.0,
        f32::from(colour.1) / 255.0,
        f32::from(colour.2) / 255.0,
    ])
}

/// The renderer's device and queue, plus our pipelines for it.
#[derive(Clone, Debug)]
pub struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    pub pass: Arc<PagePass>,
    pub grain: Arc<GrainPass>,
}

impl Gpu {
    pub fn new(render: &egui_wgpu::RenderState) -> Self {
        let pass = PagePass::new(&render.device, &render.queue, render.target_format);
        Self {
            device: render.device.clone(),
            queue: render.queue.clone(),
            pass: Arc::new(pass),
            grain: Arc::new(GrainPass::new(&render.device, render.target_format)),
        }
    }

    /// A raster as a texture; none if its bytes don't fit its size.
    pub fn upload(&self, raster: &Raster) -> Option<Arc<GpuPage>> {
        let mut page = self.upload_px(raster.width, raster.height, &raster.pixels, None)?;
        if let Some(paper) = raster_paper(raster)
            && let Some(page) = Arc::get_mut(&mut page)
        {
            page.paper = Some(paper);
        }
        Some(page)
    }

    /// Straight RGBA8 bytes as a texture; none if they don't fit the size.
    /// `ground` optionally carries a blurred copy for ink sampling.
    pub fn upload_px(
        &self,
        width: u32,
        height: u32,
        pixels: &[u8],
        ground: Option<([u32; 2], &[u8])>,
    ) -> Option<Arc<GpuPage>> {
        let page = self
            .pass
            .texture(&self.device, &self.queue, width, height, pixels, ground)?;
        Some(Arc::new(page))
    }
}
