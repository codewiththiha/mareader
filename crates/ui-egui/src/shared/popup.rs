//! Popups that arrive from their trigger, and leave back into it.
//!
//! Paint-only modes ([`Look`]): a popup blooms up whole, a title-bar menu can
//! open its box instead, and a submenu does not move at all.

use egui::{
    Context, Id, InnerResponse, LayerId, Order, Popup, Pos2, Rect, Shape, Ui, emath::TSTransform,
    layers::PaintList, pos2,
};
use mareader_choreo::{Arrival, Frame, IntroSpec, exit_frame, intro_frame};

use crate::motion;
use crate::shared::popup_tuning::{self, Group};

/// How a popup arrives; the caller picks, and the close mirrors it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    /// An ordinary popup: the whole card blooms up about its corner.
    Bloom,
    /// A title-bar menu: its box opens from the corner, rows revealed inside.
    Title,
    /// A submenu: no motion at all, there when asked for and gone when not.
    Still,
}

impl Look {
    /// The entrance this mode plays: the family's bloom, or the title box.
    fn spec(self, group: Group) -> IntroSpec {
        match self {
            Look::Bloom | Look::Still => group.intro(),
            Look::Title => IntroSpec::MENU,
        }
    }
}

/// The clock a popup's entrance runs on, kept per popup id.
const OPENED: &str = "popup-opened-at";
/// The last resting shapes, kept so a close can replay them.
const GHOST: &str = "popup-ghost";
/// The stack every title-bar menu shares: one holds the floor.
const STACK: &str = "popup-stack-holder";
/// Previous menus left to play their exits where they stood, after moves.
const DETACHED: &str = "popup-detached";
/// The next detached layer's serial, so concurrent fades never share one.
const DETACHED_NEXT: &str = "popup-detached-next";
/// A leak guard on concurrent fades; human clicking never reaches it.
const MAX_DETACHED: usize = 16;

/// A popup's last painted shapes, replayed shutting on close.
#[derive(Clone)]
struct Ghost {
    shapes: PaintList,
    /// The resting box, whose far corner the bloom pulls into place.
    menu: Rect,
    pivot: Pos2,
    closed_at: Option<f64>,
    /// The entrance seconds the close fades from.
    from: f32,
    /// The mode it arrived in, so the close holds the right pose.
    look: Look,
}

impl Default for Ghost {
    fn default() -> Self {
        Self {
            shapes: PaintList::default(),
            menu: Rect::ZERO,
            pivot: Pos2::ZERO,
            closed_at: None,
            from: 0.0,
            look: Look::Bloom,
        }
    }
}

/// A replaced menu fading out where it stood, on its own paint layer.
#[derive(Clone)]
struct Detached {
    ghost: Ghost,
    layer: LayerId,
}

/// Shows `popup` as an ordinary bloom: the whole card scales up and back.
///
/// Drop-in for `.show(body)`: painted shapes bloom about the trigger while
/// layout, focus and hit-testing stay at rest. Motion off shows it whole.
pub fn show<R>(popup: Popup<'_>, body: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
    show_with(popup, None, Look::Bloom, Group::Other, body)
}

/// Shows a title-bar menu: it blooms, and the next one cuts it short.
///
/// Opening another title-bar menu closes this one at once, with no exit to
/// wait out. [`Look::Title`] opens a box instead, for a menu that wants it.
pub fn show_title_menu<R>(
    popup: Popup<'_>,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    show_with(
        popup,
        Some(Id::new(STACK)),
        Look::Bloom,
        Group::TitleBar,
        body,
    )
}

/// Shows a hover submenu: no entrance and no exit, whole on every frame.
///
/// Submenus share their enclosing menu's stack, so sweeping from one row to
/// the next replaces it at once while the menu holding them keeps its exit.
pub fn show_in_stack<R>(
    popup: Popup<'_>,
    stack: Id,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    show_with(popup, Some(stack), Look::Still, Group::Other, body)
}

/// Every entry: `stack` decides who may cut whom short, `look` how it arrives.
fn show_with<R>(
    popup: Popup<'_>,
    stack: Option<Id>,
    look: Look,
    group: Group,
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
        closed(&ctx, id, stack, look, group);
        tick_detached(&ctx, id, group);
        return None;
    };
    if let Some(stack) = stack {
        claim_stack(&ctx, id, stack);
    }
    // Read the cursor point back: right-click stores it during `show`.
    let anchor = anchor.or_else(|| egui::Popup::position_of_id(&ctx, id).map(Rect::from_pos));
    let menu = inner.response.rect;
    let pivot = pivot(menu, anchor);
    // New spot, fresh open: detach the old exit and reset the clock.
    restart_if_moved(&ctx, id, pivot, group);
    // egui measures a new popup invisibly; the clock starts when it is seen.
    if sizing {
        remember(&ctx, id, inner.response.layer_id, menu, pivot, look, group);
        return shown;
    }
    remember(&ctx, id, inner.response.layer_id, menu, pivot, look, group);
    let frame = entrance(&ctx, id, look, group);
    if frame != Frame::IDENTITY {
        let spec = popup_tuning::intro(&ctx, group, look.spec(group));
        let paint = paint_look(look, spec);
        paint_bloom(&ctx, id, inner.response.layer_id, menu, pivot, frame, paint);
        ctx.request_repaint();
    }
    tick_detached(&ctx, id, group);
    shown
}

/// The mode the paint follows: a tuned box opens, a tuned bloom scales.
fn paint_look(look: Look, spec: IntroSpec) -> Look {
    match look {
        Look::Still => Look::Still,
        _ => match spec.arrival {
            Arrival::Expand => Look::Title,
            Arrival::Scale => Look::Bloom,
        },
    }
}

/// Blooms a layer the caller already showed, for menus placed by hand.
///
/// `elapsed` is the seconds since it opened; the paint moves, the layout stays.
/// `group` names the family, so a context menu reads its own live tuning.
pub(crate) fn bloom(
    ctx: &Context,
    id: Id,
    layer: LayerId,
    menu: Rect,
    pivot: Pos2,
    elapsed: f32,
    group: Group,
) {
    if !motion::enabled(ctx) {
        return;
    }
    let look = Look::Bloom;
    restart_if_moved(ctx, id, pivot, group);
    // Keep the resting shapes so a close can fade them in place.
    remember(ctx, id, layer, menu, pivot, look, group);
    tick_detached(ctx, id, group);
    let spec = popup_tuning::intro(ctx, group, look.spec(group));
    let (frame, settled) = intro_frame(elapsed, 0, spec);
    if settled {
        return;
    }
    paint_bloom(ctx, id, layer, menu, pivot, frame, paint_look(look, spec));
    ctx.request_repaint();
}

/// Fades a hand-placed menu away once it stops being shown.
///
/// Call each frame the menu is absent; a no-op once the fade has finished.
pub(crate) fn fade_hand(ctx: &Context, id: Id, group: Group) {
    closed(ctx, id, None, Look::Bloom, group);
    tick_detached(ctx, id, group);
}

/// The menu's entrance frame now: small and faint, growing to whole.
///
/// [`Frame::IDENTITY`] once settled (and with motion off), so the resting menu
/// is painted exactly as authored.
fn entrance(ctx: &Context, id: Id, look: Look, group: Group) -> Frame {
    if look == Look::Still || !motion::enabled(ctx) {
        return Frame::IDENTITY;
    }
    let now = ctx.input(|i| i.time);
    resume(ctx, id, now);
    let opened = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id.with(OPENED), || now));
    let elapsed = (now - opened).max(0.0) as f32;
    let spec = popup_tuning::intro(ctx, group, look.spec(group));
    let (frame, settled) = intro_frame(elapsed, 0, spec);
    if settled { Frame::IDENTITY } else { frame }
}

/// Repaints the menu opening and fading, so the card moves with its contents.
///
/// The shapes move to the motion layer and the live layer is emptied: widgets,
/// focus and hit-testing stay at rest while only the paint animates.
fn paint_bloom(
    ctx: &Context,
    id: Id,
    layer: LayerId,
    menu: Rect,
    pivot: Pos2,
    frame: Frame,
    look: Look,
) {
    let Some(shapes) = ctx.graphics(|g| g.get(layer).cloned()) else {
        return;
    };
    ctx.graphics_mut(|g| {
        if let Some(list) = g.get_mut(layer) {
            *list = PaintList::default();
        }
    });
    paint_ghost(ctx, ghost_layer(id), &shapes, menu, pivot, frame, look);
}

/// Re-opening mid-exit picks the entrance up at the pose the fade holds.
fn resume(ctx: &Context, id: Id, now: f64) {
    let key = id.with(GHOST);
    let Some(ghost) = ctx.data(|d| d.get_temp::<Ghost>(key)) else {
        return;
    };
    if ghost.closed_at.is_none() {
        return;
    }
    ctx.data_mut(|d| {
        d.insert_temp(id.with(OPENED), now - f64::from(ghost.from));
        d.remove_temp::<Ghost>(key);
    });
    clear_ghost_layer(ctx, id);
}

/// How far the entrance had got when the menu closed.
fn progress(ctx: &Context, id: Id, now: f64, look: Look, group: Group) -> f32 {
    let span = popup_tuning::intro(ctx, group, look.spec(group)).total_span(1);
    let Some(opened) = ctx.data(|d| d.get_temp::<f64>(id.with(OPENED))) else {
        return span;
    };
    ((now - opened).max(0.0) as f32).min(span)
}

/// A close: fade from the pose reached, unless a stack mate took over.
fn closed(ctx: &Context, id: Id, stack: Option<Id>, look: Look, group: Group) {
    let now = ctx.input(|i| i.time);
    let from = progress(ctx, id, now, look, group);
    ctx.data_mut(|d| d.remove_temp::<f64>(id.with(OPENED)));
    if look == Look::Still || stack.is_some_and(|stack| taken_over(ctx, id, stack)) {
        forget(ctx, id);
        return;
    }
    outro(ctx, id, from, group);
}

/// Claims the floor, cutting the previous holder short with no exit.
fn claim_stack(ctx: &Context, id: Id, stack: Id) {
    let previous = ctx.data(|d| d.get_temp::<Option<Id>>(stack)).flatten();
    if let Some(previous) = previous.filter(|p| *p != id) {
        Popup::close_id(ctx, previous);
        forget(ctx, previous);
    }
    ctx.data_mut(|d| d.insert_temp(stack, Some(id)));
}

/// Whether another skip-on-stack menu has the floor.
fn taken_over(ctx: &Context, id: Id, stack: Id) -> bool {
    let holder = ctx.data(|d| d.get_temp::<Option<Id>>(stack)).flatten();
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
    clear_layer(ctx, ghost_layer(id));
}

/// Empties any paint layer, so a finished or cut motion leaves nothing behind.
fn clear_layer(ctx: &Context, layer: LayerId) {
    ctx.graphics_mut(|g| {
        if let Some(list) = g.get_mut(layer) {
            *list = PaintList::default();
        }
    });
}

/// The layer a menu's paint-only motion draws on: bloom and exit alike.
fn ghost_layer(id: Id) -> LayerId {
    LayerId::new(Order::Foreground, id.with("popup-ghost-layer"))
}

/// The layer one replaced menu plays its exit on, apart from every other.
fn detached_layer(id: Id, serial: u64) -> LayerId {
    LayerId::new(Order::Foreground, id.with(("popup-detached-layer", serial)))
}

/// Keeps this open frame's resting shapes for the close that may follow.
fn remember(
    ctx: &Context,
    id: Id,
    layer: LayerId,
    menu: Rect,
    pivot: Pos2,
    look: Look,
    group: Group,
) {
    if look == Look::Still || !motion::enabled(ctx) {
        return;
    }
    let Some(shapes) = ctx.graphics(|g| g.get(layer).cloned()) else {
        return;
    };
    let span = popup_tuning::intro(ctx, group, look.spec(group)).total_span(1);
    let ghost = Ghost {
        shapes,
        menu,
        pivot,
        closed_at: None,
        from: span,
        look,
    };
    ctx.data_mut(|d| d.insert_temp(id.with(GHOST), ghost));
}

/// Plays the remembered shapes out, then lets them go.
///
/// The exit fades in place by default; Debug may reverse it or vanish.
fn outro(ctx: &Context, id: Id, from: f32, group: Group) {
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
    let spec = popup_tuning::intro(ctx, group, ghost.look.spec(group));
    let exit = popup_tuning::exit(ctx, group, group.exit());
    let (frame, done) = exit_frame(elapsed, ghost.from, spec, exit);
    if done {
        ctx.data_mut(|d| d.remove_temp::<Ghost>(key));
        return;
    }
    paint_ghost(
        ctx,
        ghost_layer(id),
        &ghost.shapes,
        ghost.menu,
        ghost.pivot,
        frame,
        paint_look(ghost.look, spec),
    );
    ctx.data_mut(|d| d.insert_temp(key, ghost));
    ctx.request_repaint();
}

/// A re-open at a new spot restarts the intro and detaches the old exit.
///
/// Each move appends to a pool, so every rapid move keeps its own fade.
fn restart_if_moved(ctx: &Context, id: Id, pivot: Pos2, group: Group) {
    if !motion::enabled(ctx) {
        return;
    }
    let Some(old) = ctx.data(|d| d.get_temp::<Ghost>(id.with(GHOST))) else {
        return;
    };
    if (old.pivot - pivot).length() < 0.5 {
        return;
    }
    let now = ctx.input(|i| i.time);
    let ghost = match old.closed_at {
        Some(_) => old,
        None => Ghost {
            closed_at: Some(now),
            from: progress(ctx, id, now, old.look, group),
            ..old
        },
    };
    let serial = ctx.data_mut(|d| {
        let next = d.get_temp_mut_or_insert_with(id.with(DETACHED_NEXT), || 0u64);
        let serial = *next;
        *next = serial + 1;
        serial
    });
    let layer = detached_layer(id, serial);
    let dropped = ctx.data_mut(|d| {
        let mut pool = d
            .get_temp::<Vec<Detached>>(id.with(DETACHED))
            .unwrap_or_default();
        let dropped = (pool.len() >= MAX_DETACHED).then(|| pool.remove(0).layer);
        pool.push(Detached { ghost, layer });
        d.insert_temp(id.with(DETACHED), pool);
        d.remove_temp::<f64>(id.with(OPENED));
        dropped
    });
    if let Some(layer) = dropped {
        clear_layer(ctx, layer);
    }
    clear_layer(ctx, ghost_layer(id));
}

/// Advances every detached exit on its own layer, pruning the finished.
fn tick_detached(ctx: &Context, id: Id, group: Group) {
    let key = id.with(DETACHED);
    let Some(pool) = ctx.data(|d| d.get_temp::<Vec<Detached>>(key)) else {
        return;
    };
    if pool.is_empty() {
        return;
    }
    if !motion::enabled(ctx) {
        for gone in &pool {
            clear_layer(ctx, gone.layer);
        }
        ctx.data_mut(|d| d.remove_temp::<Vec<Detached>>(key));
        return;
    }
    let now = ctx.input(|i| i.time);
    let mut live = Vec::new();
    for gone in pool {
        let g = &gone.ghost;
        let elapsed = (now - g.closed_at.unwrap_or(now)).max(0.0) as f32;
        let spec = popup_tuning::intro(ctx, group, g.look.spec(group));
        let exit = popup_tuning::exit(ctx, group, group.exit());
        let (frame, done) = exit_frame(elapsed, g.from, spec, exit);
        if done {
            clear_layer(ctx, gone.layer);
            continue;
        }
        paint_ghost(
            ctx,
            gone.layer,
            &g.shapes,
            g.menu,
            g.pivot,
            frame,
            paint_look(g.look, spec),
        );
        live.push(gone);
    }
    let any = !live.is_empty();
    ctx.data_mut(|d| d.insert_temp(key, live));
    if any {
        ctx.request_repaint();
    }
}

/// Paints shapes on the motion layer: no widgets, so nothing to hit or read.
///
/// `Bloom` scales the whole card about `pivot`. `Title` opens the card's box
/// instead and reveals the contents inside it at their resting size.
fn paint_ghost(
    ctx: &Context,
    layer: LayerId,
    shapes: &PaintList,
    menu: Rect,
    pivot: Pos2,
    frame: Frame,
    look: Look,
) {
    let mut painter = ctx.layer_painter(layer);
    painter.set_opacity(frame.opacity.clamp(0.0, 1.0));
    let sweep = frame.sweep.clamp(0.0, 1.0);
    let open = opened_box(menu, pivot, sweep);
    let whole = about(pivot, frame.scale[0]);
    for clipped in shapes.all_entries() {
        let mut clipped = clipped.clone();
        match look {
            Look::Bloom => clipped.transform(whole),
            Look::Title => {
                if !open_card(&mut clipped.shape, menu, open, sweep) {
                    clipped.clip_rect = clipped.clip_rect.intersect(open);
                }
            }
            // Never reached by a still popup; at rest if it ever is.
            Look::Still => {}
        }
        painter.set_clip_rect(clipped.clip_rect);
        painter.add(clipped.shape);
    }
}

/// A scale about `pivot`: the corner an ordinary popup blooms out of.
fn about(pivot: Pos2, scale: f32) -> TSTransform {
    TSTransform::from_translation(pivot.to_vec2())
        * TSTransform::from_scaling(scale)
        * TSTransform::from_translation(-pivot.to_vec2())
}

/// The part of `menu` opened so far: `pivot` held, the far corner pulled out.
fn opened_box(menu: Rect, pivot: Pos2, sweep: f32) -> Rect {
    let reach = |to: f32, from: f32| from + (to - from) * sweep;
    Rect::from_min_max(
        pos2(reach(menu.min.x, pivot.x), reach(menu.min.y, pivot.y)),
        pos2(reach(menu.max.x, pivot.x), reach(menu.max.y, pivot.y)),
    )
}

/// Opens the card itself to `open`; false for anything the box only reveals.
fn open_card(shape: &mut Shape, menu: Rect, open: Rect, sweep: f32) -> bool {
    let Shape::Rect(card) = shape else {
        return false;
    };
    // Anything as wide and tall as the menu is its card; rows never are.
    if card.rect.width() < menu.width() - 2.0 || card.rect.height() < menu.height() - 2.0 {
        return false;
    }
    card.rect = open;
    let r = &mut card.corner_radius;
    r.nw = shrunk(r.nw, sweep);
    r.ne = shrunk(r.ne, sweep);
    r.sw = shrunk(r.sw, sweep);
    r.se = shrunk(r.se, sweep);
    true
}

/// A corner radius kept in proportion as the box opens.
fn shrunk(radius: u8, sweep: f32) -> u8 {
    (f32::from(radius) * sweep).round().clamp(0.0, 255.0) as u8
}

/// The point on `menu` nearest the trigger: the corner it grows out of.
///
/// Clamping the anchor's centre into the menu lands on the edge it opened
/// against, so a flipped menu pivots on the opposite corner automatically.
pub(crate) fn pivot(menu: Rect, anchor: Option<Rect>) -> Pos2 {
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
    use mareader_choreo::{Exit, Fade};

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

    fn detached(ctx: &Context, id: Id) -> Vec<Detached> {
        ctx.data(|d| {
            d.get_temp::<Vec<Detached>>(id.with(DETACHED))
                .unwrap_or_default()
        })
    }

    /// Opens a Bloom menu at `pivot`, settles it, and keeps its resting shapes.
    fn open_at(ctx: &Context, id: Id, pivot: Pos2, time: f64) {
        at(ctx, time, || {
            entrance(ctx, id, Look::Bloom, Group::Other);
            let layer = painted(ctx, id);
            remember(ctx, id, layer, menu(), pivot, Look::Bloom, Group::Other);
        });
    }

    #[test]
    fn the_bloom_opens_the_card_and_reveals_the_rows_inside_it() {
        let ctx = Context::default();
        let id = Id::new("opening-menu");
        let layer = LayerId::new(Order::Foreground, id.with("live"));
        let row = Rect::from_min_size(menu().min + vec2(8.0, 8.0), vec2(120.0, 24.0));
        at(&ctx, 0.0, || entrance(&ctx, id, Look::Title, Group::Other));
        // Paint and read inside one frame: egui drains layers at the pass end.
        let (frame, live_empty, cards, rows) = at(&ctx, 0.05, || {
            let painter = ctx.layer_painter(layer);
            painter.rect_filled(menu(), 8.0, Color32::WHITE);
            painter.rect_filled(row, 0.0, Color32::BLACK);
            let frame = entrance(&ctx, id, Look::Title, Group::Other);
            paint_bloom(&ctx, id, layer, menu(), menu().min, frame, Look::Title);
            let live = ctx.graphics(|g| g.get(layer).cloned()).unwrap_or_default();
            let moving = ctx
                .graphics(|g| g.get(ghost_layer(id)).cloned())
                .unwrap_or_default();
            let mut cards = Vec::new();
            let mut rows = Vec::new();
            for clipped in moving.all_entries() {
                if let Shape::Rect(rect) = &clipped.shape {
                    let seen = (rect.rect.width(), rect.fill.a(), clipped.clip_rect);
                    // The fade premultiplies colour; rows keep their width.
                    match (rect.rect.width() - row.width()).abs() < 1e-3 {
                        true => rows.push(seen),
                        false => cards.push(seen),
                    }
                }
            }
            (frame, live.is_empty(), cards, rows)
        });
        assert!(frame.opacity > 0.0 && frame.opacity < 1.0, "a fade");
        assert!(live_empty, "the live layer handed over its paint");
        assert_eq!(cards.len(), 1, "the card itself was painted");
        let (width, alpha, _) = cards[0];
        assert!(width > 0.0 && width < menu().width(), "opening: {width}");
        assert!(alpha > 0 && alpha < 255, "faded, not solid: {alpha}");
        assert_eq!(rows.len(), 1, "the row came too");
        let (wide, _, clip) = rows[0];
        assert_eq!(wide, row.width(), "rows keep their size, never squashed");
        let open = opened_box(menu(), menu().min, frame.sweep);
        assert_eq!(clip.intersect(open), clip, "the row is revealed by the box");
    }

    #[test]
    fn a_named_stack_cuts_a_sibling_but_never_the_menu_holding_it() {
        let ctx = Context::default();
        let holder = Id::new("appearance");
        let stack = holder.with("submenu-stack");
        let first = Id::new("translate");
        let second = Id::new("simplify");
        at(&ctx, 0.0, || {
            let layer = painted(&ctx, holder);
            remember(
                &ctx,
                holder,
                layer,
                menu(),
                menu().center(),
                Look::Title,
                Group::Other,
            );
            claim_stack(&ctx, holder, Id::new(STACK));
            let layer = painted(&ctx, first);
            remember(
                &ctx,
                first,
                layer,
                menu(),
                menu().min,
                Look::Title,
                Group::Other,
            );
            Popup::open_id(&ctx, first);
            claim_stack(&ctx, first, stack);
        });
        at(&ctx, 0.1, || {
            closed(&ctx, first, Some(stack), Look::Title, Group::Other);
            claim_stack(&ctx, second, stack);
        });
        assert!(ghost(&ctx, first).is_none(), "the sibling left at once");
        assert!(!Popup::is_id_open(&ctx, first), "and shut");
        assert!(ghost(&ctx, holder).is_some(), "the holder was not cut");
        assert!(
            !taken_over(&ctx, holder, Id::new(STACK)),
            "the menu holding them keeps the floor"
        );
        at(&ctx, 0.2, || {
            closed(
                &ctx,
                holder,
                Some(Id::new(STACK)),
                Look::Title,
                Group::Other,
            )
        });
        assert!(ghost(&ctx, holder).is_some(), "the parent keeps its exit");
    }

    #[test]
    fn a_submenu_never_paints_an_entrance_or_an_exit() {
        let ctx = Context::default();
        let id = Id::new("language-list");
        let layer = LayerId::new(Order::Foreground, id.with("live"));
        let shown = at(&ctx, 0.0, || {
            ctx.layer_painter(layer)
                .rect_filled(menu(), 8.0, Color32::WHITE);
            let frame = entrance(&ctx, id, Look::Still, Group::Other);
            remember(
                &ctx,
                id,
                layer,
                menu(),
                menu().min,
                Look::Still,
                Group::Other,
            );
            frame
        });
        assert_eq!(shown, Frame::IDENTITY, "whole on its very first frame");
        assert!(ghost(&ctx, id).is_none(), "nothing is kept to replay");
        let moving = ctx.graphics(|g| g.get(ghost_layer(id)).cloned());
        assert!(moving.is_none(), "no motion layer was ever painted");
        at(&ctx, 0.05, || {
            closed(&ctx, id, None, Look::Still, Group::Other)
        });
        assert!(ghost(&ctx, id).is_none(), "and it leaves with no exit");
        let after = ctx.graphics(|g| g.get(ghost_layer(id)).cloned());
        assert!(after.is_none(), "nothing lingers on screen");
    }

    #[test]
    fn an_ordinary_popup_scales_up_whole_instead_of_opening_a_box() {
        let ctx = Context::default();
        let id = Id::new("context-menu");
        let layer = LayerId::new(Order::Foreground, id.with("live"));
        let row = Rect::from_min_size(menu().min + vec2(8.0, 8.0), vec2(120.0, 24.0));
        at(&ctx, 0.0, || entrance(&ctx, id, Look::Bloom, Group::Other));
        let (frame, widths) = at(&ctx, 0.05, || {
            let painter = ctx.layer_painter(layer);
            painter.rect_filled(menu(), 8.0, Color32::WHITE);
            painter.rect_filled(row, 0.0, Color32::BLACK);
            let frame = entrance(&ctx, id, Look::Bloom, Group::Other);
            paint_bloom(&ctx, id, layer, menu(), menu().min, frame, Look::Bloom);
            let moving = ctx
                .graphics(|g| g.get(ghost_layer(id)).cloned())
                .unwrap_or_default();
            let widths = moving
                .all_entries()
                .filter_map(|c| match &c.shape {
                    Shape::Rect(r) => Some(r.rect.width()),
                    _ => None,
                })
                .collect::<Vec<_>>();
            (frame, widths)
        });
        assert_eq!(frame.sweep, 1.0, "no box opens for an ordinary popup");
        assert!(frame.scale[0] < 1.0, "the whole card is still small");
        assert_eq!(widths.len(), 2, "card and row both painted");
        let k = frame.scale[0];
        assert!((widths[0] - menu().width() * k).abs() < 1e-3, "card scaled");
        assert!(
            (widths[1] - row.width() * k).abs() < 1e-3,
            "the row scaled with it, not revealed: {widths:?}"
        );
    }

    #[test]
    fn a_quick_second_click_fades_from_the_pose_it_reached() {
        let ctx = Context::default();
        let id = Id::new("spam-click");
        // Pin a known spec so timing here is fixed, not the shipped preset.
        popup_tuning::unlock();
        popup_tuning::set(
            &ctx,
            Group::Other,
            popup_tuning::Tuning {
                intro: IntroSpec::MENU,
                exit: Exit::default(),
            },
        );
        let cut = f64::from(IntroSpec::MENU.duration) * 0.4;
        at(&ctx, 0.0, || {
            assert!(
                entrance(&ctx, id, Look::Title, Group::Other).sweep < 1.0,
                "the bloom is under way"
            );
            let layer = painted(&ctx, id);
            remember(
                &ctx,
                id,
                layer,
                menu(),
                menu().center(),
                Look::Title,
                Group::Other,
            );
        });
        at(&ctx, cut, || {
            let reached = progress(&ctx, id, cut, Look::Title, Group::Other);
            assert!((reached - cut as f32).abs() < 1e-4, "40% in: {reached}");
            closed(&ctx, id, None, Look::Title, Group::Other);
        });
        let held = ghost(&ctx, id).expect("the exit is playing");
        assert!((held.from - cut as f32).abs() < 1e-4, "it fades from 40%");
        assert!(!held.shapes.is_empty(), "it replays the shapes");
        // The fade runs its own span, then is gone.
        let end = cut + f64::from(Fade::default().duration) + 0.01;
        at(&ctx, end, || {
            closed(&ctx, id, None, Look::Title, Group::Other)
        });
        assert!(ghost(&ctx, id).is_none(), "the fade has finished");
    }

    #[test]
    fn re_opening_mid_exit_continues_from_the_size_it_reached() {
        let ctx = Context::default();
        let id = Id::new("reopen");
        let cut = f64::from(IntroSpec::MENU.duration) * 0.5;
        at(&ctx, 0.0, || {
            entrance(&ctx, id, Look::Title, Group::Other);
            let layer = painted(&ctx, id);
            remember(
                &ctx,
                id,
                layer,
                menu(),
                menu().center(),
                Look::Title,
                Group::Other,
            );
        });
        at(&ctx, cut, || {
            closed(&ctx, id, None, Look::Title, Group::Other)
        });
        let mid = cut + cut * 0.5;
        let (open, held_from) = at(&ctx, mid, || {
            let held = ghost(&ctx, id).expect("still leaving");
            (
                entrance(&ctx, id, Look::Title, Group::Other).sweep,
                held.from,
            )
        });
        let (want, _) = intro_frame(held_from, 0, IntroSpec::MENU);
        assert!(
            (open - want.sweep).abs() < 1e-4,
            "it picks up the pose the fade held: {open} vs {want:?}"
        );
        assert!(
            ghost(&ctx, id).is_none(),
            "the exit gave way to the entrance"
        );
    }

    #[test]
    fn re_opening_at_a_new_spot_restarts_the_intro_and_detaches_the_old_exit() {
        let ctx = Context::default();
        let id = Id::new("library-panel-back");
        popup_tuning::unlock();
        popup_tuning::set(
            &ctx,
            Group::Other,
            popup_tuning::Tuning {
                intro: IntroSpec::POPUP,
                exit: Exit::default(),
            },
        );
        let a = menu().min;
        let b = a + vec2(320.0, 180.0);
        open_at(&ctx, id, a, 0.0);
        let settled = f64::from(IntroSpec::POPUP.duration) + 0.02;
        at(&ctx, settled, || {
            entrance(&ctx, id, Look::Bloom, Group::Other)
        });
        // A second right-click far away: same id, new pivot.
        let moved = settled + 0.01;
        let fresh = at(&ctx, moved, || {
            restart_if_moved(&ctx, id, b, Group::Other);
            let layer = painted(&ctx, id);
            remember(&ctx, id, layer, menu(), b, Look::Bloom, Group::Other);
            entrance(&ctx, id, Look::Bloom, Group::Other)
        });
        let pool = detached(&ctx, id);
        assert_eq!(pool.len(), 1, "one previous menu detached");
        let old = &pool[0].ghost;
        assert_eq!(old.pivot, a, "it keeps the spot it stood at");
        assert!(old.closed_at.is_some(), "and is already leaving");
        let span = IntroSpec::POPUP.total_span(1);
        assert!((old.from - span).abs() < 1e-4, "it fades from whole");
        assert_eq!(ghost(&ctx, id).expect("the new menu").pivot, b, "new spot");
        assert!(fresh.scale[0] < 1.0, "the new menu plays a fresh intro");
    }

    #[test]
    fn the_detached_exit_fades_where_it_stood_then_clears_its_own_layer() {
        let ctx = Context::default();
        let id = Id::new("same-book-twice");
        popup_tuning::unlock();
        popup_tuning::set(
            &ctx,
            Group::Other,
            popup_tuning::Tuning {
                intro: IntroSpec::POPUP,
                exit: Exit::default(),
            },
        );
        let a = menu().min;
        let b = a + vec2(0.0, 260.0);
        open_at(&ctx, id, a, 0.0);
        let settled = f64::from(IntroSpec::POPUP.duration) + 0.02;
        at(&ctx, settled, || {
            entrance(&ctx, id, Look::Bloom, Group::Other)
        });
        let moved = settled + 0.01;
        at(&ctx, moved, || {
            restart_if_moved(&ctx, id, b, Group::Other);
            let layer = painted(&ctx, id);
            remember(&ctx, id, layer, menu(), b, Look::Bloom, Group::Other);
            tick_detached(&ctx, id, Group::Other);
        });
        let mid = moved + f64::from(Fade::default().duration) * 0.5;
        let (own, live) = at(&ctx, mid, || {
            tick_detached(&ctx, id, Group::Other);
            let own = ctx
                .graphics(|g| g.get(detached_layer(id, 0)).cloned())
                .unwrap_or_default();
            let live = ctx
                .graphics(|g| g.get(ghost_layer(id)).cloned())
                .unwrap_or_default();
            (own, live)
        });
        assert!(!own.is_empty(), "the old menu fades on its own layer");
        assert!(live.is_empty(), "apart from the new menu's layer");
        assert_eq!(detached(&ctx, id).len(), 1, "still mid-fade");
        let end = moved + f64::from(Fade::default().duration) + 0.02;
        at(&ctx, end, || tick_detached(&ctx, id, Group::Other));
        assert!(detached(&ctx, id).is_empty(), "the detached exit finished");
        let after = ctx
            .graphics(|g| g.get(detached_layer(id, 0)).cloned())
            .unwrap_or_default();
        assert!(after.is_empty(), "and left nothing on screen");
    }

    #[test]
    fn re_opening_at_the_same_spot_keeps_the_resume_not_a_detach() {
        let ctx = Context::default();
        let id = Id::new("title-bar-menu");
        let pivot = menu().center();
        let cut = f64::from(IntroSpec::MENU.duration) * 0.5;
        at(&ctx, 0.0, || {
            entrance(&ctx, id, Look::Title, Group::Other);
            let layer = painted(&ctx, id);
            remember(&ctx, id, layer, menu(), pivot, Look::Title, Group::Other);
        });
        at(&ctx, cut, || {
            closed(&ctx, id, None, Look::Title, Group::Other)
        });
        let mid = cut + cut * 0.5;
        at(&ctx, mid, || {
            // Same anchor: a fixed button, so no move and no detach.
            restart_if_moved(&ctx, id, pivot, Group::Other);
            entrance(&ctx, id, Look::Title, Group::Other);
        });
        assert!(
            detached(&ctx, id).is_empty(),
            "a fixed anchor never detaches"
        );
        assert!(
            ghost(&ctx, id).is_none(),
            "the exit gave way to the entrance"
        );
    }

    #[test]
    fn every_rapid_move_keeps_its_own_fade_on_its_own_layer() {
        let ctx = Context::default();
        let id = Id::new("library-panel-back");
        popup_tuning::unlock();
        popup_tuning::set(
            &ctx,
            Group::Other,
            popup_tuning::Tuning {
                intro: IntroSpec::POPUP,
                exit: Exit::default(),
            },
        );
        let spots = [
            menu().min,
            menu().min + vec2(240.0, 0.0),
            menu().min + vec2(0.0, 240.0),
            menu().min + vec2(240.0, 240.0),
        ];
        // Open at the first spot, then move three times within one fade span.
        open_at(&ctx, id, spots[0], 0.0);
        let step = f64::from(Fade::default().duration) * 0.2;
        let mut t = f64::from(IntroSpec::POPUP.duration) + 0.02;
        at(&ctx, t, || entrance(&ctx, id, Look::Bloom, Group::Other));
        for &spot in &spots[1..] {
            t += step;
            at(&ctx, t, || {
                restart_if_moved(&ctx, id, spot, Group::Other);
                let layer = painted(&ctx, id);
                remember(&ctx, id, layer, menu(), spot, Look::Bloom, Group::Other);
                tick_detached(&ctx, id, Group::Other);
            });
        }
        // Three earlier menus are all still fading, each at its own spot/layer.
        let pool = detached(&ctx, id);
        assert_eq!(pool.len(), 3, "every move kept its own fade");
        for (i, gone) in pool.iter().enumerate() {
            assert_eq!(gone.ghost.pivot, spots[i], "fade {i} holds its own spot");
            assert_eq!(gone.layer, detached_layer(id, i as u64), "its own layer");
        }
        let fading = at(&ctx, t, || {
            tick_detached(&ctx, id, Group::Other);
            (0..3u64)
                .filter(|&i| {
                    ctx.graphics(|g| g.get(detached_layer(id, i)).cloned())
                        .unwrap_or_default()
                        .all_entries()
                        .next()
                        .is_some()
                })
                .count()
        });
        assert_eq!(fading, 3, "all three fades paint at once");
        // Once the last fade's span passes, the pool drains and leaves nothing.
        let end = t + f64::from(Fade::default().duration) + 0.02;
        at(&ctx, end, || tick_detached(&ctx, id, Group::Other));
        assert!(detached(&ctx, id).is_empty(), "all fades finished");
    }

    #[test]
    fn the_detached_pool_is_bounded_so_a_burst_cannot_leak_layers() {
        let ctx = Context::default();
        let id = Id::new("burst");
        popup_tuning::unlock();
        popup_tuning::set(
            &ctx,
            Group::Other,
            popup_tuning::Tuning {
                intro: IntroSpec::POPUP,
                exit: Exit::default(),
            },
        );
        open_at(&ctx, id, menu().min, 0.0);
        // Move far more times than the cap, all inside one frame's clock.
        let mut t = f64::from(IntroSpec::POPUP.duration) + 0.02;
        at(&ctx, t, || entrance(&ctx, id, Look::Bloom, Group::Other));
        for i in 0..(MAX_DETACHED + 5) {
            t += 0.001;
            let spot = menu().min + vec2(40.0 * i as f32, 0.0);
            at(&ctx, t, || {
                restart_if_moved(&ctx, id, spot, Group::Other);
                let layer = painted(&ctx, id);
                remember(&ctx, id, layer, menu(), spot, Look::Bloom, Group::Other);
            });
        }
        assert_eq!(detached(&ctx, id).len(), MAX_DETACHED, "the pool is capped");
    }

    #[test]
    fn a_closing_menu_fades_in_place_instead_of_shrinking_back() {
        let ctx = Context::default();
        let id = Id::new("fade-out");
        // Pin a known spec so timing here is fixed, not the shipped preset.
        popup_tuning::unlock();
        popup_tuning::set(
            &ctx,
            Group::Other,
            popup_tuning::Tuning {
                intro: IntroSpec::POPUP,
                exit: Exit::default(),
            },
        );
        at(&ctx, 0.0, || {
            entrance(&ctx, id, Look::Bloom, Group::Other);
            let layer = painted(&ctx, id);
            remember(
                &ctx,
                id,
                layer,
                menu(),
                menu().min,
                Look::Bloom,
                Group::Other,
            );
        });
        // Let the bloom settle, then close: the pose is the whole card.
        let settled = f64::from(IntroSpec::POPUP.duration) + 0.02;
        at(&ctx, settled, || {
            entrance(&ctx, id, Look::Bloom, Group::Other)
        });
        at(&ctx, settled, || {
            closed(&ctx, id, None, Look::Bloom, Group::Other)
        });
        let mid = settled + f64::from(Fade::default().duration) * 0.5;
        let widths = at(&ctx, mid, || {
            closed(&ctx, id, None, Look::Bloom, Group::Other);
            let moving = ctx
                .graphics(|g| g.get(ghost_layer(id)).cloned())
                .unwrap_or_default();
            moving
                .all_entries()
                .filter_map(|c| match &c.shape {
                    Shape::Rect(r) => Some(r.rect.width()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        assert!(!widths.is_empty(), "the card is still painted mid-fade");
        assert!(
            (widths[0] - menu().width()).abs() < 1e-3,
            "it holds its full size while fading: {widths:?}"
        );
    }

    #[test]
    fn a_debug_reverse_exit_shrinks_the_card_back() {
        let ctx = Context::default();
        let id = Id::new("reverse-out");
        popup_tuning::unlock();
        let tuning = popup_tuning::Tuning {
            intro: IntroSpec::POPUP,
            exit: Exit::Reverse(mareader_choreo::Reverse::default()),
        };
        popup_tuning::set(&ctx, Group::Other, tuning);
        at(&ctx, 0.0, || {
            entrance(&ctx, id, Look::Bloom, Group::Other);
            let layer = painted(&ctx, id);
            remember(
                &ctx,
                id,
                layer,
                menu(),
                menu().min,
                Look::Bloom,
                Group::Other,
            );
        });
        let settled = f64::from(IntroSpec::POPUP.duration) + 0.02;
        at(&ctx, settled, || {
            entrance(&ctx, id, Look::Bloom, Group::Other)
        });
        at(&ctx, settled, || {
            closed(&ctx, id, None, Look::Bloom, Group::Other)
        });
        let mid = settled + f64::from(IntroSpec::POPUP.duration) * 0.5;
        let widths = at(&ctx, mid, || {
            closed(&ctx, id, None, Look::Bloom, Group::Other);
            let moving = ctx
                .graphics(|g| g.get(ghost_layer(id)).cloned())
                .unwrap_or_default();
            moving
                .all_entries()
                .filter_map(|c| match &c.shape {
                    Shape::Rect(r) => Some(r.rect.width()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        });
        assert!(!widths.is_empty(), "the card is still painted mid-exit");
        assert!(
            widths[0] < menu().width() - 1.0,
            "a reverse shrinks back, unlike a fade: {widths:?}"
        );
    }

    #[test]
    fn a_stack_mate_cuts_the_previous_menu_short_with_no_exit() {
        let ctx = Context::default();
        let first = Id::new("appearance");
        let second = Id::new("view-menu");
        at(&ctx, 0.0, || {
            let layer = painted(&ctx, first);
            remember(
                &ctx,
                first,
                layer,
                menu(),
                menu().center(),
                Look::Title,
                Group::Other,
            );
            Popup::open_id(&ctx, first);
            claim_stack(&ctx, first, Id::new(STACK));
        });
        // The first menu closes on the same frame the second one opens.
        at(&ctx, 0.3, || {
            closed(&ctx, first, Some(Id::new(STACK)), Look::Title, Group::Other);
            assert!(ghost(&ctx, first).is_some(), "it would play an exit");
            claim_stack(&ctx, second, Id::new(STACK));
        });
        assert!(ghost(&ctx, first).is_none(), "the exit was cut");
        assert!(!Popup::is_id_open(&ctx, first), "the first menu shut");
        assert!(
            taken_over(&ctx, first, Id::new(STACK)),
            "the second holds the floor"
        );
        assert!(
            !taken_over(&ctx, second, Id::new(STACK)),
            "the holder is not cut short"
        );
        at(&ctx, 0.4, || {
            closed(&ctx, first, Some(Id::new(STACK)), Look::Title, Group::Other)
        });
        assert!(ghost(&ctx, first).is_none(), "no ghost ever comes back");
    }

    #[test]
    fn a_menu_that_declares_nothing_keeps_its_full_exit() {
        let ctx = Context::default();
        let plain = Id::new("plain-menu");
        let stacked = Id::new("stacked-menu");
        at(&ctx, 0.0, || {
            let layer = painted(&ctx, plain);
            remember(
                &ctx,
                plain,
                layer,
                menu(),
                menu().center(),
                Look::Title,
                Group::Other,
            );
            claim_stack(&ctx, stacked, Id::new(STACK));
        });
        at(&ctx, 0.3, || {
            closed(&ctx, plain, None, Look::Title, Group::Other)
        });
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
    fn the_opening_box_holds_its_corner_and_pulls_the_far_one() {
        let box_at = |k| opened_box(menu(), menu().min, k);
        assert_eq!(box_at(0.0).min, menu().min, "shut at the corner");
        assert_eq!(box_at(0.0).size(), egui::Vec2::ZERO, "nothing showing");
        let half = box_at(0.5);
        assert_eq!(half.min, menu().min, "the corner never moves");
        assert!((half.width() - menu().width() * 0.5).abs() < 1e-3);
        assert!(
            (half.max - menu().center()).length() < 1e-3,
            "far corner pulled"
        );
        assert_eq!(box_at(1.0), menu(), "whole at rest");
        // A menu that flipped above opens downward from its bottom edge.
        let flipped = opened_box(menu(), menu().right_bottom(), 0.5);
        assert_eq!(flipped.max, menu().right_bottom(), "that corner holds");
        assert!(flipped.min.y > menu().min.y, "it opens upward");
    }
}
