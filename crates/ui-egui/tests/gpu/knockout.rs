//! Direct page-pass coverage for both knockout polarities.

use std::sync::Arc;

use egui::{Pos2, Rect};
use egui_kittest::Harness;
use image::RgbaImage;
use mareader_appearance::{BackdropReadability, Blend, PageTone};
use mareader_ui_egui::gpu::{Anchor, Gpu, GpuPage, PagesCallback, Quad};

const CELL: f32 = 72.0;
const PAGE: f32 = 64.0;
const COLS: usize = 4;
const ROWS: usize = 2;
const MODES: [BackdropReadability; 4] = [
    BackdropReadability::Repaint,
    BackdropReadability::Shadow,
    BackdropReadability::Stroke,
    BackdropReadability::None,
];

#[derive(Default)]
struct KnockoutApp {
    gpu: Option<Gpu>,
    dark: Option<Arc<GpuPage>>,
    light: Option<Arc<GpuPage>>,
    backdrop: Option<Arc<GpuPage>>,
}

fn page_bytes(light_ground: bool) -> Vec<u8> {
    RgbaImage::from_fn(64, 64, |x, y| {
        let glyph = (28..36).contains(&x) && (16..48).contains(&y);
        let value = match (light_ground, glyph) {
            (true, true) | (false, false) => 5,
            (true, false) | (false, true) => 250,
        };
        image::Rgba([value, value, value, 255])
    })
    .into_raw()
}

fn tone() -> PageTone {
    PageTone {
        blend: Some(Blend::Multiply),
        paper: [1.0; 3],
        backdrop: true,
        shadow: [1.0, 0.0, 0.0],
        stroke: [0.0, 1.0, 0.0, 4.0],
        ..PageTone::NONE
    }
}

fn page_rect(row: usize, col: usize) -> Rect {
    Rect::from_min_size(
        Pos2::new(col as f32 * CELL + 4.0, row as f32 * CELL + 4.0),
        egui::Vec2::splat(PAGE),
    )
}

impl eframe::App for KnockoutApp {
    fn ui(&mut self, ui: &mut egui::Ui, frame: &mut eframe::Frame) {
        if self.gpu.is_none() {
            let Some(render) = frame.wgpu_render_state() else {
                return;
            };
            let gpu = Gpu::new(render);
            let backdrop_pixels = [32, 96, 192, 255].repeat(64 * 64);
            let Some(backdrop) = gpu.upload_px(64, 64, &backdrop_pixels, None) else {
                return;
            };
            let Some(dark) = gpu.upload_px(64, 64, &page_bytes(false), None) else {
                return;
            };
            let Some(light) = gpu.upload_px(64, 64, &page_bytes(true), None) else {
                return;
            };
            self.backdrop = Some(backdrop);
            self.dark = Some(dark);
            self.light = Some(light);
            self.gpu = Some(gpu);
        }
        let (Some(gpu), Some(backdrop), Some(dark), Some(light)) = (
            self.gpu.as_ref(),
            self.backdrop.as_ref(),
            self.dark.as_ref(),
            self.light.as_ref(),
        ) else {
            return;
        };

        let sheet_rect = Rect::from_min_size(
            Pos2::ZERO,
            egui::vec2(COLS as f32 * CELL, ROWS as f32 * CELL),
        );
        let anchor = Anchor {
            origin: Pos2::ZERO,
            zoom: 1.0,
        };
        let mut sheet = Quad::backdrop(sheet_rect, 0.0, tone(), anchor);
        sheet.backdrop = Some(Arc::clone(backdrop));
        let mut quads = vec![sheet];
        for (row, light_ground) in [false, true].into_iter().enumerate() {
            let page = if light_ground { light } else { dark };
            for (col, mode) in MODES.into_iter().enumerate() {
                let rect = page_rect(row, col);
                let mut quad = Quad::page(
                    (rect, rect),
                    Some(Arc::clone(page)),
                    tone(),
                    Anchor::page(rect, PAGE),
                );
                quad.backdrop = Some(Arc::clone(backdrop));
                let paper = if light_ground { 1.0 } else { 0.0 };
                quad.knock = [paper, paper, paper, 0.24 + mode.band() * 4.0];
                quads.push(quad);
            }
        }
        ui.painter()
            .add(PagesCallback::shape(gpu.pass.clone(), sheet_rect, quads));
    }
}

fn pixel(image: &RgbaImage, rect: Rect, at: egui::Vec2, ppp: f32) -> [u8; 4] {
    let at = rect.min + at;
    image.get_pixel((at.x * ppp) as u32, (at.y * ppp) as u32).0
}

fn distance(a: [u8; 4], b: [u8; 4]) -> i32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (i32::from(*x) - i32::from(y)).abs())
        .max()
        .unwrap_or(0)
}

#[test]
fn knockout_reads_both_polarities_including_shadow_and_stroke() -> Result<(), String> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(COLS as f32 * CELL, ROWS as f32 * CELL))
        .with_pixels_per_point(1.0)
        .wgpu()
        .build_eframe(|_| KnockoutApp::default());
    h.run_steps(3);
    let image = h.render()?;
    let ppp = image.width() as f32 / (COLS as f32 * CELL);
    let sheet = pixel(&image, page_rect(0, 0), egui::vec2(-3.0, -3.0), ppp);
    assert!(
        i32::from(sheet[2]) > i32::from(sheet[0]) + 30,
        "the backdrop sheet is drawn: {sheet:?}"
    );

    for row in 0..ROWS {
        for col in 0..COLS {
            let rect = page_rect(row, col);
            let ground = pixel(&image, rect, egui::vec2(8.0, 8.0), ppp);
            let ink = pixel(&image, rect, egui::vec2(32.0, 32.0), ppp);
            assert!(
                distance(ground, sheet) <= 12,
                "row {row} mode {col}: paper did not reveal the backdrop: {ground:?} vs {sheet:?}"
            );
            assert!(
                distance(ink, sheet) > 40,
                "row {row} mode {col}: glyph disappeared into the backdrop: {ink:?} vs {sheet:?}"
            );
        }
        let none = page_rect(row, 3);
        let shadow = page_rect(row, 1);
        let stroke = page_rect(row, 2);
        // Compare effects at the same local pixel coordinates.
        let effect = |effect: Rect| {
            let mut changed = 0;
            for y in 0..PAGE as u32 {
                for x in 0..PAGE as u32 {
                    let at = egui::vec2(x as f32, y as f32);
                    if distance(pixel(&image, effect, at, ppp), pixel(&image, none, at, ppp)) > 8 {
                        changed += 1;
                    }
                }
            }
            changed
        };
        assert!(effect(shadow) > 4, "row {row}: polarity has no shadow");
        assert!(effect(stroke) > 4, "row {row}: polarity has no stroke");
    }
    Ok(())
}
