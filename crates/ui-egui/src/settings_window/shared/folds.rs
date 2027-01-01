//! Disclosure rows and the indent under a fold, for Settings.

use egui::{Frame, Margin, Rect, Sense, Ui, pos2, vec2};

use super::super::{search, voice_model};
use super::rows::ROW_H;
use crate::fold::{self, Fold};
use crate::shared;
use crate::theme::Tokens;

pub(in crate::settings_window) use crate::fold::glow;
pub use crate::fold::reveal;

/// Whether the fold `id` is open; a fold starts shut.
pub fn fold_open(ctx: &egui::Context, id: egui::Id) -> bool {
    crate::fold::is_open(ctx, id, false)
}

/// The fold of a model's voices in `language`, as `fr-FR`, on its tab.
pub fn voice_fold(model: &mareader_speech::Model, language: &str) -> egui::Id {
    voice_model::fold_id(model, language)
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

/// A settings disclosure row with shared fold state and trailing controls.
pub(in crate::settings_window) fn disclosure_with(
    ui: &mut Ui,
    label: &str,
    hint: &str,
    muted_closed: bool,
    trailing: impl FnOnce(&mut Ui),
) -> (egui::Id, Fold) {
    let t = Tokens::get(ui.ctx());
    let id = ui.scope_id().with(("disclosure", label));
    let open_id = id.with("open");
    let mut open = ui
        .data(|d| d.get_temp::<bool>(open_id))
        .unwrap_or(false);
    let size = vec2(ui.available_width(), ROW_H);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    if r.clicked() {
        open = !open;
        ui.data_mut(|d| d.insert_temp(open_id, open));
    }
    let fold = fold::state(ui.ctx(), id, open);
    search::touch(ui, label, &r, false);
    search::cue(ui, label, rect);
    r.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::Button, true, fold.open, label)
    });
    if !hint.is_empty() {
        shared::tip(&r, hint, None);
    }
    let (ink, chevron_ink) = disclosure_inks(muted_closed, r.hovered(), &t);
    let font = egui::FontId::proportional(t.text);
    let left = pos2(rect.left(), rect.center().y);
    ui.painter()
        .text(left, egui::Align2::LEFT_CENTER, label, font, ink);
    let trail_rect = Rect::from_min_max(rect.min, pos2(rect.right() - 28.0, rect.bottom()));
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    let builder = egui::UiBuilder::new().max_rect(trail_rect).layout(layout);
    // The trailing scope must not move the row's own cursor.
    ui.scope_builder(builder, trailing);
    ui.advance_cursor_after_rect(rect);
    fold::paint_chevron_turn(
        ui,
        pos2(rect.right() - 12.0, rect.center().y),
        fold.how,
        chevron_ink,
    );
    (id, fold)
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
