//! Shared resize edges and cursors for frameless viewports and floating cards.

use egui::viewport::ResizeDirection;
use egui::{Context, CursorIcon, Id, Rect, Sense, Ui, Vec2, ViewportCommand, pos2};

/// The grab band along each window edge, in points.
pub const EDGE: f32 = 5.0;

/// Eight cardinal and diagonal resize axes `(dx, dy)` in `-1..=1`.
pub const SIDES: [(i8, i8); 8] = [
    (-1, 0),
    (1, 0),
    (0, -1),
    (0, 1),
    (-1, -1),
    (1, -1),
    (-1, 1),
    (1, 1),
];

/// Which edge `pos` grabs inside a window of `size`, if any.
pub fn direction(size: egui::Vec2, pos: egui::Pos2) -> Option<ResizeDirection> {
    let (l, r) = (pos.x <= EDGE, pos.x >= size.x - EDGE);
    let (t, b) = (pos.y <= EDGE, pos.y >= size.y - EDGE);
    match (l, r, t, b) {
        (true, _, true, _) => Some(ResizeDirection::NorthWest),
        (_, true, true, _) => Some(ResizeDirection::NorthEast),
        (true, _, _, true) => Some(ResizeDirection::SouthWest),
        (_, true, _, true) => Some(ResizeDirection::SouthEast),
        (true, ..) => Some(ResizeDirection::West),
        (_, true, ..) => Some(ResizeDirection::East),
        (_, _, true, _) => Some(ResizeDirection::North),
        (.., true) => Some(ResizeDirection::South),
        _ => None,
    }
}

/// Resize cursor matching `(dx, dy)` edge signs.
pub fn cursor_for(dx: i8, dy: i8) -> CursorIcon {
    match (dx, dy) {
        (-1, -1) | (1, 1) => CursorIcon::ResizeNwSe,
        (1, -1) | (-1, 1) => CursorIcon::ResizeNeSw,
        (_, 0) => CursorIcon::ResizeHorizontal,
        _ => CursorIcon::ResizeVertical,
    }
}

fn cursor(dir: ResizeDirection) -> CursorIcon {
    match dir {
        ResizeDirection::North | ResizeDirection::South => cursor_for(0, 1),
        ResizeDirection::East | ResizeDirection::West => cursor_for(1, 0),
        ResizeDirection::NorthWest | ResizeDirection::SouthEast => cursor_for(1, 1),
        ResizeDirection::NorthEast | ResizeDirection::SouthWest => cursor_for(1, -1),
    }
}

/// Hit-test strip of thickness `grip` inside `r` along `(dx, dy)`.
pub fn band(r: Rect, grip: f32, dx: i8, dy: i8) -> Rect {
    let span = |d: i8, lo: f32, hi: f32| match d {
        -1 => (lo, lo + grip),
        1 => (hi - grip, hi),
        _ => (lo + grip, hi - grip),
    };
    let (x0, x1) = span(dx, r.left(), r.right());
    let (y0, y1) = span(dy, r.top(), r.bottom());
    Rect::from_min_max(pos2(x0, y0), pos2(x1, y1))
}

/// Eight-way resize bands on a floating rect; returns `(released, dragging)`.
pub fn rect_edges(
    ui: &Ui,
    salt: &'static str,
    bounds: Rect,
    grip: f32,
    mut on_drag: impl FnMut(i8, i8, Vec2),
) -> (bool, bool) {
    let mut released = false;
    let mut dragging = false;
    for (i, (dx, dy)) in SIDES.into_iter().enumerate() {
        let zone = band(bounds, grip, dx, dy);
        let resp = ui.interact(zone, Id::new((salt, i)), Sense::drag());
        if resp.hovered() || resp.dragged_by(egui::PointerButton::Primary) {
            ui.ctx().set_cursor_icon(cursor_for(dx, dy));
        }
        if resp.dragged_by(egui::PointerButton::Primary) {
            on_drag(dx, dy, resp.drag_delta());
            dragging = true;
        }
        released |= resp.drag_stopped_by(egui::PointerButton::Primary);
    }
    (released, dragging)
}

/// Call before laying out widgets so the edge wins the press.
pub fn edges(ctx: &Context, enabled: bool) {
    let maximized = ctx.input(|i| i.viewport().maximized.unwrap_or(false));
    if !enabled || maximized {
        return;
    }
    let size = ctx.content_rect().size();
    let Some(dir) = ctx.pointer_hover_pos().and_then(|p| direction(size, p)) else {
        return;
    };
    ctx.set_cursor_icon(cursor(dir));
    if ctx.input(|i| i.pointer.primary_pressed()) {
        ctx.send_viewport_cmd(ViewportCommand::BeginResize(dir));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{pos2, vec2};

    #[test]
    fn corners_win_over_edges_and_the_middle_is_free() {
        let s = vec2(800.0, 600.0);
        assert_eq!(
            direction(s, pos2(1.0, 1.0)),
            Some(ResizeDirection::NorthWest)
        );
        assert_eq!(
            direction(s, pos2(799.0, 599.0)),
            Some(ResizeDirection::SouthEast)
        );
        assert_eq!(direction(s, pos2(400.0, 2.0)), Some(ResizeDirection::North));
        assert_eq!(direction(s, pos2(2.0, 300.0)), Some(ResizeDirection::West));
        assert_eq!(direction(s, pos2(400.0, 300.0)), None);
        let r = Rect::from_min_size(pos2(10.0, 20.0), vec2(100.0, 80.0));
        assert_eq!(band(r, 6.0, -1, 0).width(), 6.0);
        assert_eq!(cursor_for(-1, -1), CursorIcon::ResizeNwSe);
    }
}
