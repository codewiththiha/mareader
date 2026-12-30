//! Shared egui scroll-area and viewport edge fades.
//!
//! Scroll bars everywhere are the theme's (`theme::apply` floating style):
//! surfaces never override `spacing.scroll` or bar visibility per pane.

use egui::{Align, Color32, Layout, Mesh, Rect, ScrollArea, Shape, Ui, UiBuilder, pos2, vec2};

/// Available height for a menu body above its pinned footer.
pub fn menu_body_height(
    ui: &Ui,
    footer: f32,
    min_height: f32,
    max_height: f32,
    foot_margin: f32,
) -> f32 {
    let room = ui.ctx().content_rect().bottom() - ui.cursor().top() - foot_margin;
    (room - footer).clamp(min_height, max_height)
}

/// One capped vertical menu body, shrink-wrapped when its content fits.
pub fn menu_body_scroll<R>(
    ui: &mut Ui,
    id_salt: impl egui::AsIdSalt,
    max_height: f32,
    reset: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    menu_body_scroll_impl(
        ui,
        id_salt,
        max_height,
        reset,
        egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded,
        body,
    )
}

/// Appearance keeps its gutter present while a colour wheel changes the body height.
pub fn appearance_menu_body_scroll<R>(
    ui: &mut Ui,
    id_salt: impl egui::AsIdSalt,
    max_height: f32,
    reset: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    menu_body_scroll_impl(
        ui,
        id_salt,
        max_height,
        reset,
        egui::scroll_area::ScrollBarVisibility::AlwaysVisible,
        body,
    )
}

fn menu_body_scroll_impl<R>(
    ui: &mut Ui,
    id_salt: impl egui::AsIdSalt,
    max_height: f32,
    reset: bool,
    visibility: egui::scroll_area::ScrollBarVisibility,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let mut area = ScrollArea::vertical()
        .id_salt(id_salt)
        .max_height(max_height)
        .min_scrolled_height(max_height)
        .auto_shrink([false, true])
        .scroll_bar_visibility(visibility);
    if reset {
        area = area.vertical_scroll_offset(0.0);
    }
    area.show(ui, body)
}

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

/// The full-width page scroll: one vertical scroll over `rect` on the
/// page layer, with the centred `column` drawn inside it.
pub fn page_scroll<R>(
    ui: &mut Ui,
    rect: Rect,
    salt: impl egui::AsIdSalt,
    column: Rect,
    fill: Color32,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    let height = rect.height();
    ui.scope_builder(
        UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Min)),
        |ui| {
            let out = ScrollArea::vertical()
                .id_salt(salt)
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    let top = ui.cursor().min.y;
                    let col = Rect::from_min_max(
                        pos2(column.left(), top),
                        pos2(column.right(), top + height),
                    );
                    let mut colui = ui.new_child(
                        UiBuilder::new()
                            .max_rect(col)
                            .layout(Layout::top_down(Align::Min)),
                    );
                    colui.set_width(colui.available_width());
                    let shown = body(&mut colui);
                    let extent = colui.min_rect();
                    ui.advance_cursor_after_rect(extent);
                    shown
                });
            scroll_fades(ui, &out, fill);
            out
        },
    )
    .inner
}

/// A measured dialog's bleed scroll: the bar rides in the dialog margin,
/// the column keeps the header's range, and only the taken height registers.
pub fn dialog_bleed_scroll<R>(
    ui: &mut Ui,
    area: ScrollArea,
    margin: f32,
    height: f32,
    body: impl FnOnce(&mut Ui) -> R,
) -> egui::scroll_area::ScrollAreaOutput<R> {
    const BAR_GAP: f32 = 2.0;
    let inner = ui.max_rect();
    let below = ui.cursor().min.y.min(inner.bottom());
    let scroll_rect = Rect::from_min_max(
        pos2(inner.left() - margin, below),
        pos2(
            inner.right() + margin - BAR_GAP,
            (below + height).min(inner.bottom().max(below)),
        ),
    );
    let mut host = ui.new_child(
        UiBuilder::new()
            .max_rect(scroll_rect)
            .layout(Layout::top_down(Align::Min)),
    );
    let out = area.show(&mut host, |ui| {
        let top = ui.cursor().min.y;
        let rect = Rect::from_min_max(
            pos2(inner.left(), top),
            pos2(inner.right(), top + scroll_rect.height()),
        );
        let mut colui = ui.new_child(
            UiBuilder::new()
                .max_rect(rect)
                .layout(Layout::top_down(Align::Min)),
        );
        colui.set_width(colui.available_width());
        let shown = body(&mut colui);
        let extent = colui.min_rect();
        ui.advance_cursor_after_rect(extent);
        shown
    });
    // Taken height: content capped at the budget rect.
    let taken = out.inner_rect.height().min(out.content_size.y);
    let bottom = (below + taken).min(scroll_rect.bottom());
    let extent = Rect::from_min_max(pos2(inner.left(), below), pos2(inner.right(), bottom));
    ui.advance_cursor_after_rect(extent);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::RawInput;

    fn body_height(rows: usize) -> f32 {
        let ctx = egui::Context::default();
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 300.0))),
            ..Default::default()
        };
        let mut height = 0.0;
        let mut output = ctx.run_ui(input, |ui| {
            let _ = menu_body_scroll(ui, "menu-body-test", 100.0, false, |ui| {
                for _ in 0..rows {
                    ui.label("row");
                }
            });
            height = ui.min_rect().height();
        });
        output.textures_delta.clear();
        height
    }

    #[test]
    fn menu_body_shrink_wraps_short_content_and_caps_long_content() {
        assert!(body_height(1) < 100.0);
        assert!((body_height(30) - 100.0).abs() < 0.1);
    }
}
