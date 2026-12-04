//! Searchable side-list widget used by skills and dictionary language menus.
//!
//! Hover/click opens it; typing filters, arrows move selection, Enter picks,
//! and Escape clears before the host handles the next Escape.

use egui::{
    Context, CornerRadius, EventFilter, Id, Key, LayerId, Modifiers, Rect, Response, ScrollArea,
    Sense, Shape, Ui, UiBuilder, pos2, vec2,
};

use crate::icons::Icon;
use crate::shared::{self, cascade};
use crate::shared::engine;
use crate::theme::Tokens;

const LIST_H: f32 = 240.0;
const SLIDE: f32 = 0.16;
const FIELD_H: f32 = 34.0;

/// What a side list holds, and how it reads.
pub struct Spec<'a, T> {
    /// Its rows: what each picks, and its name.
    pub items: &'a [(T, String)],
    /// The search field's hint and name: "Find a skill".
    pub find: &'a str,
    /// Said when nothing matches: "No skill matches".
    pub none: &'a str,
    /// The list's width, narrower than the menu it opens from.
    pub width: f32,
    /// The row's corners, lit while its list shows.
    pub corners: CornerRadius,
}

/// A side list's frame: its row, whose click is also the caller's, and
/// the item picked.
pub struct Shown<T> {
    pub row: Response,
    pub picked: Option<T>,
}

/// Search query and highlight state across frames.
#[derive(Clone, Default)]
struct State {
    pass: u64,
    query: String,
    lit: usize,
    keyboard: bool,
}

/// An open list last frame, and its layer.
#[derive(Clone, Copy)]
struct Held {
    pass: u64,
    layer: LayerId,
}

fn held_id() -> Id {
    Id::new("side-list-held")
}

fn held(ctx: &Context) -> Option<Held> {
    let pass = ctx.cumulative_pass_nr();
    let held: Option<Held> = ctx.data(|d| d.get_temp(held_id()));
    held.filter(|h| h.pass + 1 >= pass)
}

/// Whether a side list is open: Escape folds it first.
pub fn holds_escape(ctx: &Context) -> bool {
    held(ctx).is_some()
}

/// Whether `layer` is the open list's, so a press there keeps its menu.
pub fn owns(ctx: &Context, layer: Option<LayerId>) -> bool {
    layer.is_some() && held(ctx).map(|h| h.layer) == layer
}

/// `spec`'s row, drawn by `row`, and its list beside it, each item drawn
/// by `cell` (true when pressed).
pub fn show<T: Clone>(
    ui: &mut Ui,
    spec: Spec<'_, T>,
    row: impl FnOnce(&mut Ui) -> Response,
    cell: impl FnMut(&mut Ui, &T, &str) -> bool,
) -> Shown<T> {
    show_beside(ui, spec, None, row, cell)
}

/// Like `show`, but keeps the list outside an enclosing menu.
pub fn show_beside<T: Clone>(
    ui: &mut Ui,
    spec: Spec<'_, T>,
    parent: Option<Rect>,
    row: impl FnOnce(&mut Ui) -> Response,
    cell: impl FnMut(&mut Ui, &T, &str) -> bool,
) -> Shown<T> {
    show_beside_with(ui, spec, parent, row, None, cell)
}

/// A side list with an optional persistent control above its choices.
/// The control stays keyboard-accessible alongside the search field. An empty
/// search label makes the popup just the control, without a search field.
pub fn show_beside_with<T: Clone>(
    ui: &mut Ui,
    spec: Spec<'_, T>,
    parent: Option<Rect>,
    row: impl FnOnce(&mut Ui) -> Response,
    mut header: Option<&mut dyn FnMut(&mut Ui) -> Response>,
    cell: impl FnMut(&mut Ui, &T, &str) -> bool,
) -> Shown<T> {
    let pass = ui.ctx().cumulative_pass_nr();
    let under = ui.painter().add(Shape::Noop);
    let resp = row(ui);
    let id = resp.id.with("side-list");
    let mut state: State = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    if state.pass == 0 || state.pass + 1 < pass {
        state = State::default();
    }
    state.pass = pass;
    let cascade_spec = cascade::Spec {
        id: id.with("cascade"),
        popup_id: id.with("list"),
        width: spec.width,
        parent,
        enter_opens: false,
        hold_open: !state.query.is_empty(),
    };
    let outcome = cascade::show(
        ui,
        &resp,
        cascade_spec,
        |ui| {
            shared::menu_style(ui, spec.width);
            let top = ui.cursor().top();
            let control = header.as_mut().map(|draw| draw(ui));
            let list_h = (LIST_H - (ui.cursor().top() - top)).max(40.0);
            let in_header = control.as_ref().is_some_and(|control| {
                header_focus(
                    ui,
                    control,
                    id.with("find"),
                    spec.find.is_empty(),
                    resp.has_focus(),
                )
            });
            match spec.find.is_empty() {
                true => None,
                false => contents(
                    ui,
                    (&spec, id),
                    &mut state,
                    list_h,
                    !in_header,
                    &|_| true,
                    cell,
                ),
            }
        },
        |picked| picked.is_some(),
    );
    if outcome.reset {
        state = State {
            pass,
            ..State::default()
        };
    }
    if let Some(layer) = outcome.layer.filter(|_| outcome.open) {
        let held = Held { pass, layer };
        mark_open(ui, &resp, spec.corners, under, held);
    }
    ui.data_mut(|d| d.insert_temp(id, state));
    Shown {
        row: resp,
        picked: outcome.inner.flatten(),
    }
}

/// Tab moves between the embedded control and search without being stolen.
fn header_focus(
    ui: &Ui,
    control: &Response,
    search: Id,
    no_search: bool,
    trigger_focus: bool,
) -> bool {
    if no_search && trigger_focus {
        control.request_focus();
    }
    let in_control = ui.memory(|m| m.has_focus(control.id));
    let in_search = ui.memory(|m| m.has_focus(search));
    if !no_search && (in_control || in_search) {
        let tab = ui.input_mut(|i| {
            i.consume_key(Modifiers::NONE, Key::Tab) || i.consume_key(Modifiers::SHIFT, Key::Tab)
        });
        if tab {
            if in_control {
                ui.memory_mut(|m| m.request_focus(search));
            } else {
                control.request_focus();
            }
        }
    }
    ui.memory(|m| m.has_focus(control.id))
}

/// Keep Escape in the open list and light its parent row.
fn mark_open(
    ui: &Ui,
    resp: &Response,
    corners: CornerRadius,
    under: egui::layers::ShapeIdx,
    held: Held,
) {
    ui.ctx().data_mut(|d| d.insert_temp(held_id(), held));
    if !resp.hovered() {
        let t = Tokens::get(ui.ctx());
        let lit = Shape::rect_filled(resp.rect, corners, t.selected);
        ui.painter().set(under, lit);
    }
}

/// Searchable contents for a dropdown, sharing the side-list keyboard and
/// type-to-search behavior. Buttons in `cell` may act without picking.
pub fn dropdown<T: Clone>(
    ui: &mut Ui,
    id: Id,
    spec: Spec<'_, T>,
    enabled: &dyn Fn(&T) -> bool,
    cell: impl FnMut(&mut Ui, &T, &str) -> bool,
) -> Option<T> {
    let pass = ui.ctx().cumulative_pass_nr();
    let mut state: State = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    let fresh = state.pass == 0 || state.pass + 1 < pass;
    if fresh {
        state = State::default();
    }
    state.pass = pass;
    let picked = contents(ui, (&spec, id), &mut state, LIST_H, fresh, enabled, cell);
    if picked.is_none() && ui.input(|i| i.pointer.any_released()) {
        ui.memory_mut(|m| m.request_focus(id.with("find")));
    }
    ui.data_mut(|d| d.insert_temp(id, state));
    picked
}

/// The open list: its search field over its items; the one picked.
fn contents<T: Clone>(
    ui: &mut Ui,
    (spec, id): (&Spec<'_, T>, Id),
    state: &mut State,
    list_h: f32,
    focus: bool,
    enabled: &dyn Fn(&T) -> bool,
    cell: impl FnMut(&mut Ui, &T, &str) -> bool,
) -> Option<T> {
    crate::z_order::register_popup(ui.ctx(), ui.layer_id());
    shared::menu_style(ui, spec.width);
    let step = arrows(ui);
    state.keyboard |= step != 0;
    let typed = state.query.clone();
    let enter = find(ui, (id, spec.find), &mut state.query, focus);
    if state.query != typed {
        state.lit = 0;
    }
    let keys = (enter, step, &mut state.lit, state.keyboard);
    list(ui, spec, &state.query, keys, list_h, enabled, cell)
}

/// Which way the arrows move the light while `searching`: down 1, up -1.
fn arrows(ui: &Ui) -> i8 {
    let press = |key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
    match (press(Key::ArrowDown), press(Key::ArrowUp)) {
        (true, _) => 1,
        (_, true) => -1,
        _ => 0,
    }
}

/// The search field, named `name`: it holds the keys while the list
/// shows, and slides in once something is typed. True when Enter picks
/// the lit match.
fn find(ui: &mut Ui, (id, name): (Id, &str), query: &mut String, focus: bool) -> bool {
    let k = engine::follow_linear(
        ui.ctx(),
        id.with("find-in"),
        f32::from(!query.is_empty()),
        SLIDE,
    );
    let width = ui.available_width();
    let (room, _) = ui.allocate_exact_size(vec2(width, FIELD_H * k), Sense::hover());
    let top = pos2(room.left(), room.bottom() - FIELD_H);
    let whole = Rect::from_min_size(top, vec2(width, FIELD_H));
    let mut child = ui.new_child(UiBuilder::new().max_rect(whole));
    // Only the top is cut while it slides; the focus glow spills sideways.
    let spill = Rect::from_min_max(room.min - vec2(6.0, 0.0), room.max + vec2(6.0, 6.0));
    let clip = match k < 1.0 {
        true => spill,
        false => spill.expand2(vec2(0.0, 6.0)),
    };
    child.set_clip_rect(clip.intersect(ui.clip_rect()));
    child.multiply_opacity(k);
    // The arrows move the light, not the focus.
    let keep = EventFilter {
        horizontal_arrows: true,
        vertical_arrows: true,
        ..EventFilter::default()
    };
    let input = shared::input(query)
        .event_filter(keep)
        .id(id.with("find"))
        .icon(Icon::Search)
        .hint(name)
        .label(name);
    let field = input.clearable(true).compact().show(&mut child).response;
    // Read before the keys are taken back, or Enter never counts.
    let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
    if focus && !field.has_focus() {
        field.request_focus();
    }
    enter
}

/// The items whose names hold `query`, as rows, the match `lit` lit
/// once moved by `step`; the one picked, the lit one with `enter`.
fn list<T: Clone>(
    ui: &mut Ui,
    spec: &Spec<'_, T>,
    query: &str,
    (enter, step, lit, keyboard): (bool, i8, &mut usize, bool),
    list_h: f32,
    enabled: &dyn Fn(&T) -> bool,
    mut cell: impl FnMut(&mut Ui, &T, &str) -> bool,
) -> Option<T> {
    let find = query.trim().to_lowercase();
    let found: Vec<&(T, String)> = (spec.items.iter())
        .filter(|(_, name)| find.is_empty() || name.to_lowercase().contains(&find))
        .collect();
    let available: Vec<usize> = found
        .iter()
        .enumerate()
        .filter_map(|(i, (item, _))| enabled(item).then_some(i))
        .collect();
    let last = available.len().saturating_sub(1);
    let moved = match step {
        1 => *lit + 1,
        -1 => lit.saturating_sub(1),
        _ => *lit,
    };
    *lit = moved.min(last);
    let active = available.get(*lit).copied();
    let mut picked = active
        .and_then(|i| found.get(i))
        .map(|(item, _)| item.clone())
        .filter(|_| enter);
    let light = Tokens::get(ui.ctx()).accent_soft;
    ScrollArea::vertical().max_height(list_h).show(ui, |ui| {
        for (i, (item, name)) in found.iter().enumerate() {
            let under = ui.painter().add(Shape::Noop);
            let top = ui.cursor().top();
            if cell(ui, item, name) && enabled(item) {
                picked = Some(item.clone());
            }
            if (find.is_empty() && !keyboard) || Some(i) != active {
                continue;
            }
            let rows = ui.min_rect();
            let rect = Rect::from_x_y_ranges(rows.x_range(), top..=rows.bottom());
            let fill = Shape::rect_filled(rect, spec.corners, light);
            ui.painter().set(under, fill);
            if step != 0 {
                ui.scroll_to_rect(rect, None);
            }
        }
        if found.is_empty() {
            shared::menu_note(ui, spec.none);
        }
    });
    picked
}
