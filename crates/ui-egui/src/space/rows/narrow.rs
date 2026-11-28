//! A phone-width vocabulary row with a two-tier information hierarchy.

use super::*;

/// A two-tier phone row keeps the lemma, meaning and actions in view.
#[allow(clippy::too_many_arguments)] // The narrow renderer shares the row's existing interaction state.
pub(super) fn show(
    ui: &mut Ui,
    row: &Row,
    is_open: bool,
    open: &mut Option<u128>,
    out: &mut Commands,
    t: &Tokens,
    selection: &mut Selection,
    scope: space::Scope,
) {
    ui.spacing_mut().item_spacing.y = 4.0;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        if chevron(ui, is_open, &row.lemma) {
            *open = if is_open { None } else { Some(row.key) };
        }
        let identity_width = (ui.available_width() - 210.0).max(48.0);
        ui.allocate_ui_with_layout(
            vec2(identity_width, 30.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let lemma = RichText::new(&row.lemma).font(theme::semibold(t.text + 2.0));
                ui.add(Label::new(lemma.color(t.ink)).truncate().selectable(false));
                look::level(ui, row.band, t);
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            actions(ui, row, out, t, selection, scope);
            status(ui, row, t);
        });
    });
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 5.0;
        let metadata = 120.0;
        let meaning_width = (ui.available_width() - metadata).max(48.0);
        ui.allocate_ui_with_layout(
            vec2(meaning_width, 24.0),
            Layout::left_to_right(Align::Center),
            |ui| {
                let meaning = RichText::new(&row.meaning)
                    .size(t.text_small + 1.0)
                    .color(t.ink);
                ui.add(Label::new(meaning).truncate().selectable(false));
            },
        );
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            via(ui, row, t);
            look::quiet(ui, &space::day(row.seen), t.text_small, t);
        });
    });
    if is_open {
        ui.horizontal(|ui| {
            ui.add_space(24.0);
            ui.vertical(|ui| sentence(ui, row, t, out));
        });
    }
}

#[allow(clippy::too_many_arguments)] // The row's event and reveal state are shared with its renderer.
pub(super) fn finish_line(
    ui: &Ui,
    row: &Row,
    rect: egui::Rect,
    hit: egui::Response,
    picked: &mut Option<(Row, egui::Rect)>,
    selection: &mut Selection,
    scope: space::Scope,
    reveal: &mut Option<(u128, bool, f64)>,
    out: &mut Commands,
    t: &Tokens,
) {
    super::super::locateglow::draw(ui, rect, row.key, reveal, t);
    pick(ui, row, rect, hit, picked, selection, scope, reveal, out);
}

#[allow(clippy::too_many_arguments)] // The row's tail shares action and sentence state.
pub(super) fn row_tail(
    ui: &mut Ui,
    row: &Row,
    is_open: bool,
    compact: bool,
    out: &mut Commands,
    t: &Tokens,
    selection: &mut Selection,
    scope: space::Scope,
) {
    if compact {
        ui.horizontal(|ui| {
            ui.add_space(LEAD - ui.spacing().item_spacing.x);
            actions(ui, row, out, t, selection, scope);
            if row.books.len() > 1 {
                books(ui, row, t, out);
            }
        });
    }
    if is_open {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.add_space(LEAD - ui.spacing().item_spacing.x);
            ui.vertical(|ui| sentence(ui, row, t, out));
        });
    }
}
