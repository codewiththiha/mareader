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
    stroke_width: Option<f32>,
    same_effect_colour: bool,
    near_white: bool,
    unknown_paper: bool,
}

fn page_bytes(light_ground: bool, near_white: bool) -> Vec<u8> {
    RgbaImage::from_fn(64, 64, |x, y| {
        let glyph = (28..36).contains(&x) && (16..48).contains(&y);
        let value = match (light_ground, glyph) {
            (true, true) | (false, false) => 5,
            (true, false) | (false, true) => 250,
        };
        let value = if near_white && light_ground && value == 250 {
            if x == 8 && y == 8 { 255 } else { 253 }
        } else {
            value
        };
        image::Rgba([value, value, value, 255])
    })
    .into_raw()
}

fn tone(stroke_width: f32, same_effect_colour: bool) -> PageTone {
    let stroke = if same_effect_colour {
        [1.0, 0.0, 0.0, stroke_width]
    } else {
        [0.0, 1.0, 0.0, stroke_width]
    };
    PageTone {
        blend: Some(Blend::Multiply),
        paper: [1.0; 3],
        backdrop: true,
        shadow: [1.0, 0.0, 0.0],
        stroke,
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
            let dark_page = page_bytes(false, false);
            let light_page = page_bytes(true, self.near_white);
            let Some(dark) = gpu.upload_px(64, 64, &dark_page, None) else {
                return;
            };
            let Some(light) = gpu.upload_px(64, 64, &light_page, None) else {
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
        let sheet_tone = tone(4.0, self.same_effect_colour);
        let page_tone = tone(self.stroke_width.unwrap_or(4.0), self.same_effect_colour);
        let mut sheet = Quad::backdrop(sheet_rect, 0.0, sheet_tone, anchor);
        sheet.backdrop = Some(Arc::clone(backdrop));
        let mut quads = vec![sheet];
        for (row, light_ground) in [false, true].into_iter().enumerate() {
            let page = if light_ground { light } else { dark };
            for (col, mode) in MODES.into_iter().enumerate() {
                let rect = page_rect(row, col);
                let mut quad = Quad::page(
                    (rect, rect),
                    Some(Arc::clone(page)),
                    page_tone,
                    Anchor::page(rect, PAGE),
                );
                quad.backdrop = Some(Arc::clone(backdrop));
                let paper = if light_ground { 1.0 } else { 0.0 };
                let tolerance = 0.24 + mode.band() * 4.0;
                quad.knock = [
                    paper,
                    paper,
                    paper,
                    if self.unknown_paper {
                        -tolerance
                    } else {
                        tolerance
                    },
                ];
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

fn changed_between(a: &RgbaImage, a_rect: Rect, b: &RgbaImage, b_rect: Rect, ppp: f32) -> usize {
    let mut changed = 0;
    for y in 0..PAGE as u32 {
        for x in 0..PAGE as u32 {
            let at = egui::vec2(x as f32, y as f32);
            if distance(pixel(a, a_rect, at, ppp), pixel(b, b_rect, at, ppp)) > 8 {
                changed += 1;
            }
        }
    }
    changed
}

fn capture_with_near_white(
    stroke_width: f32,
    same_effect_colour: bool,
    near_white: bool,
    unknown_paper: bool,
) -> Result<RgbaImage, String> {
    let mut h = Harness::builder()
        .with_size(egui::vec2(COLS as f32 * CELL, ROWS as f32 * CELL))
        .with_pixels_per_point(1.0)
        .wgpu()
        .build_eframe(move |_| KnockoutApp {
            stroke_width: Some(stroke_width),
            same_effect_colour,
            near_white,
            unknown_paper,
            ..KnockoutApp::default()
        });
    h.run_steps(3);
    h.render()
}

fn capture(stroke_width: f32, same_effect_colour: bool) -> Result<RgbaImage, String> {
    capture_with_near_white(stroke_width, same_effect_colour, false, false)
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
        let shadow_changed = changed_between(&image, shadow, &image, none, ppp);
        let stroke_changed = changed_between(&image, stroke, &image, none, ppp);
        assert!(shadow_changed > 4, "row {row}: polarity has no shadow");
        assert!(stroke_changed > 4, "row {row}: polarity has no stroke");
    }
    Ok(())
}

#[test]
fn near_white_scan_paper_does_not_become_light_ink() -> Result<(), String> {
    for unknown_paper in [false, true] {
        let image = capture_with_near_white(4.0, false, true, unknown_paper)?;
        let ppp = image.width() as f32 / (COLS as f32 * CELL);
        let sheet = pixel(&image, page_rect(0, 0), egui::vec2(-3.0, -3.0), ppp);
        for row in 0..ROWS {
            for col in 0..COLS {
                let rect = page_rect(row, col);
                let paper = pixel(&image, rect, egui::vec2(8.0, 8.0), ppp);
                let ink = pixel(&image, rect, egui::vec2(32.0, 32.0), ppp);
                assert!(
                    distance(paper, sheet) <= 12,
                    "unknown={unknown_paper} row {row} mode {col}: scan paper stayed opaque: {paper:?} vs {sheet:?}"
                );
                assert!(
                    distance(ink, sheet) > 40,
                    "unknown={unknown_paper} row {row} mode {col}: glyph disappeared: {ink:?} vs {sheet:?}"
                );
            }
        }
    }
    Ok(())
}

#[test]
fn effects_have_distinct_geometry_and_respond_to_width() -> Result<(), String> {
    let same = capture(4.0, true)?;
    let narrow = capture(1.0, true)?;
    let wide = capture(16.0, true)?;
    let ppp = same.width() as f32 / (COLS as f32 * CELL);
    for row in 0..ROWS {
        let shadow = page_rect(row, 1);
        let stroke = page_rect(row, 2);
        let none = page_rect(row, 3);
        let distinct = changed_between(&same, shadow, &same, stroke, ppp);
        assert!(
            distinct > 4,
            "row {row}: Shadow and Stroke have identical geometry"
        );
        let changed = changed_between(&narrow, stroke, &wide, stroke, ppp);
        assert!(
            changed > 4,
            "row {row}: stroke widths 1 and 16 are identical"
        );
        let visible = changed_between(&wide, stroke, &wide, none, ppp);
        assert!(visible > 4, "row {row}: the 16 px stroke is not visible");
    }
    Ok(())
}
