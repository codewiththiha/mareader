//! Popups that arrive from their trigger, and leave back into it.
//!
//! Paint-only modes ([`Look`]): a popup blooms up whole, a title-bar menu can
//! open its box instead, and a submenu does not move at all.

use egui::{
    Context, Id, InnerResponse, LayerId, Popup, Pos2, Rect, Shape, Ui, emath::TSTransform,
    layers::PaintList, pos2,
};
use mareader_choreo::{Arrival, Frame, IntroSpec, exit_frame, intro_frame};

use crate::motion;
use crate::shared::ghost;
use crate::shared::popup_tuning::{self, Group};
use crate::z_order::{self, Tier};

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
/// The last bloom pivot, compared when a re-trigger lands.
const PIVOT: &str = "popup-pivot";
/// The last pass a popup was shown on, so absences are spotted.
const SEEN: &str = "popup-seen-pass";
/// A context menu re-triggered at a new spot this pass.
const RETRIGGERED: &str = "popup-retriggered";
/// The stack every title-bar menu shares: one holds the floor.
const STACK: &str = "popup-stack-holder";
/// Previous menus left to fade where they stood, re-triggered away.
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

/// A previous menu left to fade where it stood, on its own motion layer.
#[derive(Clone)]
struct Detached {
    ghost: Ghost,
    layer: LayerId,
    group: Group,
}

/// Shows `popup` as an ordinary bloom: the whole card scales up and back.
///
/// Drop-in for `.show(body)`: painted shapes bloom about the trigger while
/// layout, focus and hit-testing stay at rest. Motion off shows it whole.
pub fn show<R>(popup: Popup<'_>, body: impl FnOnce(&mut Ui) -> R) -> Option<InnerResponse<R>> {
    show_with(popup, None, Look::Bloom, Group::Other, None, body)
}

/// Shows a help card or tooltip without applying modal/menu surface policy.
pub fn show_plain<R>(
    popup: Popup<'_>,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    show_with_kind(
        popup,
        None,
        Look::Bloom,
        Group::Other,
        None,
        crate::surface::SurfaceKind::Plain,
        body,
    )
}

/// Shows a title-bar menu: it blooms from `from`, its own button, and the next
/// title-bar menu cuts it short with no exit to wait out.
///
/// Every one of them rests at the window's edge (`crate::titlebar::edge_menu`).
pub fn show_title_menu_from<R>(
    popup: Popup<'_>,
    from: Rect,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    show_with(
        popup,
        Some(Id::unique(STACK)),
        Look::Bloom,
        Group::TitleBar,
        Some(from),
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
    show_with(popup, Some(stack), Look::Still, Group::Other, None, body)
}

/// A stacked popup that arrives and leaves like any other, in `look`'s mode.
///
/// A select blooms and fades under its row; a submenu stays [`Look::Still`].
pub fn show_in_stack_as<R>(
    popup: Popup<'_>,
    stack: Id,
    look: Look,
    group: Group,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    show_with(popup, Some(stack), look, group, None, body)
}

/// Every entry: `stack` decides who may cut whom short, `look` how it arrives.
/// `anim_anchor` overrides only the opening pivot; the popup still rests at
/// its own egui anchor.
fn show_with<R>(
    popup: Popup<'_>,
    stack: Option<Id>,
    look: Look,
    group: Group,
    anim_anchor: Option<Rect>,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    show_with_kind(
        popup,
        stack,
        look,
        group,
        anim_anchor,
        crate::surface::SurfaceKind::Menu,
        body,
    )
}

fn show_with_kind<R>(
    popup: Popup<'_>,
    stack: Option<Id>,
    look: Look,
    group: Group,
    anim_anchor: Option<Rect>,
    kind: crate::surface::SurfaceKind,
    body: impl FnOnce(&mut Ui) -> R,
) -> Option<InnerResponse<R>> {
    let ctx = popup.ctx().clone();
    let id = popup.get_id();
    tick_detached(&ctx);
    let anchor = popup.get_anchor_rect();
    let mut sizing = false;
    let shown = crate::surface::with(&ctx, kind, || {
        let shown = popup.show(|ui| {
            crate::surface::root(ui);
            sizing = ui.is_sizing_pass();
            body(ui)
        });
        if let Some(inner) = shown.as_ref() {
            crate::surface::set_card_rect(&ctx, id, inner.response.rect);
        }
        shown
    });
    let Some(inner) = shown.as_ref() else {
        closed(&ctx, id, stack, look, group);
        return None;
    };
    // This surface plays its own exit; the sweep must not replay it too.
    ghost::skip(&ctx, inner.response.layer_id);
    if let Some(stack) = stack {
        claim_stack(&ctx, id, stack);
    }
    // Animation pivot: explicit anchor, else the trigger rect, else popup.
    let pivot_anchor = anim_anchor
        .or(anchor)
        .or_else(|| egui::Popup::position_of_id(&ctx, id).map(Rect::from_pos));
    let menu = inner.response.rect;
    let pivot = pivot(menu, pivot_anchor);
    restart_if_retriggered(&ctx, id, pivot, look, group);
    // egui measures a new popup invisibly; the clock starts when it is seen.
    if sizing {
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
    // Hand-placed, but still hosted here: the sweep leaves it alone.
    ghost::skip(ctx, layer);
    // Keep the resting shapes so a close can fade them in place.
    remember(ctx, id, layer, menu, pivot, look, group);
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
    let Some(shapes) = ghost::take(ctx, layer) else {
        return;
    };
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
    if absent(ctx, id) {
        forget(ctx, id);
        return;
    }
    outro(ctx, id, from, group);
}

/// Whether the popup was left unshown while open: its host unmounted,
/// so a close reported now must not replay an exit nobody asked for.
fn absent(ctx: &Context, id: Id) -> bool {
    // An exit already playing is not an absence: let it finish.
    let exiting = ctx
        .data(|d| d.get_temp::<Ghost>(id.with(GHOST)))
        .is_some_and(|ghost| ghost.closed_at.is_some());
    if exiting {
        return false;
    }
    let seen = ctx.data(|d| d.get_temp::<u64>(id.with(SEEN))).unwrap_or(0);
    ctx.cumulative_pass_nr().saturating_sub(seen) > 2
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
        d.remove_temp::<Pos2>(id.with(PIVOT));
        d.remove_temp::<u64>(id.with(SEEN));
    });
    clear_ghost_layer(ctx, id);
}

/// Empties the motion layer, so a cut-short menu leaves nothing on screen.
fn clear_ghost_layer(ctx: &Context, id: Id) {
    ghost::clear(ctx, ghost_layer(id));
}

/// The layer a menu's paint-only motion draws on: bloom and exit alike.
fn ghost_layer(id: Id) -> LayerId {
    z_order::layer(Tier::Popover, id.with("popup-ghost-layer"))
}

/// Empties one motion layer, so a finished or evicted fade leaves nothing.
fn clear_layer(ctx: &Context, layer: LayerId) {
    ghost::clear(ctx, layer);
}

/// A fresh foreground layer for a detached fade, serialised so concurrent
/// fades never share one paint list.
fn detached_layer(ctx: &Context) -> LayerId {
    let serial = ctx.data_mut(|d| {
        let next = d.get_temp::<u64>(Id::unique(DETACHED_NEXT)).unwrap_or(0);
        d.insert_temp(Id::unique(DETACHED_NEXT), next + 1);
        next
    });
    z_order::layer(Tier::Popover, Id::unique(DETACHED).with(serial))
}

/// Marks a popup re-triggered at a new spot this pass: the old menu fades
/// where it stood and the entrance restarts at the new spot. Only a fresh
/// trigger marks this; scrolling moves the anchor but never marks it.
pub(crate) fn mark_retriggered(ctx: &Context, id: Id) {
    ctx.data_mut(|d| d.insert_temp(id.with(RETRIGGERED), true));
}

/// A re-trigger at a new spot: leave the old menu fading where it stood and
/// restart the entrance clock, so the new one blooms in at the new cursor.
/// Without the stamp a moved anchor — scrolling content under an open menu —
/// restarts nothing: the menu rides its anchor, settled.
fn restart_if_retriggered(ctx: &Context, id: Id, pivot: Pos2, look: Look, group: Group) {
    let retriggered = ctx
        .data_mut(|d| d.remove_temp::<bool>(id.with(RETRIGGERED)))
        .unwrap_or(false);
    if look == Look::Still || !motion::enabled(ctx) || !retriggered {
        return;
    }
    let Some(last) = ctx.data(|d| d.get_temp::<Pos2>(id.with(PIVOT))) else {
        return;
    };
    if (last - pivot).length() < 0.5 {
        return;
    }
    let Some(mut ghost) = ctx.data(|d| d.get_temp::<Ghost>(id.with(GHOST))) else {
        return;
    };
    let now = ctx.input(|i| i.time);
    if ghost.closed_at.is_none() {
        ghost.from = progress(ctx, id, now, look, group);
        ghost.closed_at = Some(now);
    }
    let layer = detached_layer(ctx);
    let mut pool = ctx
        .data_mut(|d| d.remove_temp::<Vec<Detached>>(Id::unique(DETACHED)))
        .unwrap_or_default();
    while pool.len() >= MAX_DETACHED {
        let evicted = pool.remove(0);
        clear_layer(ctx, evicted.layer);
    }
    pool.push(Detached {
        ghost,
        layer,
        group,
    });
    clear_ghost_layer(ctx, id);
    ctx.data_mut(|d| {
        d.insert_temp(Id::unique(DETACHED), pool);
        d.remove_temp::<f64>(id.with(OPENED));
    });
}

/// Advances every detached fade one frame, painting each on its own layer and
/// dropping it once its exit has played out.
fn tick_detached(ctx: &Context) {
    // show_with runs per row; advance the shared pool only once a frame.
    let frame = ctx.cumulative_frame_nr();
    let ticked = Id::unique(DETACHED).with("ticked");
    if ctx.data(|d| d.get_temp::<u64>(ticked)) == Some(frame) {
        return;
    }
    let Some(mut pool) = ctx.data_mut(|d| d.remove_temp::<Vec<Detached>>(Id::unique(DETACHED)))
    else {
        return;
    };
    if pool.is_empty() {
        return;
    }
    ctx.data_mut(|d| d.insert_temp(ticked, frame));
    if !motion::enabled(ctx) {
        for det in &pool {
            clear_layer(ctx, det.layer);
        }
        return;
    }
    let now = ctx.input(|i| i.time);
    pool.retain_mut(|det| {
        let ghost = &det.ghost;
        let start = ghost.closed_at.unwrap_or(now);
        let elapsed = (now - start).max(0.0) as f32;
        let spec = popup_tuning::intro(ctx, det.group, ghost.look.spec(det.group));
        let exit = popup_tuning::exit(ctx, det.group, det.group.exit());
        let (frame, done) = exit_frame(elapsed, ghost.from, spec, exit);
        clear_layer(ctx, det.layer);
        if done {
            return false;
        }
        paint_ghost(
            ctx,
            det.layer,
            &ghost.shapes,
            ghost.menu,
            ghost.pivot,
            frame,
            paint_look(ghost.look, spec),
        );
        true
    });
    ctx.data_mut(|d| d.insert_temp(Id::unique(DETACHED), pool));
    ctx.request_repaint();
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
    // Unchanged paint keeps its stored shapes; no clone is spent.
    let unchanged = ctx
        .data(|d| d.get_temp::<Ghost>(id.with(GHOST)))
        .is_some_and(|ghost| {
            ghost.closed_at.is_none()
                && ghost.menu == menu
                && ghost.pivot == pivot
                && ghost.look == look
                && ghost::layer_stats(ctx, layer)
                    .is_some_and(|stats| ghost::stats_of(&ghost.shapes) == stats)
        });
    if unchanged {
        let pass = ctx.cumulative_pass_nr();
        ctx.data_mut(|d| d.insert_temp(id.with(SEEN), pass));
        return;
    }
    let Some(shapes) = ghost::copy_capped(ctx, layer) else {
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
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        d.insert_temp(id.with(GHOST), ghost);
        d.insert_temp(id.with(PIVOT), pivot);
        d.insert_temp(id.with(SEEN), pass);
    });
}

/// Plays the remembered shapes out, then lets them go.
///
/// The exit fades in place by default; Debug may reverse it or vanish.
fn outro(ctx: &Context, id: Id, from: f32, group: Group) {
    let key = id.with(GHOST);
    if !motion::enabled(ctx) {
        ctx.data_mut(|d| d.remove_temp::<Ghost>(key));
        clear_ghost_layer(ctx, id);
        return;
    }
    let now = ctx.input(|i| i.time);
    let Some(mut ghost) = ctx.data(|d| d.get_temp::<Ghost>(key)) else {
        clear_ghost_layer(ctx, id);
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
        clear_ghost_layer(ctx, id);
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
    ghost::clear(ctx, layer);
    let sweep = frame.sweep.clamp(0.0, 1.0);
    let open = opened_box(menu, pivot, sweep);
    let whole = about(pivot, frame.scale[0]);
    ghost::paint_with(ctx, layer, shapes, frame.opacity, |clipped| match look {
        Look::Bloom => clipped.transform(whole),
        Look::Title => {
            if !open_card(&mut clipped.shape, menu, open, sweep) {
                clipped.clip_rect = clipped.clip_rect.intersect(open);
            }
        }
        // Never reached by a still popup; at rest if it ever is.
        Look::Still => {}
    });
}

/// A scale about `pivot`: the corner an ordinary popup blooms out of.
fn about(pivot: Pos2, scale: f32) -> TSTransform {
    TSTransform::from_translation(pivot.to_vec2())
        * TSTransform::from_scaling(scale)
        * TSTransform::from_translation(-pivot.to_vec2())
}

/// The part of `menu` opened so far: `pivot` held, the far corner pulled out.
pub(crate) fn opened_box(menu: Rect, pivot: Pos2, sweep: f32) -> Rect {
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
    use egui::{Color32, Order, Shape, vec2};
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

    #[test]
    fn the_bloom_opens_the_card_and_reveals_the_rows_inside_it() {
        let ctx = Context::default();
        let id = Id::unique("opening-menu");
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
        let holder = Id::unique("appearance");
        let stack = holder.with("submenu-stack");
        let first = Id::unique("translate");
        let second = Id::unique("simplify");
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
            claim_stack(&ctx, holder, Id::unique(STACK));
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
            !taken_over(&ctx, holder, Id::unique(STACK)),
            "the menu holding them keeps the floor"
        );
        at(&ctx, 0.2, || {
            closed(
                &ctx,
                holder,
                Some(Id::unique(STACK)),
                Look::Title,
                Group::Other,
            )
        });
        assert!(ghost(&ctx, holder).is_some(), "the parent keeps its exit");
    }

    #[test]
    fn a_submenu_never_paints_an_entrance_or_an_exit() {
        let ctx = Context::default();
        let id = Id::unique("language-list");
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
        let id = Id::unique("context-menu");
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
        let id = Id::unique("spam-click");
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
        let painted = ctx.graphics(|g| g.get(ghost_layer(id)).cloned());
        assert!(
            painted.is_none_or(|shapes| shapes.is_empty()),
            "the final outro frame leaves no blur or menu paint behind"
        );
    }

    /// A popup whose host unmounted while it was open is forgotten
    /// on return, not replayed: no exit for a menu nobody is seeing.
    #[test]
    fn a_popup_absent_while_open_is_forgotten_not_replayed() {
        let ctx = Context::default();
        let id = Id::unique("unmounted-menu");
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
        // The host is gone for a while: frames pass, never shown.
        for step in 1..=8 {
            at(&ctx, f64::from(step) * 0.05, || {});
        }
        at(&ctx, 0.5, || {
            closed(&ctx, id, None, Look::Title, Group::Other)
        });
        assert!(ghost(&ctx, id).is_none(), "no exit for an absent popup");
        let shapes = ctx.graphics(|g| g.get(ghost_layer(id)).cloned());
        assert!(shapes.is_none_or(|s| s.is_empty()), "nothing painted");
    }

    #[test]
    fn re_opening_mid_exit_continues_from_the_size_it_reached() {
        let ctx = Context::default();
        let id = Id::unique("reopen");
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
    fn a_closing_menu_fades_in_place_instead_of_shrinking_back() {
        let ctx = Context::default();
        let id = Id::unique("fade-out");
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
        let id = Id::unique("reverse-out");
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
        let first = Id::unique("appearance");
        let second = Id::unique("view-menu");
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
            claim_stack(&ctx, first, Id::unique(STACK));
        });
        // The first menu closes on the same frame the second one opens.
        at(&ctx, 0.3, || {
            closed(
                &ctx,
                first,
                Some(Id::unique(STACK)),
                Look::Title,
                Group::Other,
            );
            assert!(ghost(&ctx, first).is_some(), "it would play an exit");
            claim_stack(&ctx, second, Id::unique(STACK));
        });
        assert!(ghost(&ctx, first).is_none(), "the exit was cut");
        assert!(!Popup::is_id_open(&ctx, first), "the first menu shut");
        assert!(
            taken_over(&ctx, first, Id::unique(STACK)),
            "the second holds the floor"
        );
        assert!(
            !taken_over(&ctx, second, Id::unique(STACK)),
            "the holder is not cut short"
        );
        at(&ctx, 0.4, || {
            closed(
                &ctx,
                first,
                Some(Id::unique(STACK)),
                Look::Title,
                Group::Other,
            )
        });
        assert!(ghost(&ctx, first).is_none(), "no ghost ever comes back");
    }

    #[test]
    fn a_menu_that_declares_nothing_keeps_its_full_exit() {
        let ctx = Context::default();
        let plain = Id::unique("plain-menu");
        let stacked = Id::unique("stacked-menu");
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
            claim_stack(&ctx, stacked, Id::unique(STACK));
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

    /// One frame of a full-screen click surface carrying a shared context menu.
    fn surface(ctx: &Context, time: f64, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            time: Some(time),
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 900.0))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 900.0));
            let resp = ui.interact(rect, Id::unique("surface"), egui::Sense::click());
            crate::shared::context_menu(&resp, |ui| {
                ui.allocate_exact_size(vec2(140.0, 90.0), egui::Sense::hover());
            });
        });
        out.textures_delta.clear();
    }

    fn button_event(pos: Pos2, button: egui::PointerButton, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button,
            pressed,
            modifiers: egui::Modifiers::NONE,
        }
    }

    /// A click: move, then press, then release, each on its own frame.
    fn click(ctx: &Context, time: f64, pos: Pos2, button: egui::PointerButton) {
        surface(ctx, time, vec![egui::Event::PointerMoved(pos)]);
        surface(
            ctx,
            time + 0.01,
            vec![
                egui::Event::PointerMoved(pos),
                button_event(pos, button, true),
            ],
        );
        surface(
            ctx,
            time + 0.02,
            vec![
                egui::Event::PointerMoved(pos),
                button_event(pos, button, false),
            ],
        );
    }

    fn right_click(ctx: &Context, time: f64, pos: Pos2) {
        click(ctx, time, pos, egui::PointerButton::Secondary)
    }

    fn detached_pool(ctx: &Context) -> Vec<Detached> {
        ctx.data(|d| {
            d.get_temp::<Vec<Detached>>(Id::unique(DETACHED))
                .unwrap_or_default()
        })
    }

    #[test]
    fn a_slow_second_right_click_elsewhere_moves_the_menu_not_closes_it() {
        let ctx = Context::default();
        let popup_id = Id::unique("surface").with("popup");
        let a = pos2(120.0, 120.0);
        let b = pos2(700.0, 520.0);
        right_click(&ctx, 0.0, a);
        assert!(
            Popup::is_id_open(&ctx, popup_id),
            "the first click opens it"
        );
        for step in 1..=8 {
            surface(&ctx, f64::from(step) * 0.1, vec![]);
        }
        assert!(Popup::is_id_open(&ctx, popup_id), "it rests open");
        let old_pivot = ghost(&ctx, popup_id).map(|g| g.pivot);
        right_click(&ctx, 1.0, b);
        assert!(
            Popup::is_id_open(&ctx, popup_id),
            "the re-trigger must move it, not dismiss it"
        );
        let pool = detached_pool(&ctx);
        assert_eq!(pool.len(), 1, "the old menu was left to fade");
        if let Some(old) = old_pivot {
            assert!(
                (pool[0].ghost.pivot - old).length() < 0.5,
                "it fades where it stood, not at the new cursor"
            );
        }
        let new_pivot = ghost(&ctx, popup_id).map(|g| g.pivot);
        assert!(new_pivot.is_some(), "the new menu is remembered");
        assert!(
            (new_pivot.unwrap() - pool[0].ghost.pivot).length() > 1.0,
            "the new menu blooms at the new cursor"
        );
    }

    #[test]
    fn a_second_right_click_up_left_leaves_no_mini_ghost() {
        let ctx = Context::default();
        let popup_id = Id::unique("surface").with("popup");
        right_click(&ctx, 0.0, pos2(700.0, 520.0));
        for step in 1..=8 {
            surface(&ctx, f64::from(step) * 0.1, vec![]);
        }
        right_click(&ctx, 1.0, pos2(120.0, 120.0));
        surface(&ctx, 1.1, vec![]);
        surface(&ctx, 1.2, vec![]);
        assert!(
            Popup::is_id_open(&ctx, popup_id),
            "the moved menu stays open"
        );
        let pool = detached_pool(&ctx);
        assert_eq!(pool.len(), 1, "only the old menu detaches, no mini ghost");
    }

    #[test]
    fn only_a_retrigger_restarts_the_entrance_clock() {
        let ctx = Context::default();
        let id = Id::unique("same-spot-menu");
        let p = pos2(100.0, 60.0);
        at(&ctx, 0.5, || {
            let layer = painted(&ctx, id);
            remember(&ctx, id, layer, menu(), p, Look::Bloom, Group::Other);
            ctx.data_mut(|d| d.insert_temp(id.with(OPENED), 0.5));
            restart_if_retriggered(&ctx, id, p, Look::Bloom, Group::Other);
        });
        assert!(
            detached_pool(&ctx).is_empty(),
            "same pivot detaches nothing"
        );
        assert_eq!(
            ctx.data(|d| d.get_temp::<f64>(id.with(OPENED))),
            Some(0.5),
            "the entrance clock is kept, not reset"
        );
        // A moved anchor alone — scrolling content — restarts nothing.
        at(&ctx, 0.6, || {
            restart_if_retriggered(&ctx, id, pos2(400.0, 300.0), Look::Bloom, Group::Other);
        });
        assert!(
            detached_pool(&ctx).is_empty(),
            "a moved anchor detaches nothing"
        );
        assert_eq!(
            ctx.data(|d| d.get_temp::<f64>(id.with(OPENED))),
            Some(0.5),
            "scrolling keeps the entrance clock"
        );
        // A stamped re-trigger at the new spot detaches the old and restarts.
        at(&ctx, 0.7, || {
            mark_retriggered(&ctx, id);
            restart_if_retriggered(&ctx, id, pos2(400.0, 300.0), Look::Bloom, Group::Other);
        });
        assert_eq!(
            detached_pool(&ctx).len(),
            1,
            "a re-trigger detaches the old"
        );
        assert!(
            ctx.data(|d| d.get_temp::<f64>(id.with(OPENED))).is_none(),
            "a re-trigger restarts the entrance clock"
        );
        at(&ctx, 0.8, || {
            restart_if_retriggered(&ctx, id, pos2(500.0, 350.0), Look::Bloom, Group::Other);
        });
        assert_eq!(
            detached_pool(&ctx).len(),
            1,
            "a spent stamp restarts nothing"
        );
    }

    #[test]
    fn rapid_right_clicks_each_leave_their_own_fade_on_its_own_layer() {
        let ctx = Context::default();
        let popup_id = Id::unique("surface").with("popup");
        right_click(&ctx, 0.0, pos2(100.0, 100.0));
        right_click(&ctx, 0.05, pos2(400.0, 300.0));
        right_click(&ctx, 0.10, pos2(700.0, 500.0));
        assert!(Popup::is_id_open(&ctx, popup_id), "the latest stays open");
        let pool = detached_pool(&ctx);
        assert_eq!(pool.len(), 2, "the two earlier menus each kept a fade");
        assert_ne!(pool[0].layer, pool[1].layer, "concurrent fades never share");
    }

    #[test]
    fn a_left_click_outside_still_dismisses_the_menu() {
        let ctx = Context::default();
        let popup_id = Id::unique("surface").with("popup");
        right_click(&ctx, 0.0, pos2(120.0, 120.0));
        for step in 1..=4 {
            surface(&ctx, f64::from(step) * 0.1, vec![]);
        }
        assert!(Popup::is_id_open(&ctx, popup_id));
        let away = pos2(900.0, 700.0);
        click(&ctx, 0.5, away, egui::PointerButton::Primary);
        assert!(
            !Popup::is_id_open(&ctx, popup_id),
            "a left-click outside still dismisses it"
        );
    }

    #[test]
    fn a_detached_fade_plays_out_and_then_lets_go() {
        let ctx = Context::default();
        let popup_id = Id::unique("surface").with("popup");
        right_click(&ctx, 0.0, pos2(120.0, 120.0));
        for step in 1..=8 {
            surface(&ctx, f64::from(step) * 0.1, vec![]);
        }
        right_click(&ctx, 1.0, pos2(700.0, 520.0));
        assert_eq!(detached_pool(&ctx).len(), 1, "the old menu is fading");
        surface(&ctx, 1.5, vec![]);
        assert!(
            detached_pool(&ctx).is_empty(),
            "the fade finished and let go"
        );
        assert!(
            Popup::is_id_open(&ctx, popup_id),
            "the new menu is still open"
        );
    }

    /// One frame of a click surface shifted down by `top`, as scrolling
    /// leaves it: the widget moved, no click happened.
    fn moving_surface(ctx: &Context, time: f64, top: f32, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            time: Some(time),
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(1200.0, 900.0))),
            events,
            ..Default::default()
        };
        let mut out = ctx.run_ui(input, |ui| {
            let rect = Rect::from_min_size(pos2(0.0, top), vec2(1200.0, 900.0));
            let resp = ui.interact(rect, Id::unique("surface"), egui::Sense::click());
            crate::shared::context_menu(&resp, |ui| {
                ui.allocate_exact_size(vec2(140.0, 90.0), egui::Sense::hover());
            });
        });
        out.textures_delta.clear();
    }

    #[test]
    fn scrolling_under_an_open_menu_keeps_it_settled_and_following() {
        let ctx = Context::default();
        let popup_id = Id::unique("surface").with("popup");
        let at = pos2(200.0, 200.0);
        for (time, events) in [
            (0.0, vec![egui::Event::PointerMoved(at)]),
            (
                0.01,
                vec![
                    egui::Event::PointerMoved(at),
                    button_event(at, egui::PointerButton::Secondary, true),
                ],
            ),
            (
                0.02,
                vec![
                    egui::Event::PointerMoved(at),
                    button_event(at, egui::PointerButton::Secondary, false),
                ],
            ),
        ] {
            moving_surface(&ctx, time, 0.0, events);
        }
        for step in 1..=8 {
            moving_surface(&ctx, f64::from(step) * 0.1, 0.0, vec![]);
        }
        assert!(Popup::is_id_open(&ctx, popup_id), "the menu rests open");
        let opened_at = ctx.data(|d| d.get_temp::<f64>(popup_id.with(OPENED)));
        assert!(opened_at.is_some(), "the entrance clock is running");
        let rested = ghost(&ctx, popup_id).expect("the menu is remembered");
        // Content scrolls under the menu; its anchor surface moves along.
        for (step, top) in [40.0, 80.0, 120.0].into_iter().enumerate() {
            moving_surface(&ctx, 0.9 + 0.1 * step as f64, top, vec![]);
        }
        assert!(Popup::is_id_open(&ctx, popup_id), "scrolling keeps it open");
        assert!(
            detached_pool(&ctx).is_empty(),
            "scrolling detaches no outro fade"
        );
        assert_eq!(
            ctx.data(|d| d.get_temp::<f64>(popup_id.with(OPENED))),
            opened_at,
            "scrolling restarts no entrance"
        );
        let followed = ghost(&ctx, popup_id).expect("still remembered");
        assert!(
            followed.pivot.y > rested.pivot.y + 100.0,
            "the menu followed its anchor: {} -> {}",
            rested.pivot,
            followed.pivot
        );
    }
}
