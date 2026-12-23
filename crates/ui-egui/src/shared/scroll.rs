//! Shared egui scroll-area and viewport edge fades.
//!
//! Scroll bars everywhere are the theme's (`theme::apply` floating style):
//! surfaces never override `spacing.scroll` or bar visibility per pane.

use egui::{Color32, Mesh, Rect, Shape, Ui, pos2, vec2};

/// Builds a vertical colour gradient mesh from `top` to `bottom` over `rect`.
pub fn vertical_fade_mesh(rect: Rect, top: Color32, bottom: Color32) -> Mesh {
    let mut mesh = Mesh::default();
    mesh.colored_vertex(rect.left_top(), top);
    mesh.colored_vertex(rect.right_top(), top);
    mesh.colored_vertex(rect.left_bottom(), bottom);
    mesh.colored_vertex(rect.right_bottom(), bottom);
    mesh.add_triangle(0, 1, 2);
    mesh.add_triangle(1, 3, 2);
    mesh
}

/// Returns top/bottom edge fade shapes for a clipped `window`.
pub fn edge_fade_shapes(
    window: Rect,
    show_top: bool,
    show_bottom: bool,
    reach: f32,
    fill: Color32,
) -> Vec<Shape> {
    let clear = fill.gamma_multiply(0.0);
    let mut out = Vec::new();
    if show_top {
        let top = Rect::from_min_size(window.min, vec2(window.width(), reach));
        out.push(Shape::mesh(vertical_fade_mesh(top, fill, clear)));
    }
    if show_bottom {
        let low = pos2(window.left(), window.bottom() - reach);
        let bottom = Rect::from_min_size(low, vec2(window.width(), reach));
        out.push(Shape::mesh(vertical_fade_mesh(bottom, clear, fill)));
    }
    out
}

/// Centers `target` in the enclosing scroll area, applied on the next frame.
pub fn jump_to(ui: &Ui, target: Rect) {
    // `scroll_to_me` animates through `ScrollAnimation`, which tests freeze.
    let want = target.center().y - ui.clip_rect().center().y;
    if want.abs() <= 1.0 {
        return;
    }
    ui.data_mut(|d| {
        d.insert_temp(egui::Id::unique("meta-form-scroll").with("jump"), want);
    });
}

/// Fades `fill` over a scroll area's edges while content is cut off.
pub fn scroll_fades<R>(ui: &Ui, out: &egui::scroll_area::ScrollAreaOutput<R>, fill: Color32) {
    const FADE: f32 = 24.0;
    let rect = out.inner_rect;
    let above = out.state.clamped_offset().y;
    let below = out.content_size.y - rect.height() - above;
    let painter = ui.painter_at(rect);
    if above > 1.0 {
        let top = Rect::from_min_size(rect.min, vec2(rect.width(), FADE.min(above)));
        painter.add(vertical_fade_mesh(top, fill, Color32::TRANSPARENT));
    }
    if below > 1.0 {
        let h = FADE.min(below);
        let bottom = Rect::from_min_max(pos2(rect.left(), rect.bottom() - h), rect.max);
        painter.add(vertical_fade_mesh(bottom, Color32::TRANSPARENT, fill));
    }
}
