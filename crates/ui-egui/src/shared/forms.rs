//! Shared egui form controls: switches, steppers, choice grids, and combos.

use egui::{Color32, CornerRadius, Id, Rect, Response, Sense, Stroke, Ui, Vec2, pos2, vec2};

use crate::icons::Icon;
use crate::shared::engine;
use crate::theme::Tokens;
use mareader_choreo::Ease;

use super::buttons::small_icon_button;

pub(super) const SWITCH: Vec2 = vec2(36.0, 20.0);

/// Stock selectable buttons, `cols` to a row, sharing the width.
pub fn choices<T: Copy + PartialEq>(
    ui: &mut Ui,
    value: &mut T,
    all: &[T],
    label: impl Fn(T) -> &'static str,
    cols: usize,
) {
    for row in all.chunks(cols) {
        ui.columns(cols, |cols| {
            for (ui, &v) in cols.iter_mut().zip(row) {
                let button = egui::Button::selectable(*value == v, label(v));
                if ui.add_sized([ui.available_width(), 28.0], button).clicked() {
                    *value = v;
                }
            }
        });
    }
}

/// Minus, the value, plus; laid right to left, as rows place controls.
pub fn stepper(
    ui: &mut Ui,
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
    step: f32,
    show: impl Fn(f32) -> String,
    label: &str,
) {
    let (lo, hi) = (*range.start(), *range.end());
    let up = ui.add_enabled_ui(*value < hi, |ui| {
        small_icon_button(ui, Icon::Plus, &format!("More {label}"))
    });
    let shown = egui::Label::new(show(*value));
    ui.add_sized([44.0, 24.0], shown);
    let down = ui.add_enabled_ui(*value > lo, |ui| {
        small_icon_button(ui, Icon::Minus, &format!("Less {label}"))
    });
    if up.inner.clicked() {
        *value = ((*value / step).floor() * step + step).min(hi);
    }
    if down.inner.clicked() {
        *value = ((*value / step).ceil() * step - step).max(lo);
    }
}

/// An on/off switch; `label` names it for screen readers and tests.
pub fn switch(ui: &mut Ui, on: &mut bool, label: &str) -> Response {
    let (rect, mut resp) = ui.allocate_exact_size(SWITCH, Sense::click());
    if resp.clicked() {
        *on = !*on;
        resp.mark_changed();
    }
    let (enabled, value) = (ui.is_enabled(), *on);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, enabled, value, label));
    paint_switch(ui, rect, &resp, value);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

pub(super) fn paint_switch(ui: &Ui, rect: Rect, resp: &Response, on: bool) {
    let t = Tokens::get(ui.ctx());
    let how = engine::follow_bool_with(
        ui.ctx(),
        resp.id,
        on,
        ui.ctx().global_style().animation_time,
        Ease::Out,
    );
    let (off_track, off_thumb) = switch_colors(&t, false);
    let (on_track, on_thumb) = switch_colors(&t, true);
    let mut track = off_track.lerp_to_gamma(on_track, how);
    if resp.hovered() {
        track = track.lerp_to_gamma(t.ink, 0.08);
    }
    ui.painter()
        .rect_filled(rect, CornerRadius::same(10), track);
    let x = egui::lerp(rect.left() + 10.0..=rect.right() - 10.0, how);
    let edge = Stroke::new(1.0, Color32::from_black_alpha(if t.dark { 0 } else { 28 }));
    let thumb = off_thumb.lerp_to_gamma(on_thumb, how);
    ui.painter()
        .circle(pos2(x, rect.center().y), 8.0, thumb, edge);
}

/// A switch's track and thumb colours settled at one state: off
/// reads inactive (darker track, muted thumb), on carries accent.
pub(crate) fn switch_colors(t: &Tokens, on: bool) -> (Color32, Color32) {
    let off_track = t
        .track
        .lerp_to_gamma(t.ink, if t.dark { 0.22 } else { 0.12 });
    if on {
        (t.accent, Color32::WHITE)
    } else {
        (off_track, t.muted.lerp_to_gamma(off_track, 0.5))
    }
}

/// The row a select shows: its value, and the chevron that opens it.
pub fn select_button(
    ui: &mut Ui,
    id: Id,
    shown: &egui::WidgetText,
    (width, least): (f32, f32),
    open: bool,
) -> Response {
    let icon = ui.spacing().icon_width;
    let room = width - icon - ui.spacing().icon_spacing;
    let wrap = Some(egui::TextWrapMode::Truncate);
    let text = shown
        .clone()
        .into_galley(ui, wrap, room, egui::TextStyle::Button);
    let height = (text.size().y.max(icon) + 2.0 * ui.spacing().button_padding.y).max(least);
    let (rect, _) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let resp = ui.interact(rect, id, Sense::click());
    // A combo reads as its role and its value; its row names it.
    ui.ctx().accesskit_node_builder(resp.id, |n| {
        n.set_role(egui::accesskit::Role::ComboBox);
        n.set_value(shown.text().to_owned());
    });
    let visuals = match open {
        true => ui.visuals().widgets.open,
        false => *ui.style().interact(&resp),
    };
    let inside = rect.shrink2(ui.spacing().button_padding);
    ui.painter()
        .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
    let at = egui::Align2::LEFT_CENTER.align_size_within_rect(text.size(), inside);
    ui.painter().galley(at.min, text, visuals.text_color());
    let chevron = egui::Align2::RIGHT_CENTER.align_size_within_rect(Vec2::splat(icon), inside);
    combo_chevron(ui, chevron, &visuals, open);
    resp
}

fn combo_chevron(ui: &Ui, rect: egui::Rect, visuals: &egui::style::WidgetVisuals, open: bool) {
    let icon = if open {
        Icon::ChevronUp
    } else {
        Icon::ChevronDown
    };
    let at = egui::Rect::from_center_size(rect.center(), egui::Vec2::splat(14.0));
    icon.image(ui, 14.0)
        .tint(visuals.fg_stroke.color)
        .paint_at(ui, at);
}
