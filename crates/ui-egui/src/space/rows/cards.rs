//! Variable-height vocabulary cards arranged as balanced masonry columns.

use super::*;

/// Packs naturally sized cards into the currently shortest column.
#[allow(clippy::too_many_arguments)] // Carries the shared selection and command state.
pub(super) fn grid(
    ui: &mut Ui,
    rows: &[Row],
    picked: &mut Option<(Row, egui::Rect)>,
    selection: &mut Selection,
    scope: space::Scope,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
    columns: Option<u8>,
) {
    let width = ui.available_width();
    let max_fit = ((width + GAP) / (CARD_W + CARD_EDGES + GAP))
        .floor()
        .max(1.0) as u8;
    let across = usize::from(
        columns
            .unwrap_or(super::auto_columns(width))
            .clamp(1, max_fit),
    );
    let cell_width = (width - GAP * (across - 1) as f32) / across as f32;
    let card_width = (cell_width - CARD_EDGES).max(1.0);
    let mut packed: Vec<Vec<&Row>> = (0..across).map(|_| Vec::new()).collect();
    let mut heights = vec![0.0_f32; across];
    for row in rows {
        let column = heights
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| a.total_cmp(b))
            .map_or(0, |(index, _)| index);
        if !packed[column].is_empty() {
            heights[column] += GAP;
        }
        packed[column].push(row);
        heights[column] += card_height(ui, row, card_width, t);
    }
    ui.spacing_mut().item_spacing.x = GAP;
    ui.columns(across, |columns| {
        for (column, rows) in columns.iter_mut().zip(&packed) {
            for (index, row) in rows.iter().enumerate() {
                if index > 0 {
                    column.add_space(GAP);
                }
                column.push_id(row.key, |ui| {
                    card(
                        ui, row, picked, selection, scope, reveal, t, out, card_width,
                    )
                });
            }
        }
    });
}

/// The latest measured card height, with a wrapped-text estimate for a new width.
fn card_height(ui: &Ui, row: &Row, width: f32, t: &Tokens) -> f32 {
    let id = height_id(row.key, width, t);
    ui.ctx()
        .data(|data| data.get_temp::<f32>(id))
        .unwrap_or_else(|| {
            let meaning = ui.painter().layout(
                row.meaning.clone(),
                theme::medium(t.text + 1.0),
                t.ink,
                width,
            );
            90.0 + meaning.size().y
        })
}

fn height_id(key: u128, width: f32, t: &Tokens) -> egui::Id {
    egui::Id::new(("space-card-height", key, width.to_bits(), t.text.to_bits()))
}

#[allow(clippy::too_many_arguments)] // The card shares selection, reveal and command state.
fn card(
    ui: &mut Ui,
    row: &Row,
    picked: &mut Option<(Row, egui::Rect)>,
    selection: &mut Selection,
    scope: space::Scope,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
    card_width: f32,
) {
    let hit = row_hit(
        ui,
        row,
        vec2(card_width + CARD_EDGES, card_height(ui, row, card_width, t)),
    );
    let frame = Frame::new()
        .fill(if selection.is_selected(row) {
            t.accent_soft
        } else if hit.hovered() {
            t.hover
        } else {
            t.card
        })
        .stroke(Stroke::new(1.0, t.line))
        .corner_radius(look::ROUND)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(card_width);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.horizontal_wrapped(|ui| {
                    super::word(ui, row, t);
                    super::status(ui, row, t);
                });
                let meaning = RichText::new(&row.meaning).size(t.text + 1.0);
                ui.add(Label::new(meaning.color(t.ink)).wrap().selectable(false));
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    look::quiet(ui, &space::day(row.seen), t.text_small, t);
                    super::via(ui, row, t);
                    if row.first_try {
                        look::tag(ui, "first", look::swatch(t.toast.info), 6.0);
                    }
                    card_actions(ui, row, out, t, selection, scope);
                });
            });
        });
    let height = frame.response.rect.height();
    let id = height_id(row.key, card_width, t);
    ui.ctx().data_mut(|data| data.insert_temp(id, height));
    super::super::locateglow::draw(ui, frame.response.rect, row.key, reveal, t);
    pick(
        ui,
        row,
        frame.response.rect,
        hit,
        picked,
        selection,
        scope,
        reveal,
        out,
    );
}

/// A compact card-only state toggle; the status tag already spells it out.
fn card_actions(
    ui: &mut Ui,
    row: &Row,
    out: &mut Commands,
    t: &Tokens,
    selection: &mut Selection,
    scope: space::Scope,
) {
    let (icon, verb, action) = match row.status {
        WordStatus::Memorized => (
            Icon::Restore,
            "Un-memorize",
            Action::Unmemorize(vec![row.word]),
        ),
        _ => (Icon::Check, "Memorize", Action::Memorize(vec![row.word])),
    };
    if widgets::small_icon_button(ui, icon, &format!("{verb} {}", row.lemma)).clicked() {
        out.push(Sent::Engine(Command::Space(action)));
    }
    super::forget(ui, row, selection, scope);
    let _ = t;
}
