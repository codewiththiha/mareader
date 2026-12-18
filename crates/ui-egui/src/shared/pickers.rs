//! Shared searchable dropdowns, framed picker triggers, and option rows.

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Color32, CornerRadius, CursorIcon, FontId, Id, Rect, Response, Sense, Ui, Vec2, WidgetInfo,
    pos2, vec2,
};

use crate::icons::Icon;
use crate::side_list::{self, Spec};
use crate::theme::{self, Tokens};

use super::forms;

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
    pub least_height: f32,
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
            least_height: 0.0,
        }
    }

    /// The trigger is at least `height` tall, as a page's own rows are.
    pub fn least_height(mut self, height: f32) -> Self {
        self.least_height = height;
        self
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

/// Shows a searchable select with custom row rendering and enablement.
pub fn select_with<T: Clone>(
    ui: &mut Ui,
    salt: impl egui::AsIdSalt,
    shown: impl Into<egui::WidgetText>,
    spec: ComboSpec<'_, T>,
    enabled: &dyn Fn(&T) -> bool,
    cell: impl FnMut(&mut Ui, &T, &str) -> bool,
) -> (Option<T>, Response) {
    let shown = shown.into();
    let id = ui.make_persistent_id(salt);
    let open = ui
        .data(|d| d.get_temp::<bool>(id.with("open")))
        .unwrap_or(false);
    let list = Spec {
        items: spec.items,
        find: spec.find,
        none: spec.none,
        width: spec.list_width,
        corners: CornerRadius::same(6),
    };
    let width = spec.combo_width;
    let least = spec.least_height;
    let row = move |ui: &mut Ui| forms::select_button(ui, id, &shown, (width, least), open);
    let out = side_list::show_below(ui, list, spec.max_height, row, enabled, cell);
    (out.picked, out.row)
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
    let (picked, mut response) = select_with(ui, id, shown, spec, &|_| true, |ui, v, name| {
        let t = Tokens::get(ui.ctx());
        picker_option(ui, *chosen == *v, name, &t)
    });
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
    r.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, on, text));
    r
}

/// A choice that opens a list of its own: a chevron at the row's right.
pub fn picker_option_submenu(ui: &mut Ui, text: &str, t: &Tokens) -> Response {
    let size = vec2(ui.available_width(), OPTION_H);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let row = Row {
        on: false,
        lit: r.hovered(),
        dim: false,
        mark: None,
        reserve: 20.0,
    };
    paint_picker_row(ui, &r, text, row, t);
    let chevron = Rect::from_center_size(
        pos2(rect.right() - 18.0, rect.center().y),
        Vec2::splat(12.0),
    );
    Icon::ChevronRight.paint(ui, chevron, t.muted);
    r.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, false, text));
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
    r.widget_info(|| WidgetInfo::selected(egui::Role::Button, true, on, text));
    r.clicked()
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
