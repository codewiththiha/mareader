//! Menus that bloom out of their trigger, and shrink back on close.
//!
//! A paint-only bloom ([`IntroSpec::MENU`]) fades and grows each popup about
//! the corner nearest its trigger; a close unwinds it from where it reached.

use egui::{
    Context, Id, InnerResponse, LayerId, Order, Popup, Pos2, Rect, Ui, emath::TSTransform,
    layers::PaintList, pos2,
};
use mareader_choreo::{Frame, IntroSpec, Reverse, intro_frame, outro_frame_from};

use crate::motion;

/// The clock a popup's entrance runs on, kept per popup id.
const OPENED: &str = "popup-opened-at";
/// The last resting shapes, kept so a close can replay them.
const GHOST: &str = "popup-ghost";
/// Which skip-on-stack menu holds the floor, shared by all of them.
const STACK: &str = "popup-stack-holder";

/// A popup's last painted shapes, replayed shrinking on close.
#[derive(Clone, Default)]
struct Ghost {
    shapes: PaintList,
    pivot: Pos2,
    closed_at: Option<f64>,
    /// The entrance seconds the close unwinds from.
    from: f32,
}

/// Shows `popup`, blooming it in and shrinking it back out on close.
///
/// Drop-in for `.show(body)`: painted shapes bloom about the trigger while
/// layout, focus and hit-testing stay at rest. Motion off shows it whole.
pub fn show<R>(popup: Popup<'_>, body: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
    show_with(popup, false, body)
}

/// Shows `popup` with skip-on-stack: the next such menu cuts this one short.
///
/// Opening another skip-on-stack menu closes this one at once, with no exit
/// to wait out. Menus shown by [`show`] keep their full exit either way.
pub fn show_skip_on_stack<R>(
    popup: Popup<'_>,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    show_with(popup, true, body)
}

/// Both entries: `stacked` only decides who may cut whom short.
fn show_with<R>(
    popup: Popup<'_>,
    stacked: bool,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    let ctx = popup.ctx().clone();
    let id = popup.get_id();
    let anchor = popup.get_anchor_rect();
    let mut sizing = false;
    let shown = popup.show(|ui| {
        sizing = ui.is_sizing_pass();
        body(ui)
    });
    let Some(inner) = shown.as_ref() else {
        closed(&ctx, id, stacked);
        return None;
    };
    if stacked {
        claim_stack(&ctx, id);
    }
    // Read the cursor point back: right-click stores it during `show`.
    let anchor = anchor.or_else(|| egui::Popup::position_of_id(&ctx, id).map(Rect::from_pos));
    let pivot = pivot(inner.response.rect, anchor);
    remember(&ctx, id, inner.response.layer_id, pivot);
    // egui measures a new popup invisibly; the clock starts when it is seen.
    if sizing {
        return shown;
    }
    let frame = entrance(&ctx, id);
    if frame != Frame::IDENTITY {
        paint_bloom(&ctx, id, inner.response.layer_id, pivot, frame);
        ctx.request_repaint();
    }
    shown
}

/// The menu's entrance frame now: small and faint, growing to whole.
///
/// [`Frame::IDENTITY`] once settled (and with motion off), so the resting menu
/// is painted exactly as authored.
fn entrance(ctx: &Context, id: Id) -> Frame {
    if !motion::enabled(ctx) {
        return Frame::IDENTITY;
    }
    let now = ctx.input(|i| i.time);
    resume(ctx, id, now);
    let opened = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id.with(OPENED), || now));
    let elapsed = (now - opened).max(0.0) as f32;
    let (frame, settled) = intro_frame(elapsed, 0, IntroSpec::MENU);
    if settled { Frame::IDENTITY } else { frame }
}

/// Repaints the menu faded and scaled, so the card fades with its contents.
///
/// The shapes move to the motion layer and the live layer is emptied: widgets,
/// focus and hit-testing stay at rest while only the paint animates.
fn paint_bloom(ctx: &Context, id: Id, layer: LayerId, pivot: Pos2, frame: Frame) {
    let Some(shapes) = ctx.graphics(|g| g.get(layer).cloned()) else {
        return;
    };
    ctx.graphics_mut(|g| {
        if let Some(list) = g.get_mut(layer) {
            *list = PaintList::default();
        }
    });
    paint_ghost(ctx, id, &shapes, pivot, frame);
}

/// Re-opening mid-exit picks the entrance up where the exit had reached.
fn resume(ctx: &Context, id: Id, now: f64) {
    let key = id.with(GHOST);
    let Some(ghost) = ctx.data(|d| d.get_temp::<Ghost>(key)) else {
        return;
    };
    let Some(start) = ghost.closed_at else {
        return;
    };
    let elapsed = (now - start).max(0.0) as f32;
    let at = Reverse::default().source_time(elapsed, ghost.from, ghost.from);
    ctx.data_mut(|d| {
        d.insert_temp(id.with(OPENED), now - f64::from(at));
        d.remove_temp::<Ghost>(key);
    });
    clear_ghost_layer(ctx, id);
}

/// How far the entrance had got when the menu closed.
fn progress(ctx: &Context, id: Id, now: f64) -> f32 {
    let span = IntroSpec::MENU.total_span(1);
    let Some(opened) = ctx.data(|d| d.get_temp::<f64>(id.with(OPENED))) else {
        return span;
    };
    ((now - opened).max(0.0) as f32).min(span)
}

/// A close: unwind from the progress reached, unless a stack mate took over.
fn closed(ctx: &Context, id: Id, stacked: bool) {
    let now = ctx.input(|i| i.time);
    let from = progress(ctx, id, now);
    ctx.data_mut(|d| d.remove_temp::<f64>(id.with(OPENED)));
    if stacked && taken_over(ctx, id) {
        forget(ctx, id);
        return;
    }
    outro(ctx, id, from);
}

/// Claims the floor, cutting the previous holder short with no exit.
fn claim_stack(ctx: &Context, id: Id) {
    let key = Id::new(STACK);
    let previous = ctx.data(|d| d.get_temp::<Option<Id>>(key)).flatten();
    if let Some(previous) = previous.filter(|p| *p != id) {
        Popup::close_id(ctx, previous);
        forget(ctx, previous);
    }
    ctx.data_mut(|d| d.insert_temp(key, Some(id)));
}

/// Whether another skip-on-stack menu has the floor.
fn taken_over(ctx: &Context, id: Id) -> bool {
    let holder = ctx
        .data(|d| d.get_temp::<Option<Id>>(Id::new(STACK)))
        .flatten();
    holder.is_some_and(|holder| holder != id)
}

/// Drops every trace of a menu: its clock, its ghost, and any painted exit.
fn forget(ctx: &Context, id: Id) {
    ctx.data_mut(|d| {
        d.remove_temp::<f64>(id.with(OPENED));
        d.remove_temp::<Ghost>(id.with(GHOST));
    });
    clear_ghost_layer(ctx, id);
}

/// Empties the motion layer, so a cut-short menu leaves nothing on screen.
fn clear_ghost_layer(ctx: &Context, id: Id) {
    ctx.graphics_mut(|g| {
        if let Some(list) = g.get_mut(ghost_layer(id)) {
            *list = PaintList::default();
        }
    });
}

/// The layer a menu's paint-only motion draws on: bloom and exit alike.
fn ghost_layer(id: Id) -> LayerId {
    LayerId::new(Order::Foreground, id.with("popup-ghost-layer"))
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
        from: IntroSpec::MENU.total_span(1),
    };
    ctx.data_mut(|d| d.insert_temp(id.with(GHOST), ghost));
}

/// Replays the remembered shapes shrinking and fading, then lets them go.
fn outro(ctx: &Context, id: Id, from: f32) {
    let key = id.with(GHOST);
    if !motion::enabled(ctx) {
        ctx.data_mut(|d| d.remove_temp::<Ghost>(key));
        return;
    }
    let now = ctx.input(|i| i.time);
    let Some(mut ghost) = ctx.data(|d| d.get_temp::<Ghost>(key)) else {
        return;
    };
    if ghost.closed_at.is_none() {
        ghost.closed_at = Some(now);
        ghost.from = from;
    }
    let start = ghost.closed_at.unwrap_or(now);
    let elapsed = (now - start).max(0.0) as f32;
    let spec = IntroSpec::MENU;
    let (frame, done) = outro_frame_from(elapsed, 0, spec, ghost.from, Reverse::default());
    if done {
        ctx.data_mut(|d| d.remove_temp::<Ghost>(key));
        return;
    }
    paint_ghost(ctx, id, &ghost.shapes, ghost.pivot, frame);
    ctx.data_mut(|d| d.insert_temp(key, ghost));
    ctx.request_repaint();
}

/// Paints shapes on the motion layer: no widgets, so nothing to hit or read.
fn paint_ghost(ctx: &Context, id: Id, shapes: &PaintList, pivot: Pos2, frame: Frame) {
    let mut painter = ctx.layer_painter(ghost_layer(id));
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
    use egui::{Color32, Shape, vec2};

    fn menu() -> Rect {
        Rect::from_min_size(pos2(100.0, 60.0), vec2(200.0, 240.0))
    }

    /// Runs `f` inside a frame stamped `time`, so the clocks advance.
    fn at<R>(ctx: &Context, time: f64, mut f: impl FnMut() -> R) -> R {
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut out = None;
        let mut full = ctx.run_ui(input, |_| out = Some(f()));
        full.textures_delta.clear();
        out.expect("the frame ran the closure")
    }

    /// A live layer with one shape, so `remember` has something to keep.
    fn painted(ctx: &Context, id: Id) -> LayerId {
        let layer = LayerId::new(Order::Foreground, id.with("live"));
        ctx.layer_painter(layer)
            .rect_filled(menu(), 0.0, Color32::WHITE);
        layer
    }

    fn ghost(ctx: &Context, id: Id) -> Option<Ghost> {
        ctx.data(|d| d.get_temp::<Ghost>(id.with(GHOST)))
    }

    #[test]
    fn the_bloom_paints_the_menu_faded_as_well_as_small() {
        let ctx = Context::default();
        let id = Id::new("fading-menu");
        let layer = LayerId::new(Order::Foreground, id.with("live"));
        at(&ctx, 0.0, || entrance(&ctx, id));
        // Paint and read inside one frame: egui drains layers at the pass end.
        let (frame, live_empty, cards) = at(&ctx, 0.05, || {
            ctx.layer_painter(layer)
                .rect_filled(menu(), 0.0, Color32::WHITE);
            let frame = entrance(&ctx, id);
            paint_bloom(&ctx, id, layer, menu().center(), frame);
            let live = ctx.graphics(|g| g.get(layer).cloned()).unwrap_or_default();
            let moving = ctx
                .graphics(|g| g.get(ghost_layer(id)).cloned())
                .unwrap_or_default();
            let mut cards = Vec::new();
            for clipped in moving.all_entries() {
                if let Shape::Rect(rect) = &clipped.shape {
                    cards.push((rect.fill.a(), rect.rect.width()));
                }
            }
            (frame, live.is_empty(), cards)
        });
        assert!(
            frame.opacity > 0.0 && frame.opacity < 1.0,
            "a fade: {frame:?}"
        );
        assert!(live_empty, "the live layer handed over its paint");
        assert_eq!(cards.len(), 1, "the card faded, not only its contents");
        let (alpha, width) = cards[0];
        assert!(alpha > 0 && alpha < 255, "faded, not solid: {alpha}");
        assert!(width < menu().width(), "and smaller: {width}");
    }

    #[test]
    fn a_quick_second_click_unwinds_from_where_the_bloom_got_to() {
        let ctx = Context::default();
        let id = Id::new("spam-click");
        let cut = f64::from(IntroSpec::MENU.duration) * 0.4;
        at(&ctx, 0.0, || {
            assert!(entrance(&ctx, id).scale[0] < 1.0, "the bloom is under way");
            let layer = painted(&ctx, id);
            remember(&ctx, id, layer, menu().center());
        });
        at(&ctx, cut, || {
            let reached = progress(&ctx, id, cut);
            assert!((reached - cut as f32).abs() < 1e-4, "40% in: {reached}");
            closed(&ctx, id, false);
        });
        let held = ghost(&ctx, id).expect("the exit is playing");
        assert!((held.from - cut as f32).abs() < 1e-4, "it unwinds 40%");
        assert!(!held.shapes.is_empty(), "it replays the shapes");
        // A full-span exit would still be running here; the cut one is over.
        at(&ctx, cut * 2.0 + 0.01, || closed(&ctx, id, false));
        assert!(ghost(&ctx, id).is_none(), "the short exit has finished");
    }

    #[test]
    fn re_opening_mid_exit_continues_from_the_shrunken_size() {
        let ctx = Context::default();
        let id = Id::new("reopen");
        let cut = f64::from(IntroSpec::MENU.duration) * 0.5;
        at(&ctx, 0.0, || {
            entrance(&ctx, id);
            let layer = painted(&ctx, id);
            remember(&ctx, id, layer, menu().center());
        });
        at(&ctx, cut, || closed(&ctx, id, false));
        let mid = cut + cut * 0.5;
        let (scale, was) = at(&ctx, mid, || {
            let held = ghost(&ctx, id).expect("still leaving");
            let was = Reverse::default().source_time((mid - cut) as f32, held.from, held.from);
            (entrance(&ctx, id).scale[0], was)
        });
        let (want, _) = intro_frame(was, 0, IntroSpec::MENU);
        assert!(
            (scale - want.scale[0]).abs() < 1e-4,
            "it picks up where the exit was: {scale} vs {want:?}"
        );
        assert!(
            ghost(&ctx, id).is_none(),
            "the exit gave way to the entrance"
        );
    }

    #[test]
    fn a_stack_mate_cuts_the_previous_menu_short_with_no_exit() {
        let ctx = Context::default();
        let first = Id::new("appearance");
        let second = Id::new("view-menu");
        at(&ctx, 0.0, || {
            let layer = painted(&ctx, first);
            remember(&ctx, first, layer, menu().center());
            Popup::open_id(&ctx, first);
            claim_stack(&ctx, first);
        });
        // The first menu closes on the same frame the second one opens.
        at(&ctx, 0.3, || {
            closed(&ctx, first, true);
            assert!(ghost(&ctx, first).is_some(), "it would play an exit");
            claim_stack(&ctx, second);
        });
        assert!(ghost(&ctx, first).is_none(), "the exit was cut");
        assert!(!Popup::is_id_open(&ctx, first), "the first menu shut");
        assert!(taken_over(&ctx, first), "the second holds the floor");
        assert!(!taken_over(&ctx, second), "the holder is not cut short");
        at(&ctx, 0.4, || closed(&ctx, first, true));
        assert!(ghost(&ctx, first).is_none(), "no ghost ever comes back");
    }

    #[test]
    fn a_menu_that_declares_nothing_keeps_its_full_exit() {
        let ctx = Context::default();
        let plain = Id::new("plain-menu");
        let stacked = Id::new("stacked-menu");
        at(&ctx, 0.0, || {
            let layer = painted(&ctx, plain);
            remember(&ctx, plain, layer, menu().center());
            claim_stack(&ctx, stacked);
        });
        at(&ctx, 0.3, || closed(&ctx, plain, false));
        assert!(
            ghost(&ctx, plain).is_some(),
            "an undeclared menu keeps its exit"
        );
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
