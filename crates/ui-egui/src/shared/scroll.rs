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

/// Keep Appearance's gutter present during colour-wheel height changes.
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
        .id_salt(&id_salt)
        .max_height(max_height)
        .min_scrolled_height(max_height)
        .auto_shrink([false, true])
        .scroll_bar_visibility(visibility);
    if reset {
        area = area.vertical_scroll_offset(0.0);
    }
    area = apply_keyboard_scroll(ui, &id_salt, area, false);
    let out = area.show(ui, body);
    sync_keyboard_scroll(ui, &id_salt, &out);
    out
}

/// Reads keyboard scroll step (j/k, arrows, page keys, space) for a surface.
pub fn keyboard_scroll_delta(ui: &Ui, is_modal: bool) -> f32 {
    let ctx = ui.ctx();
    if ctx.text_edit_focused() || ctx.memory(|m| m.focused().is_some()) {
        return 0.0;
    }
    if !is_modal && !ui.rect_contains_pointer(ui.max_rect()) {
        return 0.0;
    }
    let mut delta = 0.0;
    ctx.input_mut(|i| {
        if i.consume_key(egui::Modifiers::NONE, egui::Key::J)
            || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown)
        {
            delta += 48.0;
        }
        if i.consume_key(egui::Modifiers::NONE, egui::Key::K)
            || i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp)
        {
            delta -= 48.0;
        }
        if i.consume_key(egui::Modifiers::NONE, egui::Key::PageDown)
            || i.consume_key(egui::Modifiers::NONE, egui::Key::Space)
        {
            delta += 240.0;
        }
        if i.consume_key(egui::Modifiers::NONE, egui::Key::PageUp)
            || i.consume_key(egui::Modifiers::SHIFT, egui::Key::Space)
        {
            delta -= 240.0;
        }
        if i.consume_key(egui::Modifiers::NONE, egui::Key::Home) {
            delta = -f32::INFINITY;
        }
        if i.consume_key(egui::Modifiers::NONE, egui::Key::End) {
            delta = f32::INFINITY;
        }
    });
    if delta != 0.0 {
        ctx.request_repaint();
    }
    delta
}

/// Applies keyboard scrolling (j/k, arrows, page keys) to a scroll area.
pub fn apply_keyboard_scroll(
    ui: &Ui,
    id_salt: impl egui::AsIdSalt,
    area: ScrollArea,
    is_modal: bool,
) -> ScrollArea {
    let delta = keyboard_scroll_delta(ui, is_modal);
    let id = ui.make_persistent_id(id_salt);
    let key = id.with("kb-scroll-y");
    let prev: Option<f32> = ui.data(|d| d.get_temp(key));
    if delta != 0.0 {
        let current = prev.unwrap_or(0.0);
        let next = if delta.is_infinite() {
            if delta < 0.0 { 0.0 } else { f32::MAX / 2.0 }
        } else {
            (current + delta).max(0.0)
        };
        ui.data_mut(|d| d.insert_temp(key, next));
        area.vertical_scroll_offset(next)
    } else {
        area
    }
}

/// Remembers the clamped scroll offset for keyboard scrolling continuity.
pub fn sync_keyboard_scroll<R>(
    ui: &Ui,
    id_salt: impl egui::AsIdSalt,
    out: &egui::scroll_area::ScrollAreaOutput<R>,
) {
    let id = ui.make_persistent_id(id_salt);
    let key = id.with("kb-scroll-y");
    ui.data_mut(|d| d.insert_temp(key, out.state.clamped_offset().y));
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
    let salt = "dialog-bleed-scroll";
    let area = apply_keyboard_scroll(&host, salt, area, true);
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
    sync_keyboard_scroll(&host, salt, &out);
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

    #[test]
    fn modal_keyboard_scroll_steps_without_hover() {
        let ctx = egui::Context::default();
        let input = RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::J,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut delta = 0.0;
        let mut output = ctx.run_ui(input, |ui| {
            delta = keyboard_scroll_delta(ui, true);
        });
        output.textures_delta.clear();
        assert_eq!(delta, 48.0);
    }

    #[test]
    fn menu_keyboard_scroll_requires_hover() {
        let ctx = egui::Context::default();
        let input = RawInput {
            events: vec![egui::Event::Key {
                key: egui::Key::K,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            ..Default::default()
        };
        let mut delta = 0.0;
        let mut output = ctx.run_ui(input, |ui| {
            delta = keyboard_scroll_delta(ui, false);
        });
        output.textures_delta.clear();
        assert_eq!(delta, 0.0);
    }
}
