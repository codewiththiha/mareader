//! Shared searchable dropdowns, framed picker triggers, and option rows.

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Color32, CornerRadius, CursorIcon, FontId, Id, Popup, PopupCloseBehavior, Rect, RectAlign,
    Response, Sense, Stroke, StrokeKind, Ui, Vec2, WidgetInfo, WidgetType, pos2, vec2,
};

use crate::icons::Icon;
use crate::shared::engine;
use crate::side_list::{self, Spec};
use crate::theme::{self, Tokens};

use super::{POPUP_SENSE, combo};

/// Shared height of a custom picker option or branch row.
pub const OPTION_H: f32 = 30.0;

/// Configuration for a searchable combo-box popup backed by [`side_list`].
pub struct ComboSpec<'a, T> {
    pub items: &'a [(T, String)],
    pub find: &'a str,
    pub none: &'a str,
    pub combo_width: f32,
    pub list_width: f32,
    pub max_height: Option<f32>,
}

impl<'a, T> ComboSpec<'a, T> {
    pub fn new(items: &'a [(T, String)], find: &'a str, none: &'a str, width: f32) -> Self {
        Self {
            items,
            find,
            none,
            combo_width: width,
            list_width: width,
            max_height: None,
        }
    }

    pub fn list_width(mut self, width: f32) -> Self {
        self.list_width = width;
        self
    }

    pub fn max_height(mut self, height: f32) -> Self {
        self.max_height = Some(height);
        self
    }
}

/// Shows a searchable combo box with custom row rendering and enablement.
pub fn select_with<T: Clone>(
    ui: &mut Ui,
    salt: impl egui::AsIdSalt,
    search_id: Id,
    shown: impl Into<egui::WidgetText>,
    spec: ComboSpec<'_, T>,
    enabled: &dyn Fn(&T) -> bool,
    mut cell: impl FnMut(&mut Ui, &T, &str) -> bool,
) -> (Option<T>, Response) {
    let mut picked = None;
    // A list that has drawn nothing for a frame lets its field's focus go.
    side_list::closed(ui.ctx(), search_id);
    // A press on the list's floating field is not a press outside it.
    let at = ui.input(|i| i.pointer.interact_pos());
    let on = at.and_then(|p| ui.ctx().layer_id_at(p));
    let close = match side_list::owns(ui.ctx(), on) {
        true => PopupCloseBehavior::IgnoreClicks,
        false => PopupCloseBehavior::CloseOnClickOutside,
    };
    let mut c = combo(salt)
        .selected_text(shown)
        .width(spec.combo_width)
        .wrap_mode(egui::TextWrapMode::Truncate)
        .close_behavior(close);
    if let Some(h) = spec.max_height {
        c = c.height(h);
    }
    let response = c
        .show_ui(ui, |ui| {
            let list_spec = Spec {
                items: spec.items,
                find: spec.find,
                none: spec.none,
                width: spec.list_width,
                corners: CornerRadius::same(6),
            };
            picked = side_list::dropdown(ui, search_id, list_spec, enabled, &mut cell);
            if picked.is_some() {
                ui.close();
            }
        })
        .response;
    (picked, response)
}

/// A single-choice dropdown; typing filters, arrows move, and Enter picks.
pub fn select<T: Clone + PartialEq>(
    ui: &mut Ui,
    id: Id,
    shown: impl Into<egui::WidgetText>,
    width: f32,
    chosen: &mut T,
    items: &[(T, String)],
) -> Response {
    let spec = ComboSpec::new(items, "Find an option", "No options match", width);
    let (picked, mut response) = select_with(
        ui,
        id,
        id.with("search"),
        shown,
        spec,
        &|_| true,
        |ui, value, name| {
            let t = Tokens::get(ui.ctx());
            picker_option(ui, *chosen == *value, name, &t)
        },
    );
    if let Some(value) = picked {
        *chosen = value;
        response.mark_changed();
    }
    response
}

/// One choice in a custom picker's list; true when picked.
pub fn picker_option(ui: &mut Ui, on: bool, text: &str, t: &Tokens) -> bool {
    picker_option_row(ui, on, text, t).clicked()
}

/// The same row, kept whole for a tip or a disabled hover.
pub fn picker_option_row(ui: &mut Ui, on: bool, text: &str, t: &Tokens) -> Response {
    let size = vec2(ui.available_width(), OPTION_H);
    let (_, r) = ui.allocate_exact_size(size, Sense::click());
    let dim = !ui.is_enabled();
    let row = Row {
        on: on && !dim,
        lit: r.hovered() && !dim,
        dim,
        mark: (on && !dim).then_some((Icon::Check, t.accent)),
        reserve: 0.0,
    };
    paint_picker_row(ui, &r, text, row, t);
    r.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, on, text));
    r
}

/// A choice with a control of its own at the row's right, inside `reserve`.
pub fn picker_option_with(
    ui: &mut Ui,
    on: bool,
    text: &str,
    t: &Tokens,
    reserve: f32,
    extra: impl FnOnce(&mut Ui),
) -> bool {
    let size = vec2(ui.available_width(), OPTION_H);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let row = Row {
        on,
        lit: r.hovered(),
        dim: false,
        mark: None,
        reserve,
    };
    paint_picker_row(ui, &r, text, row, t);
    let kept = Rect::from_min_max(
        pos2(rect.right() - reserve, rect.top()),
        pos2(rect.right() - 8.0, rect.bottom()),
    );
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(kept).layout(layout));
    child.spacing_mut().item_spacing.x = 2.0;
    extra(&mut child);
    r.widget_info(|| WidgetInfo::selected(WidgetType::SelectableLabel, true, on, text));
    r.clicked()
}

/// A picker row that opens cascading choices beside it.
pub fn picker_branch(ui: &mut Ui, r: &Response, on: bool, text: &str, t: &Tokens) {
    let row = Row {
        on,
        lit: r.hovered(),
        dim: false,
        mark: Some((Icon::ChevronRight, t.muted)),
        reserve: 0.0,
    };
    paint_picker_row(ui, r, text, row, t);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, text));
}

/// What one picker row shows: its state, its mark, room for a control.
struct Row {
    on: bool,
    lit: bool,
    dim: bool,
    mark: Option<(Icon, Color32)>,
    /// Kept free at the right for the caller's own control.
    reserve: f32,
}

fn paint_picker_row(ui: &mut Ui, r: &Response, text: &str, row: Row, t: &Tokens) {
    let Row {
        on,
        lit,
        dim,
        mark,
        reserve,
    } = row;
    let rect = r.rect;
    if lit {
        ui.painter().rect_filled(rect, t.radius - 2.0, t.hover);
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let ink = match (on, dim) {
        (_, true) => t.muted,
        (true, false) => t.accent,
        _ => t.ink,
    };
    let font = if on {
        theme::medium(t.text)
    } else {
        FontId::proportional(t.text)
    };
    let ends = reserve + if mark.is_some() { 30.0 } else { 14.0 };
    let room = rect.width() - 10.0 - ends;
    let galley = ui
        .painter()
        .layout_job(truncate_line(text, font, ink, room));
    let at = pos2(rect.left() + 10.0, rect.center().y - galley.size().y * 0.5);
    ui.painter().galley(at, galley, ink);
    if let Some((icon, tint)) = mark {
        let tick = Rect::from_center_size(
            pos2(rect.right() - 18.0, rect.center().y),
            Vec2::splat(14.0),
        );
        icon.image(ui, 14.0).tint(tint).paint_at(ui, tick);
    }
}

fn truncate_line(text: &str, font: FontId, ink: Color32, width: f32) -> LayoutJob {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, ink);
    job.wrap = TextWrapping::truncate_at_width(width.max(8.0));
    job
}

/// Framed dropdown trigger that stays open when clicking a child side-list.
pub fn picker_box(
    ui: &mut Ui,
    (id, name): (Id, &str),
    size: Vec2,
    shown: &str,
    t: &Tokens,
    list: impl FnOnce(&mut Ui),
) -> Response {
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let open = Popup::is_id_open(ui.ctx(), id);
    let lit = engine::follow_bool(ui.ctx(), id.with("lit"), r.hovered() || open, 0.1);
    let fill = t.surface.lerp_to_gamma(t.hover, lit);
    let edge = Stroke::new(
        1.0,
        t.line.lerp_to_gamma(t.accent, if open { 0.7 } else { 0.0 }),
    );
    ui.painter()
        .rect(rect, t.radius, fill, edge, StrokeKind::Inside);
    let font = FontId::proportional(t.text);
    let room = rect.width() - 12.0 - 26.0;
    let galley = ui
        .painter()
        .layout_job(truncate_line(shown, font, t.ink, room));
    let at = pos2(rect.left() + 12.0, rect.center().y - galley.size().y * 0.5);
    ui.painter().galley(at, galley, t.ink);
    let chevron = if open {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    };
    let spot = Rect::from_center_size(
        pos2(rect.right() - 16.0, rect.center().y),
        Vec2::splat(14.0),
    );
    chevron.image(ui, 14.0).tint(t.muted).paint_at(ui, spot);
    if r.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    r.widget_info(|| WidgetInfo::labeled(WidgetType::ComboBox, true, name));
    let width = rect.width().max(160.0);
    let at = ui.input(|i| i.pointer.interact_pos());
    let on = at.and_then(|p| ui.ctx().layer_id_at(p));
    let close = match side_list::owns(ui.ctx(), on) {
        true => PopupCloseBehavior::IgnoreClicks,
        false => PopupCloseBehavior::CloseOnClick,
    };
    let popup = Popup::from_toggle_button_response(&r)
        .id(id)
        .sense(POPUP_SENSE)
        .close_behavior(close)
        .align(RectAlign::BOTTOM_START)
        .gap(4.0)
        .width(width);
    super::popup::show(popup, |ui| {
        ui.spacing_mut().item_spacing.y = 1.0;
        ui.set_min_width(width - 12.0);
        list(ui);
    });
    r
}
