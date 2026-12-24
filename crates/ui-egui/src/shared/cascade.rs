//! Shared hover-grace, click-pin, Escape-fold, and edge-flip cascade popup.

use egui::{
    Context, Id, Key, LayerId, Modifiers, Popup, PopupCloseBehavior, Rect, RectAlign, Response, Ui,
    pos2,
};

use super::popovers::POPUP_SENSE;
use super::popup::{self, Look};
use super::popup_tuning::Group;

/// Hover grace in seconds before an unpinned cascade popup folds.
pub const GRACE: f64 = 0.24;

/// Room between a row and the popup it opens.
pub const GAP: f32 = 4.0;

#[derive(Clone, Default)]
struct State {
    pass: u64,
    over: Option<f64>,
    pinned: bool,
    hush: bool,
}

/// Where a popup sits against the row that opens it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// Beside the row, as a submenu: hover opens it after the grace.
    #[default]
    Beside,
    /// Straight under the row, as a select: only a press opens it.
    Below,
}

/// Configuration for a popup anchored to `trigger`.
pub struct Spec {
    pub id: Id,
    pub popup_id: Id,
    pub width: f32,
    pub parent: Option<Rect>,
    /// Another surface, such as a floating field, that keeps this one open.
    pub keep: Option<Rect>,
    pub place: Place,
    /// Room kept between the row and the popup, for a floating field.
    pub drop: f32,
    pub enter_opens: bool,
    pub hold_open: bool,
    /// How it arrives: a search list blooms, every other menu is drawn at once.
    pub look: Look,
}

/// Result of one frame of [`show`].
pub struct Outcome<R> {
    pub open: bool,
    pub reset: bool,
    pub layer: Option<LayerId>,
    pub inner: Option<R>,
}

/// Runs hover-grace, click pinning, Escape folding, and side placement.
pub fn show<R>(
    ui: &mut Ui,
    trigger: &Response,
    spec: Spec,
    body: impl FnOnce(&mut Ui) -> R,
    should_close: impl FnOnce(&R) -> bool,
) -> Outcome<R> {
    let (now, pass) = (ui.input(|i| i.time), ui.ctx().cumulative_pass_nr());
    let (mut state, open, mut reset) = advance_trigger(ui, trigger, &spec, now, pass);
    let (place, drop) = (spec.place, spec.drop);
    let popup = popup_beside(
        trigger,
        spec.popup_id,
        open,
        spec.width,
        spec.parent,
        place,
        drop,
    );
    // Siblings in one menu replace each other at once; the menu itself stays.
    let stack = ui.layer_id().id.with("submenu-stack");
    let shown = popup::show_in_stack_as(popup, stack, spec.look, Group::Other, |ui| {
        crate::z_order::register_popup(ui.ctx(), ui.layer_id());
        let out = body(ui);
        (ui.layer_id(), out)
    });
    if let Some(rect) = shown.as_ref().map(|s| s.response.rect) {
        // A submenu opened from inside this popup is part of it, for a press.
        keep_under(ui.ctx(), ui.layer_id(), rect);
    }
    let (pos, pressed) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.any_pressed()));
    let hover = pos.or_else(|| ui.ctx().pointer_hover_pos());
    let kept = spec
        .keep
        .is_some_and(|keep| hover.is_some_and(|p| keep.contains(p)));
    let under = shown.as_ref().is_some_and(|s| {
        deeper(ui.ctx(), s.inner.0)
            .iter()
            .any(|under| hover.is_some_and(|p| under.contains(p)))
    });
    // The remembered area holds too, so a hover never drops the popup.
    let up = ui
        .ctx()
        .memory(|m| m.area_rect(spec.popup_id))
        .filter(|r| r.is_positive())
        .or_else(|| shown.as_ref().map(|s| s.response.rect));
    let inside = kept
        || under
        || shown.as_ref().is_some_and(|s| {
            // The row and its popup hold as one band: no vanish mid-transit.
            let reach = s.response.rect.union(trigger.rect);
            s.response.contains_pointer()
                || hover.is_some_and(|p| reach.contains(p) || up.is_some_and(|r| r.contains(p)))
        });
    if inside && spec.place == Place::Beside {
        state.over = Some(now);
    }
    let away = pressed && !inside && !trigger.contains_pointer();
    let inner_esc = !reset && open && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape));
    let done = shown.as_ref().is_some_and(|s| should_close(&s.inner.1));
    if away || inner_esc || done {
        state = State {
            pass,
            hush: inner_esc,
            ..State::default()
        };
        reset = true;
    }
    schedule_linger(ui, &state, spec.hold_open, now);
    ui.data_mut(|d| d.insert_temp(spec.id, state));
    Outcome {
        open: open && shown.is_some(),
        reset,
        layer: shown.as_ref().map(|s| s.inner.0),
        inner: shown.map(|s| s.inner.1),
    }
}

fn advance_trigger(
    ui: &Ui,
    trigger: &Response,
    spec: &Spec,
    now: f64,
    pass: u64,
) -> (State, bool, bool) {
    // A greyed-out row never opens, however long the pointer rests on it.
    if !ui.is_enabled() {
        let shut = State {
            pass,
            ..State::default()
        };
        return (shut, false, true);
    }
    let mut state: State = ui.data_mut(|d| d.get_temp(spec.id)).unwrap_or_default();
    if state.pass == 0 || state.pass + 1 < pass {
        state = State::default();
    }
    state.pass = pass;
    state.hush &= trigger.contains_pointer();
    if spec.place == Place::Beside && trigger.contains_pointer() && !state.hush {
        state.over = Some(now);
    }
    ui.ctx()
        .data_mut(|d| d.insert_temp(trigger.id.with("submenu-trigger"), true));
    let right =
        trigger.has_focus() && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::ArrowRight));
    let enter = spec.enter_opens
        && trigger.has_focus()
        && ui.input(|i| i.key_pressed(Key::Enter) || i.key_pressed(Key::Space));
    let mut folded = false;
    if right || enter {
        state.pinned = true;
    } else if trigger.clicked() {
        state.pinned = !state.pinned;
        folded = !state.pinned && spec.place == Place::Below;
    }
    // Hover linger carries a beside menu across its gap; a list under
    // its row is pin-held, so a second press folds it outright.
    let lingers = spec.place == Place::Beside && state.over.is_some_and(|t0| now - t0 < GRACE);
    let mut open = state.pinned || spec.hold_open || lingers;
    let mut reset = false;
    if folded {
        open = false;
        reset = true;
    }
    if open && ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Escape)) {
        state = State {
            pass,
            hush: true,
            ..State::default()
        };
        open = false;
        reset = true;
    }
    (state, open, reset)
}

/// Whether a popup opened from inside `layer` is up: that layer's submenu.
pub fn submenu_open(ctx: &Context, layer: LayerId) -> bool {
    !deeper(ctx, layer).is_empty()
}

/// Notes a surface of `layer`'s own — its field, say — that a press keeps.
pub fn keep_open(ctx: &Context, layer: LayerId, rect: Rect) {
    keep_under(ctx, layer, rect);
}

fn under_id(layer: LayerId) -> Id {
    Id::unique(("cascade-under", layer))
}

/// Notes that `rect`, opened from inside `layer`, is that surface's own.
fn keep_under(ctx: &Context, layer: LayerId, rect: Rect) {
    let pass = ctx.cumulative_pass_nr();
    let mut all: Vec<Rect> = ctx
        .data(|d| d.get_temp::<(u64, Vec<Rect>)>(under_id(layer)))
        .filter(|(at, _)| *at == pass)
        .map(|(_, rects)| rects)
        .unwrap_or_default();
    all.push(rect);
    ctx.data_mut(|d| d.insert_temp(under_id(layer), (pass, all)));
}

/// Popups opened from inside `layer` this frame, if any are up.
fn deeper(ctx: &Context, layer: LayerId) -> Vec<Rect> {
    let pass = ctx.cumulative_pass_nr();
    ctx.data(|d| d.get_temp::<(u64, Vec<Rect>)>(under_id(layer)))
        .filter(|(at, _)| at + 1 >= pass)
        .map(|(_, rects)| rects)
        .unwrap_or_default()
}

fn schedule_linger(ui: &Ui, state: &State, hold_open: bool, now: f64) {
    if state.pinned || hold_open {
        return;
    }
    if let Some(t0) = state.over {
        let left = GRACE - (now - t0);
        if left > 0.0 {
            ui.ctx().request_repaint_after_secs(left as f32);
        }
    }
}

/// Positions a popup beside or under `trigger`, outside `parent` if it can.
pub fn popup_beside<'a>(
    trigger: &Response,
    popup_id: Id,
    open: bool,
    width: f32,
    parent: Option<Rect>,
    place: Place,
    drop: f32,
) -> Popup<'a> {
    if place == Place::Below {
        return Popup::from_response(trigger)
            .id(popup_id)
            .open(open)
            .sense(POPUP_SENSE)
            .close_behavior(PopupCloseBehavior::IgnoreClicks)
            .align(RectAlign::BOTTOM_START)
            .gap(GAP + drop)
            .width(width);
    }
    let mut popup = Popup::from_response(trigger)
        .id(popup_id)
        .open(open)
        .sense(POPUP_SENSE)
        .align(RectAlign::RIGHT_START)
        .gap(GAP)
        .width(width);
    let ctx = &trigger.ctx;
    if let Some(parent) = parent {
        let actual_w = ctx
            .memory(|m| m.area_rect(popup_id))
            .map_or(width + 14.0, |r| r.width());
        let room = ctx.content_rect();
        let right = room.right() - parent.right();
        let left = parent.left() - room.left();
        let anchor = Rect::from_min_max(
            pos2(parent.left(), trigger.interact_rect.top()),
            pos2(parent.right(), trigger.interact_rect.bottom()),
        );
        let side = if right >= actual_w + GAP || (left < actual_w + GAP && right >= left) {
            RectAlign::RIGHT_START
        } else {
            RectAlign::LEFT_START
        };
        popup = popup.anchor(anchor).align(side).align_alternatives(&[]);
    }
    popup
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Context, RawInput, Sense, vec2};

    /// Two frames with the pointer on the row: egui learns the layer first.
    fn hovered(ctx: &Context, enabled: bool) -> bool {
        let mut open = false;
        for frame in 0..2 {
            let input = RawInput {
                time: Some(f64::from(frame) * 0.016),
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
                events: vec![egui::Event::PointerMoved(pos2(20.0, 20.0))],
                ..Default::default()
            };
            let mut full = ctx.run_ui(input, |ui| {
                if !enabled {
                    ui.disable();
                }
                let (_, trigger) = ui.allocate_exact_size(vec2(80.0, 30.0), Sense::click());
                if enabled && frame == 1 {
                    assert!(trigger.contains_pointer(), "the pointer rests on it");
                }
                let spec = Spec {
                    id: Id::unique("row"),
                    popup_id: Id::unique("list"),
                    width: 120.0,
                    parent: None,
                    keep: None,
                    place: Place::Beside,
                    drop: 0.0,
                    enter_opens: false,
                    hold_open: false,
                    look: Look::Still,
                };
                open = show(ui, &trigger, spec, |ui| ui.label("choice"), |_| false).open;
            });
            full.textures_delta.clear();
        }
        open
    }

    /// Full presses on the row, openness after each press settles.
    fn press_opens(ctx: &Context, place: Place) -> Vec<bool> {
        let on = pos2(20.0, 15.0);
        let (mut frame, mut opens) = (0u64, Vec::new());
        let open = std::cell::Cell::new(false);
        let mut act = |events: Vec<egui::Event>| {
            frame += 1;
            let input = RawInput {
                time: Some(frame as f64 * 0.016),
                screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
                events,
                ..Default::default()
            };
            let mut full = ctx.run_ui(input, |ui| {
                let (_, trigger) = ui.allocate_exact_size(vec2(80.0, 30.0), Sense::click());
                let spec = Spec {
                    id: Id::unique("row"),
                    popup_id: Id::unique("list"),
                    width: 120.0,
                    parent: None,
                    keep: None,
                    place,
                    drop: 0.0,
                    enter_opens: true,
                    hold_open: false,
                    look: Look::Still,
                };
                open.set(show(ui, &trigger, spec, |ui| ui.label("choice"), |_| false).open);
            });
            full.textures_delta.clear();
        };
        let press = |down: bool| egui::Event::PointerButton {
            pos: on,
            button: egui::PointerButton::Primary,
            pressed: down,
            modifiers: egui::Modifiers::NONE,
        };
        act(vec![egui::Event::PointerMoved(on)]);
        act(vec![]);
        for _ in 0..3 {
            act(vec![press(true)]);
            act(vec![press(false)]);
            act(vec![]);
            opens.push(open.get());
        }
        opens
    }

    #[test]
    fn a_second_press_folds_a_pressed_open_list() {
        let opens = press_opens(&Context::default(), Place::Below);
        assert_eq!(opens, vec![true, false, true], "press toggles the list");
    }

    #[test]
    fn a_resting_pointer_opens_a_live_row() {
        assert!(hovered(&Context::default(), true), "hover opens it");
    }

    #[test]
    fn a_greyed_out_row_never_opens_under_the_pointer() {
        assert!(!hovered(&Context::default(), false), "disabled stays shut");
    }
}
