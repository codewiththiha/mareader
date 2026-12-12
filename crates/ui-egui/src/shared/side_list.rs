//! Searchable side-list widget used by skills and dictionary language menus.
//!
//! Hover/click opens it; typing filters, arrows move selection, Enter picks,
//! and Escape clears before the host handles the next Escape.

use egui::{
    Context, CornerRadius, EventFilter, Id, Key, LayerId, Modifiers, Rect, Response, ScrollArea,
    Shape, Ui, pos2, vec2,
};

use crate::icons::Icon;
use crate::shared::choreo::{self, DriftSpec, Frame, IntroSpec};
use crate::shared::popup_tuning::{self, Group};
use crate::shared::{self, cascade};
use crate::theme::Tokens;
use crate::z_order::Tier;

const LIST_H: f32 = 240.0;
const FIELD_H: f32 = 34.0;
/// Room between the search field and the list it searches.
const FIELD_GAP: f32 = 7.0;
/// The field's own drift, so it floats above the menu like a satellite.
const FIELD_SEED: u32 = 0x5e1d;
/// Room a list's control may take above its rows.
const HEAD_ROOM: f32 = 64.0;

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
    /// The query the list was last filtered with.
    typed: String,
    lit: usize,
    keyboard: bool,
}

/// An open list last frame, its layer, and its field's.
#[derive(Clone, Copy)]
struct Held {
    pass: u64,
    layer: LayerId,
    field: Option<LayerId>,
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

/// Whether `layer` is the open list's or its field's, so a press keeps it.
pub fn owns(ctx: &Context, layer: Option<LayerId>) -> bool {
    let Some(layer) = layer else {
        return false;
    };
    held(ctx).is_some_and(|h| h.layer == layer || h.field == Some(layer))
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

/// Where the list sits, and how tall it may grow.
#[derive(Clone, Copy)]
struct Mode {
    place: cascade::Place,
    height: Option<f32>,
}

/// A side list straight under its row, as a select opens: press opens it.
pub fn show_below<T: Clone>(
    ui: &mut Ui,
    spec: Spec<'_, T>,
    height: Option<f32>,
    row: impl FnOnce(&mut Ui) -> Response,
    enabled: &dyn Fn(&T) -> bool,
    cell: impl FnMut(&mut Ui, &T, &str) -> bool,
) -> Shown<T> {
    let mode = Mode {
        place: cascade::Place::Below,
        height,
    };
    run(ui, spec, None, row, None, enabled, cell, mode)
}

/// A side list with an optional persistent control above its choices.
/// The control stays keyboard-accessible alongside the search field. An empty
/// search label makes the popup just the control, without a search field.
pub fn show_beside_with<T: Clone>(
    ui: &mut Ui,
    spec: Spec<'_, T>,
    parent: Option<Rect>,
    row: impl FnOnce(&mut Ui) -> Response,
    header: Option<&mut dyn FnMut(&mut Ui) -> Response>,
    cell: impl FnMut(&mut Ui, &T, &str) -> bool,
) -> Shown<T> {
    let mode = Mode {
        place: cascade::Place::Beside,
        height: None,
    };
    run(ui, spec, parent, row, header, &|_| true, cell, mode)
}

#[allow(clippy::too_many_arguments)]
fn run<T: Clone>(
    ui: &mut Ui,
    spec: Spec<'_, T>,
    parent: Option<Rect>,
    row: impl FnOnce(&mut Ui) -> Response,
    mut header: Option<&mut dyn FnMut(&mut Ui) -> Response>,
    enabled: &dyn Fn(&T) -> bool,
    cell: impl FnMut(&mut Ui, &T, &str) -> bool,
    mode: Mode,
) -> Shown<T> {
    let pass = ui.ctx().cumulative_pass_nr();
    let under = ui.painter().add(Shape::Noop);
    let resp = row(ui);
    let row_id = resp.id;
    let id = resp.id.with("side-list");
    let mut state: State = ui.data_mut(|d| d.get_temp(id)).unwrap_or_default();
    if state.pass == 0 || state.pass + 1 < pass {
        state = State::default();
    }
    state.pass = pass;
    // The field floats over last frame's list; the header keeps focus.
    let list_id = id.with("list");
    let in_header = ui.data(|d| d.get_temp::<bool>(id.with("in-header")));
    // No field until something is typed: the list takes the first keys.
    let find = id.with("find");
    let up = !spec.find.is_empty() && list_rect(ui.ctx(), list_id).is_some();
    if up && keys_free(ui, find, row_id) {
        take_typed(ui, find, &mut state.query);
    }
    let search = match spec.find.is_empty() {
        true => None,
        false => {
            let (list, focus) = (list_rect(ui.ctx(), list_id), !in_header.unwrap_or(false));
            let name = spec.find;
            field(ui, (id, name), &mut state.query, (list, focus))
        }
    };
    // The field floats over the row; only the top edge moves the list.
    let drop = match spec.find.is_empty() {
        true => 0.0,
        false => push_down(ui, resp.rect),
    };
    // Enter picks with no field up too: the list holds the keys.
    let keys_enter = match search {
        Some(ref search) => search.enter,
        None if up => ui.input_mut(|i| i.consume_key(Modifiers::NONE, Key::Enter)),
        None => false,
    };
    let cascade_spec = cascade::Spec {
        id: id.with("cascade"),
        popup_id: list_id,
        width: spec.width,
        parent,
        keep: search.as_ref().map(|s| s.rect),
        place: mode.place,
        drop,
        enter_opens: mode.place == cascade::Place::Below,
        hold_open: !state.query.is_empty(),
    };
    let outcome = cascade::show(
        ui,
        &resp,
        cascade_spec,
        |ui| {
            shared::menu_style(ui, spec.width);
            // A popup keeps its last height; the list asks for its room back.
            ui.set_max_height(mode.height.unwrap_or(LIST_H) + HEAD_ROOM);
            let top = ui.cursor().top();
            let control = header.as_mut().map(|draw| draw(ui));
            let room = mode.height.unwrap_or(LIST_H);
            let list_h = (room - (ui.cursor().top() - top)).max(40.0);
            let in_header = control.as_ref().is_some_and(|control| {
                header_focus(ui, control, spec.find.is_empty(), resp.has_focus())
            });
            ui.data_mut(|d| d.insert_temp(id.with("in-header"), in_header));
            match spec.find.is_empty() {
                true => None,
                false => {
                    let enter = keys_enter && !in_header;
                    contents(ui, &spec, &mut state, list_h, enter, enabled, cell)
                }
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
    let picked = outcome.inner.flatten();
    if picked.is_some() {
        let mut gone: Vec<LayerId> = outcome.layer.into_iter().collect();
        gone.extend(search.as_ref().map(|s| s.layer));
        field_gone(ui, id, &gone);
    }
    if let Some(layer) = outcome.layer.filter(|_| outcome.open) {
        let held = Held {
            pass,
            layer,
            field: search.as_ref().map(|s| s.layer),
        };
        mark_open(ui, &resp, spec.corners, under, held);
    }
    ui.data_mut(|d| d.insert_temp(id, state));
    // The row reads this next frame, when it draws its chevron.
    ui.data_mut(|d| d.insert_temp(row_id.with("open"), outcome.open));
    Shown { row: resp, picked }
}

/// Room the list gives up when its row sits too near the top for the field.
fn push_down(ui: &Ui, row: Rect) -> f32 {
    let floor = ui.ctx().content_rect().top();
    let above = row.bottom() - cascade::GAP - FIELD_GAP - FIELD_H;
    (floor - above).max(0.0)
}

/// Whether the keys are the list's: nothing else holds them but its row.
fn keys_free(ui: &Ui, find: Id, row: Id) -> bool {
    let Some(focused) = ui.memory(|m| m.focused()) else {
        return true;
    };
    if focused == row {
        return true;
    }
    focused != find
        && ui
            .ctx()
            .viewport(|v| v.this_pass.widgets.get(focused).is_none())
}

/// Takes what was typed with no field up, so the field opens on it.
fn take_typed(ui: &Ui, find: Id, query: &mut String) {
    let (typed, erased) = ui.input_mut(|i| {
        let mut typed = String::new();
        let mut erased = false;
        i.events.retain(|event| match event {
            egui::Event::Text(text) => {
                typed.push_str(text);
                false
            }
            egui::Event::Key {
                key: Key::Backspace,
                pressed: true,
                ..
            } => {
                erased = true;
                false
            }
            _ => true,
        });
        (typed, erased)
    });
    if typed.is_empty() && !erased {
        return;
    }
    query.push_str(&typed);
    if erased {
        query.pop();
    }
    // The caret waits after what was typed, not before it.
    let end = egui::text::CCursor::new(query.chars().count());
    let mut edit = egui::TextEdit::load_state(ui.ctx(), find).unwrap_or_default();
    edit.cursor
        .set_char_range(Some(egui::text::CCursorRange::one(end)));
    edit.store(ui.ctx(), find);
}

/// Whether the embedded control holds the keys, so the field keeps off them.
fn header_focus(ui: &Ui, control: &Response, no_search: bool, trigger_focus: bool) -> bool {
    if no_search && trigger_focus {
        control.request_focus();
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

/// The open list: its items, under their own search field; the one picked.
fn contents<T: Clone>(
    ui: &mut Ui,
    spec: &Spec<'_, T>,
    state: &mut State,
    list_h: f32,
    enter: bool,
    enabled: &dyn Fn(&T) -> bool,
    cell: impl FnMut(&mut Ui, &T, &str) -> bool,
) -> Option<T> {
    crate::z_order::register_popup(ui.ctx(), ui.layer_id());
    shared::menu_style(ui, spec.width);
    let step = arrows(ui);
    state.keyboard |= step != 0;
    if state.query != state.typed {
        state.lit = 0;
        state.typed = state.query.clone();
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

/// Where the popup named `id` rested last frame, if it was up then.
fn list_rect(ctx: &Context, id: Id) -> Option<Rect> {
    held(ctx)
        .filter(|h| h.layer.id == id)
        .and_then(|_| ctx.memory(|m| m.area_rect(id)))
        .filter(Rect::is_positive)
}

/// The list's search field, floating over it: the menu's own width.
struct Search {
    rect: Rect,
    layer: LayerId,
    /// Enter picked the lit match this frame.
    enter: bool,
}

/// The field keeping `query`: up over the list, else leaving where it stood.
///
/// A field that stops being wanted is drawn until its exit is spent, so it
/// never vanishes between two frames.
fn field(
    ui: &mut Ui,
    (id, name): (Id, &str),
    query: &mut String,
    (list, focus): (Option<Rect>, bool),
) -> Option<Search> {
    let at = id.with("field-at");
    let Some(list) = list.filter(|_| !query.is_empty()) else {
        field_gone(ui, id, &[]);
        return leave(ui, (id, name), query, at);
    };
    ui.data_mut(|d| {
        d.remove_temp::<Leaving>(id.with("field-leaving"));
        d.insert_temp(at, list);
    });
    let width = list.width();
    Some(search_above(ui, (id, name, width), query, (list, focus)))
}

/// A field that lost its list; it goes the way it arrived.
#[derive(Clone, Copy, Default)]
struct Leaving {
    /// When it began to leave.
    at: f64,
    /// The entrance seconds it had reached when it was let go.
    from: f32,
}

/// Draws the field leaving, unwound from the pose its entrance had reached.
fn leave(ui: &mut Ui, (id, name): (Id, &str), query: &mut String, at: Id) -> Option<Search> {
    let ctx = ui.ctx().clone();
    let key = id.with("field-leaving");
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let drawn = ctx
        .data(|d| d.get_temp::<u64>(id.with("field-pass")))
        .is_some_and(|last| last + 1 >= pass);
    let held = match ctx.data(|d| d.get_temp::<Leaving>(key)) {
        Some(held) => held,
        None => {
            if !drawn {
                return None;
            }
            let sent = Leaving {
                at: now,
                from: reached(&ctx, id, now),
            };
            ctx.data_mut(|d| d.insert_temp(key, sent));
            sent
        }
    };
    let spec = (IntroSpec::SATELLITE, exit_of(&ctx));
    let (frame, gone) = choreo::satellite_exit(&ctx, held.at, held.from, spec, false);
    if gone {
        ctx.data_mut(|d| {
            d.remove_temp::<Leaving>(key);
            d.remove_temp::<f64>(id.with("field-opened"));
        });
        return None;
    }
    let list = ctx.data(|d| d.get_temp::<Rect>(at))?;
    let width = list.width();
    let base = base_of(&ctx, list, width);
    Some(draw_field(ui, (id, name, width), query, base, frame, false))
}

/// How the field leaves: a fade, or the entrance wound back, as tuned.
fn exit_of(ctx: &Context) -> choreo::Exit {
    popup_tuning::exit(ctx, Group::Other, Group::Other.exit())
}

/// The entrance seconds the field had reached, held to its span.
fn reached(ctx: &Context, id: Id, now: f64) -> f32 {
    let span = IntroSpec::SATELLITE.total_span(1);
    let Some(opened) = ctx.data(|d| d.get_temp::<f64>(id.with("field-opened"))) else {
        return span;
    };
    ((now - opened).max(0.0) as f32).min(span)
}

/// Where a field rests: over its list's top edge, never off the page.
fn base_of(ctx: &Context, list: Rect, width: f32) -> Rect {
    let top = (list.top() - FIELD_GAP - FIELD_H).max(ctx.content_rect().top());
    Rect::from_min_size(pos2(list.left(), top), vec2(width, FIELD_H))
}

/// The field the list floats above: drawn before the list, so a key
/// pressed here filters the items of the same frame.
fn search_above(
    ui: &mut Ui,
    (id, name, width): (Id, &str, f32),
    query: &mut String,
    (list, focus): (Rect, bool),
) -> Search {
    let ctx = ui.ctx().clone();
    let now = ctx.input(|i| i.time);
    let opened = ctx.data_mut(|d| *d.get_temp_mut_or_insert_with(id.with("field-opened"), || now));
    let spec = (IntroSpec::SATELLITE, DriftSpec::STILL);
    let frame = choreo::satellite_frame(&ctx, opened, (0, FIELD_SEED), spec, false);
    draw_field(
        ui,
        (id, name, width),
        query,
        base_of(&ctx, list, width),
        frame,
        focus,
    )
}

/// The field at `base`, posed by `frame`; `focus` lets it take the keys.
fn draw_field(
    ui: &mut Ui,
    (id, name, width): (Id, &str, f32),
    query: &mut String,
    base: Rect,
    frame: Frame,
    focus: bool,
) -> Search {
    let ctx = ui.ctx().clone();
    let posed = choreo::pose_rect(base, frame);
    let area = crate::z_order::area(&ctx, Tier::Popover, id.with("field"))
        .fixed_pos(posed.min)
        .constrain(false);
    // Asked before the draw, so the field holds the keys this frame.
    let find = id.with("find");
    let pass = ctx.cumulative_pass_nr();
    let last = ctx.data(|d| d.get_temp::<u64>(id.with("field-pass")));
    ctx.data_mut(|d| d.insert_temp(id.with("field-pass"), pass));
    let fresh = last.is_none_or(|last| last + 1 < pass);
    let free = ctx.memory(|m| m.focused()).is_none();
    // Tab hands the keys on, so the field steps out of its way.
    if focus && ui.input(|i| i.key_pressed(Key::Tab)) {
        ctx.data_mut(|d| d.insert_temp(id.with("tabbed"), pass));
    }
    let tabbed = ctx
        .data(|d| d.get_temp::<u64>(id.with("tabbed")))
        .is_some_and(|tabbed| tabbed + 1 >= pass);
    if focus && !tabbed && (fresh || free) && !ctx.memory(|m| m.has_focus(find)) {
        ctx.memory_mut(|m| m.request_focus(find));
    }
    let shown = area.show(&ctx, |ui| {
        ui.set_width(width);
        ui.multiply_opacity(frame.opacity.clamp(0.0, 1.0));
        // The arrows move the list's light, not the focus.
        let keep = EventFilter {
            horizontal_arrows: true,
            vertical_arrows: true,
            ..EventFilter::default()
        };
        let field = shared::input(query)
            .event_filter(keep)
            .id(id.with("find"))
            .icon(Icon::Search)
            .hint(name)
            .label(name)
            .clearable(true)
            .compact()
            .width(width)
            .show(ui)
            .response;
        // Read before the keys are taken back, or Enter never counts.
        let enter = field.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
        if focus && !field.has_focus() {
            field.request_focus();
        }
        enter && focus
    });
    crate::z_order::register_popup(&ctx, shown.response.layer_id);
    Search {
        rect: shown.response.rect,
        layer: shown.response.layer_id,
        enter: shown.inner,
    }
}

/// A shut list takes its field's focus, and its rows', with it.
fn field_gone(ui: &Ui, id: Id, gone: &[LayerId]) {
    let find = id.with("find");
    let ctx = ui.ctx();
    let Some(focused) = ctx.memory(|m| m.focused()) else {
        return;
    };
    let where_ = ctx.viewport(|v| v.this_pass.widgets.get(focused).map(|w| w.layer_id));
    let here = focused == find || where_.is_some_and(|l| gone.contains(&l));
    if here {
        ctx.memory_mut(|m| m.surrender_focus(focused));
    }
}

/// For a field that has drawn nothing for a pass: let its focus go.
pub fn closed(ctx: &Context, id: Id) {
    let pass = ctx.cumulative_pass_nr();
    let last = ctx.data(|d| d.get_temp::<u64>(id.with("field-pass")));
    let gone = last.is_none_or(|last| last + 1 < pass);
    let find = id.with("find");
    if gone && ctx.memory(|m| m.has_focus(find)) {
        ctx.memory_mut(|m| m.surrender_focus(find));
    }
}

/// A field that is gone takes its focus with it, wherever it was shut.
pub fn release_unseen(ctx: &Context) {
    let Some(id) = ctx.memory(|m| m.focused()) else {
        return;
    };
    let drawn = ctx.viewport(|v| v.this_pass.widgets.get(id).is_some());
    if !drawn {
        ctx.memory_mut(|m| m.surrender_focus(id));
    }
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
