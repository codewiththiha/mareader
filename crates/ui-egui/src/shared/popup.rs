//! Menus that bloom out of their trigger, and shrink back on close.
//!
//! A paint-only spring ([`IntroSpec::MENU`) blooms each popup about the corner
//! nearest its trigger; the exit replays it backwards. Targets stay at rest.

use egui::{
    Context, Id, InnerResponse, LayerId, Order, Popup, Pos2, Rect, Ui, emath::TSTransform,
    layers::PaintList, pos2,
};
use mareader_choreo::{Frame, IntroSpec, intro_frame, outro_frame};

use crate::motion;

/// The clock a popup's entrance runs on, kept per popup id.
const OPENED: &str = "popup-opened-at";
/// The last resting shapes, kept so a close can replay them.
const GHOST: &str = "popup-ghost";

/// A popup's last painted shapes, replayed shrinking on close.
#[derive(Clone, Default)]
struct Ghost {
    shapes: PaintList,
    pivot: Pos2,
    closed_at: Option<f64>,
}

/// Shows `popup`, blooming it in and shrinking it back out on close.
///
/// Drop-in for `.show(body)`: painted shapes bloom about the trigger while
/// layout, focus and hit-testing stay at rest. Motion off shows it whole.
pub fn show<R>(popup: Popup<'_>, body: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
    let ctx = popup.ctx().clone();
    let id = popup.get_id();
    let anchor = popup.get_anchor_rect();
    let scale = entrance(&ctx, id);
    let shown = popup.show(body);
    let Some(inner) = shown.as_ref() else {
        // Closed: forget the entrance clock, then replay the last shapes out.
        ctx.data_mut(|d| d.remove_temp::<f64>(id.with(OPENED)));
        outro(&ctx, id);
        return None;
    };
    // Read the cursor point back: right-click stores it during `show`.
    let anchor = anchor.or_else(|| egui::Popup::position_of_id(&ctx, id).map(Rect::from_pos));
    let pivot = pivot(inner.response.rect, anchor);
    remember(&ctx, id, inner.response.layer_id, pivot);
    if scale != 1.0 {
        ctx.transform_layer_shapes(inner.response.layer_id, about(pivot, scale));
        ctx.request_repaint();
    }
    shown
}

/// The menu's scale now: a snappy spring from small to whole.
///
/// `1.0` once settled (and with motion off), so the resting menu is painted
/// exactly as authored.
fn entrance(ctx: &Context, id: Id) -> f32 {
    if !motion::enabled(ctx) {
        return 1.0;
    }
    let now = ctx.input(|i| i.time);
    let opened = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id.with(OPENED), || now));
    let elapsed = (now - opened).max(0.0) as f32;
    let (frame, settled) = intro_frame(elapsed, 0, IntroSpec::MENU);
    if settled { 1.0 } else { frame.scale[0] }
}

/// Keeps this open frame's resting shapes for the close that may follow.
fn remember(ctx: &Context, id: Id, layer: LayerId, pivot: Pos2) {
    if !motion::enabled(ctx) {
        return;
    }
    let Some(shapes) = ctx.graphics(|g| g.get(layer).cloned()) else {
        return;
    };
    let ghost = Ghost {
        shapes,
        pivot,
        closed_at: None,
    };
    ctx.data_mut(|d| d.insert_temp(id.with(GHOST), ghost));
}

/// Replays the remembered shapes shrinking and fading, then lets them go.
fn outro(ctx: &Context, id: Id) {
    let key = id.with(GHOST);
    if !motion::enabled(ctx) {
        ctx.data_mut(|d| d.remove_temp::<Ghost>(key));
        return;
    }
    let now = ctx.input(|i| i.time);
    let Some(mut ghost) = ctx.data(|d| d.get_temp::<Ghost>(key)) else {
        return;
    };
    let start = *ghost.closed_at.get_or_insert(now);
    let elapsed = (now - start).max(0.0) as f32;
    let (frame, done) = outro_frame(elapsed, 0, IntroSpec::MENU);
    if done {
        ctx.data_mut(|d| d.remove_temp::<Ghost>(key));
        return;
    }
    paint_ghost(ctx, id, &ghost.shapes, ghost.pivot, frame);
    ctx.data_mut(|d| d.insert_temp(key, ghost));
    ctx.request_repaint();
}

/// Paints the ghost on its own layer: no widgets, so nothing to hit or read.
fn paint_ghost(ctx: &Context, id: Id, shapes: &PaintList, pivot: Pos2, frame: Frame) {
    let layer = LayerId::new(Order::Foreground, id.with("popup-ghost-layer"));
    let mut painter = ctx.layer_painter(layer);
    painter.set_opacity(frame.opacity.clamp(0.0, 1.0));
    let transform = about(pivot, frame.scale[0]);
    for clipped in shapes.all_entries() {
        let mut clipped = clipped.clone();
        clipped.transform(transform);
        painter.set_clip_rect(clipped.clip_rect);
        painter.add(clipped.shape);
    }
}

/// A scale about `pivot`: the corner the menu grows from and shrinks back to.
fn about(pivot: Pos2, scale: f32) -> TSTransform {
    TSTransform::from_translation(pivot.to_vec2())
        * TSTransform::from_scaling(scale)
        * TSTransform::from_translation(-pivot.to_vec2())
}

/// The point on `menu` nearest the trigger: the corner it grows out of.
///
/// Clamping the anchor's centre into the menu lands on the edge it opened
/// against, so a flipped menu pivots on the opposite corner automatically.
fn pivot(menu: Rect, anchor: Option<Rect>) -> Pos2 {
    let Some(anchor) = anchor else {
        return menu.center();
    };
    let at = anchor.center();
    pos2(
        at.x.clamp(menu.left(), menu.right()),
        at.y.clamp(menu.top(), menu.bottom()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;

    fn menu() -> Rect {
        Rect::from_min_size(pos2(100.0, 60.0), vec2(200.0, 240.0))
    }

    #[test]
    fn a_title_bar_menu_grows_from_the_top_right_under_its_button() {
        // Button sits above the menu's right edge (BOTTOM_END alignment).
        let button = Rect::from_min_size(pos2(270.0, 20.0), vec2(30.0, 30.0));
        let p = pivot(menu(), Some(button));
        assert_eq!(p.y, menu().top(), "it pivots on the top edge");
        assert!(p.x > menu().center().x, "near the button's side: {p:?}");
    }

    #[test]
    fn a_right_click_menu_grows_from_the_cursor_corner() {
        let cursor = Rect::from_pos(pos2(100.0, 60.0));
        assert_eq!(pivot(menu(), Some(cursor)), pos2(100.0, 60.0));
        // Flipped up-left of the cursor: it pivots on the opposite corner.
        let flipped = Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 60.0));
        let cursor = Rect::from_pos(pos2(100.0, 60.0));
        assert_eq!(pivot(flipped, Some(cursor)), pos2(100.0, 60.0));
    }

    #[test]
    fn a_card_menu_drops_straight_down_from_its_top_edge() {
        // The add-books card sits above the menu, centred over its left half.
        let card = Rect::from_min_size(pos2(120.0, 0.0), vec2(60.0, 50.0));
        let p = pivot(menu(), Some(card));
        assert_eq!(p.y, menu().top(), "straight down from the top");
        assert!(p.x < menu().center().x, "over the card: {p:?}");
    }

    #[test]
    fn a_menu_that_flipped_above_pivots_on_its_bottom_edge() {
        // add_to_shelf opens upward (TOP_START): the card is below the menu.
        let card = Rect::from_min_size(pos2(120.0, 320.0), vec2(60.0, 40.0));
        let p = pivot(menu(), Some(card));
        assert_eq!(p.y, menu().bottom(), "it grows up from the bottom edge");
    }

    #[test]
    fn no_anchor_falls_back_to_the_middle() {
        assert_eq!(pivot(menu(), None), menu().center());
    }

    #[test]
    fn the_bloom_transform_holds_its_pivot_still() {
        let p = pos2(100.0, 60.0);
        let t = about(p, 0.7);
        let held = t.mul_pos(p);
        assert!(
            (held - p).length() < 1e-3,
            "the pivot never moves: {held:?}"
        );
        let corner = t.mul_pos(pos2(200.0, 60.0));
        let want = pos2(170.0, 60.0);
        assert!(
            (corner - want).length() < 1e-3,
            "it scales about it: {corner:?}"
        );
    }
}
