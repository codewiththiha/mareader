//! Where the cards go: a pile in the corner, or opened into a short list.

use crate::shared::drag_gate::DragGate;
use egui::{
    Align, Align2, Button, Context, CornerRadius, CursorIcon, Frame, Id, Key, Layout, Margin,
    Modifiers, Pos2, Rect, Response, RichText, ScrollArea, Sense, Stroke, Ui, UiBuilder, Vec2,
    WidgetInfo, pos2, vec2,
};

use super::card::{self, Body, Card};
use super::{Exit, Live, Toasts};
use crate::icons::Icon;
use crate::shared;
use crate::shared::engine;
use crate::theme::Tokens;
use crate::ui_command::{Commands, Sent, UiCommand};
use crate::z_order::{self, Tier};

/// Where the stack sits and the clock it runs on.
pub(super) struct Place {
    pub corner: Pos2,
    /// Anchored to the bottom: the pile grows up from the corner.
    pub low: bool,
    /// Anchor-swap fade: 0 mid-hop, 1 settled.
    pub anchor_fade: f32,
    pub width: f32,
    /// The height the stack may grow to.
    pub room: f32,
    pub now: f64,
    pub fade: f64,
    /// Where a drag from the page is, while one goes on.
    pub drag: Option<Pos2>,
}

impl Place {
    /// A page drag over the stack: faint, and let through.
    fn aside(&self, seen: Option<Rect>) -> bool {
        let near = |p: &Pos2| seen.is_none_or(|s| s.expand(NEAR).contains(*p));
        self.drag.as_ref().is_some_and(near)
    }
}

/// Cards that peek out behind the front one.
const BEHIND: f32 = 2.0;
/// Each card behind shows this much below the one before it.
const PEEK: f32 = 6.0;
/// and is this much narrower at each side.
const NARROW: f32 = 10.0;
/// A drag this far, or a flick this fast, throws a card away.
const THROW: f32 = 96.0;
const FLICK: f32 = 700.0;
/// A drag the wrong way moves the card this share of the pointer.
const RESIST: f32 = 0.3;
const SPACE: f32 = 6.0;
/// The opened list never takes more than this share of the room.
const LIST_SHARE: f32 = 0.6;
const LIST_MAX: f32 = 420.0;
const PANEL_PAD: f32 = 10.0;
/// How long a card takes to settle into a new place in the pile.
const SETTLE: f32 = 0.22;
/// How much of a stack shows while a drag passes under it.
const ASIDE: f32 = 0.3;
/// A page drag this near the stack makes it step aside.
const NEAR: f32 = 24.0;
/// How long stepping aside, and back, takes.
const ASIDE_FOR: f32 = 0.15;

/// Takes the pointer only over the toasts themselves, never during a page drag.
fn takes_pointer(ctx: &Context, toasts: &Toasts, aside: bool, seen: Option<Rect>) -> bool {
    let pointer = ctx.pointer_hover_pos();
    let over = seen.is_none_or(|r| pointer.is_some_and(|p| r.contains(p)));
    toasts.live.iter().any(|l| l.dragging) || (!aside && over)
}

/// The stack's opacity, easing toward faint while aside.
fn faint(ctx: &Context, id: Id, aside: bool) -> f32 {
    let time = crate::motion::secs(ctx, ASIDE_FOR);
    let p = engine::follow_bool(ctx, id.with("aside"), aside, time);
    1.0 - (1.0 - ASIDE) * p
}

fn progress(now: f64, at: f64, fade: f64) -> f32 {
    match fade > 0.0 {
        true => ((now - at) / fade).clamp(0.0, 1.0) as f32,
        false => 1.0,
    }
}

/// A card's shift, opacity and scale as it comes or goes: a small settle
/// and growth from slightly smaller, as if into the light.
fn travel(live: &Live, place: &Place) -> (Vec2, f32, f32) {
    let born = live.born.unwrap_or(place.now);
    let came = crate::motion::ease_out(progress(place.now, born, place.fade));
    let dir = if place.low { 1.0 } else { -1.0 };
    let mut shift = vec2(0.0, dir * (1.0 - came) * 8.0);
    let mut alpha = came;
    let mut scale = 0.96 + 0.04 * came;
    if let Some((at, exit)) = live.gone {
        let p = crate::motion::ease_out(progress(place.now, at, place.fade));
        alpha *= 1.0 - p;
        scale *= 1.0 - 0.04 * p;
        // Bottom outros slide right; top ones drift up.
        match exit {
            Exit::Fade if place.low => shift.x += p * 18.0,
            Exit::Fade => shift.y -= p * 6.0,
            Exit::Swipe(from) => shift = vec2(from + p * place.width * 0.8, 0.0),
        }
    }
    (shift, alpha, scale)
}

/// Follows a drag, springs back when let go short, throws it when let go far.
fn swipe(ctx: &Context, live: &mut Live, (resp, held): (&Response, bool), now: f64) -> f32 {
    if resp.dragged_primary() && !held {
        live.drag += resp.drag_delta().x;
        live.dragging = true;
    }
    let pulled = match live.drag < 0.0 {
        true => live.drag * RESIST,
        false => live.drag,
    };
    let time = if live.dragging { 0.0 } else { 0.16 };
    let shown = engine::follow_linear(ctx, Id::unique(("toast-drag", live.id)), pulled, time);
    live.offset = shown;
    if resp.drag_stopped_primary() {
        let flick = ctx.input(|i| i.pointer.velocity().x);
        if live.drag > THROW || (flick > FLICK && live.drag > 8.0) {
            live.gone = Some((now, Exit::Swipe(shown)));
        }
        live.drag = 0.0;
        live.dragging = false;
    }
    shown
}

/// How a grabbed card answered the pointer this frame.
struct Grabbed {
    resp: Response,
    /// How far it shows dragged.
    shown: f32,
    /// The pointer is on its buttons, which take it instead.
    on_controls: bool,
}

/// A card that takes the pointer: named by its words, swiped by a drag.
fn grab(ui: &Ui, live: &mut Live, (rect, card): (Rect, &Card), now: f64) -> Grabbed {
    let offset = vec2(live.offset, 0.0);
    let at = rect.translate(offset);
    let resp = ui.interact(at, Id::unique(("toast", live.id)), Sense::click_and_drag());
    let words = live.toast.message.clone();
    resp.widget_info(|| WidgetInfo::labeled(egui::Role::Button, true, &words));
    ui.ctx().accesskit_node_builder(resp.id, |node| {
        node.set_live(match live.toast.tone {
            mareader_engine::toast::Tone::Error => egui::accesskit::Live::Assertive,
            _ => egui::accesskit::Live::Polite,
        });
    });
    let controls = card::controls(rect, card).translate(offset);
    let (hover, origin) = ui.input(|i| (i.pointer.hover_pos(), i.pointer.press_origin()));
    let held = origin.is_some_and(|p| controls.contains(p)) && !live.dragging;
    let shown = swipe(ui.ctx(), live, (&resp, held), now);
    if live.dragging {
        ui.ctx().set_cursor_icon(CursorIcon::Grabbing);
    }
    Grabbed {
        resp,
        shown,
        on_controls: hover.is_some_and(|p| controls.contains(p)),
    }
}

/// Draws `live` at `rect` with `alpha`; `content` fades its insides.
fn paint(
    ui: &mut Ui,
    rect: Rect,
    live: &Live,
    card: &Card,
    look: (f32, f32, f32),
    out: &mut Commands,
) {
    let (alpha, content, scale) = look;
    let rect = Rect::from_center_size(rect.center(), rect.size() * scale);
    let t = Tokens::get(ui.ctx());
    let mut child = ui.new_child(UiBuilder::new().max_rect(rect));
    let alpha = alpha * ui.opacity();
    child.set_opacity(alpha);
    let body = match (live.listed, content > 0.5) {
        (true, _) => Body::Listed,
        (false, true) => Body::Front,
        (false, false) => Body::Behind,
    };
    card::shell(&child, rect, card.radius(), body, &t);
    if content > 0.0 {
        child.set_opacity(alpha * content);
        card::content(&mut child, rect, live, card, out);
    }
}

/// The pile: the newest in front, two more peeking out below it.
pub(super) fn closed(
    ctx: &Context,
    toasts: &mut Toasts,
    place: &Place,
    out: &mut Commands,
) -> bool {
    let t = Tokens::get(ctx);
    for live in toasts.live.iter_mut() {
        live.listed = false;
    }
    let up = toasts.live.iter().filter(|l| !l.going()).count();
    // Newest first; a leaving card keeps the place it had.
    let mut deep = 0.0_f32;
    let mut order = Vec::new();
    for (at, live) in toasts.live.iter().enumerate().rev() {
        if deep > BEHIND {
            break;
        }
        order.push((at, deep));
        if !live.going() {
            deep += 1.0;
        }
    }
    let laid: Vec<(usize, f32, Card)> = order
        .into_iter()
        .filter_map(|(at, deep)| {
            let live = toasts.live.get(at)?;
            let shown =
                engine::follow_linear(ctx, Id::unique(("toast-depth", live.id)), deep, SETTLE);
            Some((at, shown, card::measure(ctx, live, super::WIDTH, &t)))
        })
        .collect();
    let front = laid
        .iter()
        .find(|(at, _, _)| toasts.live.get(*at).is_some_and(|l| !l.going()))
        .or(laid.first());
    let front_h = front.map_or(38.0, |(_, _, c)| c.height);
    let front_w = front.map_or(place.width, |(_, _, c)| c.width);
    let behind = (up.saturating_sub(1) as f32).min(BEHIND);
    let span = front_h + PEEK * behind;
    // Room past the corner for a card coming in, within the window's inset.
    let (bounds, seen) = match place.low {
        true => {
            let foot = place.corner.y + super::INSET - 2.0;
            let head = place.corner.y - span - 12.0;
            let bounds = Rect::from_two_pos(
                pos2(place.corner.x - place.width, head),
                pos2(place.corner.x, foot),
            );
            let seen = Rect::from_min_max(bounds.min, pos2(place.corner.x, place.corner.y));
            (bounds, seen)
        }
        false => {
            let ceil = place.corner.y + 2.0 - super::INSET;
            let tail = place.corner.y + span + 12.0;
            let bounds = Rect::from_two_pos(
                pos2(place.corner.x - place.width, ceil),
                pos2(place.corner.x, tail),
            );
            let seen = Rect::from_min_max(pos2(bounds.min.x, place.corner.y), bounds.max);
            (bounds, seen)
        }
    };
    toasts.seen = Some(seen);
    let aside = place.aside(Some(seen));
    let cx = place.corner.x - place.width / 2.0;
    // Placed exactly: kept on screen, it would creep up and grow.
    let area = z_order::area(ctx, Tier::Notification, Id::unique("toasts"))
        .constrain(false)
        .interactable(takes_pointer(ctx, toasts, aside, Some(seen)))
        .fixed_pos(bounds.min)
        .show(ctx, |ui| {
            ui.set_clip_rect(ctx.content_rect());
            ui.set_opacity(faint(ctx, Id::unique("toasts"), aside) * place.anchor_fade);
            let mut hover = ui.allocate_rect(bounds, Sense::hover()).contains_pointer()
                || ctx.pointer_hover_pos().is_some_and(|p| seen.contains(p));
            // The deepest is drawn first; a leaving card above its heir.
            let mut drawn: Vec<&(usize, f32, Card)> = laid.iter().collect();
            drawn.sort_by(|a, b| b.1.total_cmp(&a.1).then(a.0.cmp(&b.0)));
            for (at, deep, card) in drawn {
                let Some(live) = toasts.live.get_mut(*at) else {
                    continue;
                };
                let blend = deep.min(1.0);
                let height = card.height + (front_h - card.height) * blend;
                let seat = match place.low {
                    true => place.corner.y - PEEK * deep - height,
                    false => place.corner.y + PEEK * deep,
                };
                let width = match *deep < 0.5 {
                    true => card.width,
                    false => (front_w - 2.0 * NARROW * deep).max(40.0).min(front_w),
                };
                let mut rect =
                    Rect::from_min_size(pos2(cx - width / 2.0, seat), vec2(width, height));
                let (shift, mut alpha, scale) = travel(live, place);
                alpha *= (1.0 - 0.3 * deep).max(0.0);
                let leads = *deep < 0.5 && !live.going();
                let mut pulled = 0.0;
                if leads {
                    let g = grab(ui, live, (rect, card), place.now);
                    let resp = g.resp;
                    pulled = g.shown;
                    hover |= resp.contains_pointer() || live.dragging;
                    if resp.hovered() && !live.dragging && !g.on_controls {
                        let icon = if live.click.is_some() || up > 1 {
                            CursorIcon::PointingHand
                        } else {
                            CursorIcon::Grab
                        };
                        ctx.set_cursor_icon(icon);
                    }
                    if resp.clicked() && !g.on_controls && live.click.is_some() {
                        if let Some(jump) = live.click.clone() {
                            out.push(Sent::Ui(jump));
                            out.push(Sent::Ui(UiCommand::CloseToast(live.id)));
                        }
                        return hover;
                    }
                    if resp.clicked() && up > 1 && !g.on_controls {
                        toasts.open = true;
                        return hover;
                    }
                }
                rect = rect.translate(shift + vec2(pulled, 0.0));
                let faded = alpha * (1.0 - (pulled.abs() / place.width).min(0.6));
                let content = (1.0 - deep).clamp(0.0, 1.0);
                if let Some(live) = toasts.live.get(*at) {
                    paint(ui, rect, live, card, (faded, content, scale), out);
                }
            }
            hover
        });
    area.inner
}

/// The stack opened: a short list, newest on top, scrolling past its cap.
pub(super) fn open(
    ctx: &Context,
    toasts: &mut Toasts,
    place: &Place,
    shown: f32,
    out: &mut Commands,
) -> bool {
    let t = Tokens::get(ctx);
    if ctx.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        toasts.open = false;
    }
    for live in toasts.live.iter_mut() {
        live.listed = true;
    }
    let panel_w = place.width.clamp(320.0, super::WIDTH);
    let inner = panel_w - 2.0 * PANEL_PAD;
    let cards: Vec<Card> = toasts
        .live
        .iter()
        .rev()
        .map(|live| card::measure(ctx, live, inner, &t))
        .collect();
    let tall = (place.room * LIST_SHARE).clamp(120.0, LIST_MAX);
    let rise = (1.0 - shown) * 10.0;
    let last = ctx.memory(|m| m.area_rect(Id::unique("toasts-open")));
    let aside = place.aside(last);
    let pivot = match place.low {
        true => Align2::CENTER_BOTTOM,
        false => Align2::CENTER_TOP,
    };
    let centre = match place.low {
        true => place.corner.x - panel_w / 2.0,
        false => place.corner.x - place.width / 2.0,
    };
    let anchor_y = match place.low {
        true => place.corner.y + rise,
        false => place.corner.y - rise,
    };
    let area = z_order::area(ctx, Tier::Notification, Id::unique("toasts-open"))
        .interactable(takes_pointer(ctx, toasts, aside, last))
        .pivot(pivot)
        .fixed_pos(pos2(centre, anchor_y))
        .show(ctx, |ui| {
            ui.set_opacity(
                shown * faint(ctx, Id::unique("toasts-open"), aside) * place.anchor_fade,
            );
            Frame::new()
                .fill(t.glass)
                .stroke(Stroke::new(1.0, t.line))
                .corner_radius(CornerRadius::from(18.0))
                .shadow(ui.style().visuals.popup_shadow)
                .inner_margin(Margin::same(PANEL_PAD as i8))
                .show(ui, |ui| {
                    ui.set_width(inner);
                    header(ui, toasts, &t, out);
                    ui.add_space(SPACE);
                    ScrollArea::vertical()
                        .max_height(tall)
                        .auto_shrink([false, true])
                        .show(ui, |ui| list(ui, toasts, &cards, place, out));
                });
        });
    toasts.seen = Some(area.response.rect);
    let pressed = ctx.input(|i| i.pointer.any_pressed());
    if pressed && !area.response.contains_pointer() {
        toasts.open = false;
    }
    area.response.contains_pointer() || toasts.open
}

fn header(ui: &mut Ui, toasts: &mut Toasts, t: &Tokens, out: &mut Commands) {
    ui.horizontal(|ui| {
        ui.add_space(4.0);
        ui.label(
            RichText::new("Notifications")
                .size(t.text)
                .strong()
                .color(t.ink),
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if shared::small_icon_button(ui, Icon::ChevronUp, "Show less").clicked() {
                toasts.open = false;
            }
            let clear = Button::new(
                RichText::new("Clear all")
                    .size(t.text_small)
                    .color(t.accent),
            )
            .frame_when_inactive(false);
            if ui.add(clear).clicked() {
                out.push(Sent::Ui(UiCommand::ClearToasts));
            }
        });
    });
}

fn list(ui: &mut Ui, toasts: &mut Toasts, cards: &[Card], place: &Place, out: &mut Commands) {
    let t = Tokens::get(ui.ctx());
    ui.spacing_mut().item_spacing.y = SPACE;
    let count = toasts.live.len();
    let rows = cards.len();
    for (n, card) in cards.iter().enumerate() {
        let Some(live) = count
            .checked_sub(n + 1)
            .and_then(|at| toasts.live.get_mut(at))
        else {
            continue;
        };
        let (rect, _) =
            ui.allocate_exact_size(vec2(ui.available_width(), card.height), Sense::hover());
        let (shift, alpha, scale) = travel(live, place);
        let pulled = match live.going() {
            true => 0.0,
            false => {
                let grabbed = grab(ui, live, (rect, card), place.now);
                if grabbed.resp.clicked() && !grabbed.on_controls {
                    if let Some(jump) = live.click.clone() {
                        out.push(Sent::Ui(jump));
                        out.push(Sent::Ui(UiCommand::CloseToast(live.id)));
                    } else {
                        toasts.open = true;
                    }
                }
                grabbed.shown
            }
        };
        let moved = rect.translate(vec2(shift.x + pulled, 0.0));
        let faded = alpha * (1.0 - (pulled.abs() / place.width).min(0.6));
        paint(ui, moved, live, card, (faded, 1.0, scale), out);
        if n + 1 < rows {
            let y = rect.bottom() + SPACE / 2.0;
            ui.painter().hline(
                (rect.left() + 10.0)..=(rect.right() - 10.0),
                y,
                Stroke::new(1.0, t.line.gamma_multiply(0.55)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mareader_engine::toast::Toast;

    fn live(born: f64, gone: Option<(f64, Exit)>) -> Live {
        Live {
            id: 1,
            toast: Toast::info("Copied"),
            times: 1,
            born: Some(born),
            left: Some(2.0),
            gone,
            drag: 0.0,
            dragging: false,
            offset: 0.0,
            listed: false,
            click: None,
        }
    }

    fn place(low: bool, now: f64) -> Place {
        Place {
            corner: pos2(1180.0, 780.0),
            low,
            anchor_fade: 1.0,
            width: 300.0,
            room: 600.0,
            now,
            fade: 0.2,
            drag: None,
        }
    }

    /// A bottom fade outro slides right, with no upward drift.
    #[test]
    fn bottom_fade_outro_slides_right_not_up() {
        let live = live(0.0, Some((9.9, Exit::Fade)));
        let (shift, alpha, _) = travel(&live, &place(true, 10.0));
        assert_eq!(shift.y, 0.0);
        assert!(shift.x > 0.0, "slides right while fading: {shift:?}");
        assert!(alpha < 0.2, "mostly faded: {alpha}");
    }

    /// A top fade outro keeps its upward drift.
    #[test]
    fn top_fade_outro_drifts_up() {
        let live = live(0.0, Some((9.9, Exit::Fade)));
        let (shift, _, _) = travel(&live, &place(false, 10.0));
        assert_eq!(shift.x, 0.0);
        assert!(shift.y < 0.0, "drifts up while fading: {shift:?}");
    }

    /// A swipe outro flies purely right, no vertical settle left in it.
    #[test]
    fn swipe_outro_flies_straight_right() {
        // Born just now, so the entering settle still offsets it.
        let live = live(9.95, Some((9.98, Exit::Swipe(40.0))));
        let (shift, _, _) = travel(&live, &place(true, 10.08));
        assert_eq!(shift.y, 0.0);
        assert!(shift.x > 40.0, "thrown right from the drag: {shift:?}");
    }
}
