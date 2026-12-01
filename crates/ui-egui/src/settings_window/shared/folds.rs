//! Disclosure rows, revealable folds, and glow cues for Settings.

use egui::{Frame, Margin, Rect, Sense, Stroke, Ui, Vec2, pos2, vec2};

use super::super::{search, voice_model};
use super::rows::ROW_H;
use crate::icons::Icon;
use crate::shared;
use crate::theme::Tokens;

const REVEAL: &str = "settings-fold-reveal";
const GLOW: f64 = 1.6;

/// Asks the [`fold_row`] `id` to open, come into view, and glow once.
pub fn reveal(ctx: &egui::Context, id: egui::Id) {
    ctx.data_mut(|d| d.insert_temp(egui::Id::new(REVEAL), id));
}

/// The fold of a model's voices in `language`, as `fr-FR`, on its tab.
pub fn voice_fold(model: &mareader_speech::Model, language: &str) -> egui::Id {
    voice_model::fold_id(model, language)
}

/// Whether the [`fold_row`] `id` is open.
pub fn fold_open(ctx: &egui::Context, id: egui::Id) -> bool {
    ctx.data(|d| d.get_temp::<bool>(id)) == Some(true)
}

fn disclosure_inks(
    muted_closed: bool,
    hovered: bool,
    t: &Tokens,
) -> (egui::Color32, egui::Color32) {
    match (muted_closed, hovered) {
        (true, true) => (t.ink, t.ink),
        (true, false) => (t.muted, t.muted),
        (false, true) => (t.accent, t.accent),
        (false, false) => (t.ink, t.muted),
    }
}

pub(in crate::settings_window) fn disclosure(ui: &mut Ui, label: &str, hint: &str) -> bool {
    disclosure_with(ui, label, hint, true, |_| {})
}

pub(in crate::settings_window) fn disclosure_with(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    muted_closed: bool,
    trailing: impl FnOnce(&mut Ui),
) -> bool {
    let t = Tokens::get(ui.ctx());
    let id = ui.id().with(("disclosure", label));
    let mut open = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or(false);
    let size = vec2(ui.available_width(), ROW_H);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    search::touch(ui, label, &r, false);
    search::cue(ui, label, rect);
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, open, label));
    if !hint.is_empty() {
        shared::tip(&r, hint, None);
    }
    if r.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    let (ink, chevron_ink) = disclosure_inks(muted_closed, r.hovered(), &t);
    let font = egui::FontId::proportional(t.text);
    let left = pos2(rect.left(), rect.center().y);
    ui.painter()
        .text(left, egui::Align2::LEFT_CENTER, label, font, ink);
    let trail_rect = Rect::from_min_max(rect.min, pos2(rect.right() - 28.0, rect.bottom()));
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let builder = egui::UiBuilder::new().max_rect(trail_rect).layout(layout);
    ui.scope_builder(builder, trailing);
    let chevron = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let mark = Rect::from_center_size(pos2(rect.right() - 9.0, rect.center().y), Vec2::splat(16.0));
    chevron.image(ui, 16.0).tint(chevron_ink).paint_at(ui, mark);
    open
}

pub(in crate::settings_window) fn fold_row(
    ui: &mut Ui,
    id: egui::Id,
    (title, detail): (&str, &str),
) -> bool {
    let t = Tokens::get(ui.ctx());
    let kept = ui.data(|d| d.get_temp::<bool>(id));
    let mut open = kept.unwrap_or(false);
    let size = vec2(ui.available_width(), 52.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Button, true, open, title));
    let now = ui.input(|i| i.time);
    let asked = egui::Id::new(REVEAL);
    if ui.data(|d| d.get_temp::<egui::Id>(asked)) == Some(id) {
        open = true;
        ui.data_mut(|d| {
            d.remove::<egui::Id>(asked);
            d.insert_temp(id.with("glow"), now);
        });
        r.scroll_to_me(None);
    }
    if r.clicked() {
        open = !open;
    }
    if r.clicked() || kept != Some(open) {
        ui.data_mut(|d| d.insert_temp(id, open));
    }
    glow(ui, id, rect, now);
    let mid = rect.center().y;
    let ink = if r.hovered() { t.accent } else { t.ink };
    let text = Rect::from_min_max(rect.min, pos2(rect.right() - 26.0, rect.bottom()));
    let painter = ui.painter().with_clip_rect(text);
    let font = egui::FontId::proportional(t.text);
    let top = pos2(rect.left(), mid - 9.0);
    painter.text(top, egui::Align2::LEFT_CENTER, title, font, ink);
    let small = egui::FontId::proportional(t.text_small);
    let below = pos2(rect.left(), mid + 9.0);
    painter.text(below, egui::Align2::LEFT_CENTER, detail, small, t.muted);
    let chevron = if open {
        Icon::ChevronDown
    } else {
        Icon::ChevronRight
    };
    let mark = Rect::from_center_size(pos2(rect.right() - 9.0, mid), Vec2::splat(16.0));
    chevron.image(ui, 16.0).tint(t.muted).paint_at(ui, mark);
    open
}

pub(in crate::settings_window) fn glow(ui: &Ui, id: egui::Id, rect: Rect, now: f64) {
    let Some(from) = ui.data(|d| d.get_temp::<f64>(id.with("glow"))) else {
        return;
    };
    let age = now - from;
    if !(0.0..GLOW).contains(&age) {
        return;
    }
    let t = Tokens::get(ui.ctx());
    let fade = 1.0 - (age / GLOW) as f32;
    let pulse = 0.6 + 0.4 * (age * std::f64::consts::TAU * 1.25).cos() as f32;
    let strength = (fade * pulse).clamp(0.0, 1.0);
    let spot = rect.expand2(vec2(6.0, 0.0));
    let fill = t.accent_soft.gamma_multiply(strength);
    let edge = Stroke::new(1.5, t.accent.gamma_multiply(strength));
    (ui.painter()).rect(spot, t.radius, fill, edge, egui::StrokeKind::Inside);
    ui.ctx().request_repaint();
}

pub(in crate::settings_window) fn folded(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::new()
        .inner_margin(Margin {
            left: 14,
            ..Margin::ZERO
        })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui);
        });
}
