//! Variable-height cards packed into balanced masonry columns.

use super::*;

/// Places each next card in the currently shortest column.
#[allow(clippy::too_many_arguments)] // Carries the shared selection and command state.
pub(super) fn grid(
    ui: &mut Ui,
    source_rows: &[Row],
    picked: &mut Option<(Row, egui::Rect)>,
    selection: &mut Selection,
    scope: space::Scope,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
    columns: Option<u8>,
) {
    let outer = ui.max_rect();
    let visible_width = (ui.clip_rect().right() - outer.left()).max(0.0);
    let width = ui.available_width().min(visible_width);
    let max_fit = (width / (CARD_W + CARD_EDGES + GAP)).floor().max(1.0) as u8;
    let across = usize::from(
        columns
            .unwrap_or(super::auto_columns(width))
            .clamp(1, max_fit),
    );
    let cell_width = width / across as f32;
    let card_width = (cell_width - GAP - CARD_EDGES).max(1.0);
    let packed = mareader_engine::layout::masonry::pack(source_rows, across, GAP, |row| {
        card_height(ui, row, card_width, t)
    });
    ui.set_max_width(width);
    ui.spacing_mut().item_spacing.x = 0.0;
    ui.columns(across, |columns| {
        for (column, rows) in columns.iter_mut().zip(&packed) {
            column.spacing_mut().item_spacing = vec2(0.0, 0.0);
            for (index, row_index) in rows.iter().enumerate() {
                if index > 0 {
                    column.add_space(GAP);
                }
                if let Some(row) = source_rows.get(*row_index) {
                    column.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        ui.add_space(GAP * 0.5);
                        ui.push_id(row.key, |ui| {
                            card(
                                ui, row, picked, selection, scope, reveal, t, out, card_width,
                            )
                        });
                        ui.add_space(GAP * 0.5);
                    });
                }
            }
        }
    });
}

/// A measured height, or a wrapped-meaning estimate at the current width.
fn card_height(ui: &Ui, row: &Row, width: f32, t: &Tokens) -> f32 {
    let id = height_id(row, width, t);
    ui.ctx()
        .data(|data| data.get_temp::<f32>(id))
        .unwrap_or_else(|| {
            let meaning = ui.painter().layout(
                row.meaning.clone(),
                theme::medium(t.text + 1.0),
                t.ink,
                (width - 20.0).max(1.0),
            );
            86.0 + meaning.size().y
        })
}

fn height_id(row: &Row, width: f32, t: &Tokens) -> egui::Id {
    egui::Id::new((
        "space-card-height",
        row.key,
        width.to_bits(),
        t.text.to_bits(),
        row.lemma.as_str(),
        row.meaning.as_str(),
        row.pos.as_deref(),
        space::status_label(row.status),
        row.first_try,
        row.tries,
    ))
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
        .stroke(if selection.is_selected(row) {
            Stroke::new(2.5, t.accent)
        } else if hit.hovered() {
            Stroke::new(1.5, t.accent.gamma_multiply(0.8))
        } else {
            Stroke::new(1.0, t.line)
        })
        .corner_radius(look::ROUND)
        .inner_margin(Margin::same(10))
        .show(ui, |ui| {
            ui.set_width(card_width);
            ui.set_max_width(card_width);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.horizontal_wrapped(|ui| {
                    card_word(ui, row, t);
                    super::status(ui, row, t);
                });
                let meaning = RichText::new(&row.meaning).size(t.text + 1.0);
                ui.add(Label::new(meaning.color(t.ink)).wrap().selectable(false));
                footer(ui, row, out, t, selection, scope);
            });
        });
    let height = frame.response.rect.height();
    ui.ctx()
        .data_mut(|data| data.insert_temp(height_id(row, card_width, t), height));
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

/// The lemma, class and level as independently wrappable heading pieces.
fn card_word(ui: &mut Ui, row: &Row, t: &Tokens) {
    let lemma = RichText::new(&row.lemma).font(theme::medium(t.text + 5.0));
    ui.add(Label::new(lemma.color(t.ink)).wrap().selectable(false));
    if let Some(pos) = &row.pos {
        let class = RichText::new(pos).size(t.text + 1.0).italics();
        ui.add(Label::new(class.color(t.muted)).wrap().selectable(false));
    }
    look::level(ui, row.band, t);
}

/// Keeps metadata and actions together when they fit, and gives them separate
/// lines on narrower cards.
#[allow(clippy::too_many_arguments)] // Shares the card's command and selection state.
fn footer(
    ui: &mut Ui,
    row: &Row,
    out: &mut Commands,
    t: &Tokens,
    selection: &mut Selection,
    scope: space::Scope,
) {
    if ui.available_width() < 420.0 && row.first_try {
        ui.horizontal_wrapped(|ui| metadata(ui, row, t));
        actions(ui, row, out, t, selection, scope);
    } else {
        ui.horizontal_wrapped(|ui| {
            metadata(ui, row, t);
            ui.add_space(8.0);
            actions(ui, row, out, t, selection, scope);
        });
    }
}

fn actions(
    ui: &mut Ui,
    row: &Row,
    out: &mut Commands,
    t: &Tokens,
    selection: &mut Selection,
    scope: space::Scope,
) {
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        super::forget(ui, row, selection, scope);
        super::memorize(ui, row, out, t);
    });
}

fn metadata(ui: &mut Ui, row: &Row, t: &Tokens) {
    look::quiet(ui, &space::day(row.seen), t.text_small, t);
    via(ui, row, t);
    if row.first_try {
        look::tag(ui, "first", look::swatch(t.toast.info), 6.0);
    }
}
