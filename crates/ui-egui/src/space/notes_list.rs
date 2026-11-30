//! Dense, scannable saved-mark rows for Notes List view.

use egui::text::LayoutJob;
use egui::{CornerRadius, CursorIcon, FontId, Rect, Sense, Ui, pos2, vec2};
use mareader_engine::space::{self, NoteRow};
use mareader_settings::HighlightSettings;

use super::note_selection::{Item, Selection};
use crate::theme::Tokens;
use crate::ui_command::Commands;

/// A compact ledger row with page/date context.
pub(super) fn list_line(
    ui: &mut Ui,
    row: &NoteRow,
    look: &HighlightSettings,
    selection: &mut Selection,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
) -> bool {
    let height = 42.0;
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let press = super::press::long_press(ui, &response, Item::Mark(row.id));
    if press.selected {
        selection.toggle(Item::Mark(row.id));
        ui.ctx().request_repaint();
    }
    let selected = selection.selected(Item::Mark(row.id));
    paint_row(ui, rect, height, row, look, selected, response.hovered(), t);
    let meta_width = list_meta(ui, rect, row, t);
    let right = rect.right() - 10.0;
    let mut text = row.quote.clone();
    if let Some(note) = row.note.as_deref().filter(|note| !note.trim().is_empty()) {
        text.push_str("  ·  ");
        text.push_str(note);
    }
    let mut job = LayoutJob::simple(
        text,
        FontId::proportional(t.text),
        t.ink,
        (right - meta_width - rect.left() - 28.0).max(60.0),
    );
    job.wrap.max_rows = 1;
    job.wrap.overflow_character = Some('…');
    let galley = ui.painter().layout_job(job);
    ui.painter().galley(
        pos2(rect.left() + 14.0, rect.center().y - galley.size().y * 0.5),
        galley,
        t.ink,
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(
            egui::WidgetType::Button,
            true,
            format!("Open {}", row.quote),
        )
    });
    if rect.intersect(ui.clip_rect()).is_positive() {
        selection.visible(Item::Mark(row.id));
    }
    if let Some((key, pending, _)) = reveal
        && *key == row.id.0
        && *pending
    {
        ui.scroll_to_rect(rect, Some(egui::Align::Center));
        *pending = false;
    }
    super::locateglow::draw(ui, rect, row.id.0, reveal, t);
    selection.menu(&response, Item::Mark(row.id), row.book, out);
    outline(ui, rect, selected, response.hovered(), t);
    if response.clicked() && !press.consume_click && selection.active() {
        selection.toggle(Item::Mark(row.id));
        false
    } else {
        response.clicked() && !press.consume_click
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_row(
    ui: &Ui,
    rect: Rect,
    height: f32,
    row: &NoteRow,
    look: &HighlightSettings,
    selected: bool,
    hovered: bool,
    t: &Tokens,
) {
    let round = CornerRadius::same(super::look::ROUND as u8);
    if selected || hovered {
        ui.painter()
            .rect_filled(rect, round, if selected { t.accent_soft } else { t.hover });
    }
    if hovered {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let stripe = Rect::from_min_size(rect.min + vec2(2.0, 9.0), vec2(3.0, height - 18.0));
    let color = if row.bookmark {
        t.accent
    } else {
        crate::theme::color(crate::study::mark_color(row.style, look))
    };
    ui.painter().rect_filled(stripe, 2.0, color);
}

fn outline(ui: &Ui, rect: Rect, selected: bool, hovered: bool, t: &Tokens) {
    if selected || hovered {
        let (width, color) = if selected {
            (2.5, t.accent)
        } else {
            (1.5, t.accent.gamma_multiply(0.8))
        };
        ui.painter().rect_stroke(
            rect,
            CornerRadius::same(super::look::ROUND as u8),
            egui::Stroke::new(width, color),
            egui::StrokeKind::Inside,
        );
    }
}

fn list_meta(ui: &Ui, rect: Rect, row: &NoteRow, t: &Tokens) -> f32 {
    let page = row
        .page
        .map_or(String::new(), |page| format!("p. {}", page + 1));
    let meta = if page.is_empty() {
        space::day(row.added)
    } else {
        format!("{page}  ·  {}", space::day(row.added))
    };
    let galley = ui
        .painter()
        .layout_no_wrap(meta, FontId::proportional(t.text_small), t.muted);
    let width = galley.size().x;
    ui.painter().galley(
        pos2(
            rect.right() - 10.0 - width,
            rect.center().y - galley.size().y * 0.5,
        ),
        galley,
        t.muted,
    );
    width
}
