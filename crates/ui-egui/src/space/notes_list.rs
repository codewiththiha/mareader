//! Dense, scannable saved-mark rows for Notes List view.

use egui::text::LayoutJob;
use egui::{CornerRadius, CursorIcon, FontId, Rect, Sense, Ui, pos2, vec2};
use mareader_engine::space::{self, NoteRow};

use super::note_selection::{Item, Selection};
use crate::theme::Tokens;
use crate::ui_command::Commands;

/// A compact ledger row with page/date context.
pub(super) fn list_line(
    ui: &mut Ui,
    row: &NoteRow,
    selection: &mut Selection,
    reveal: &mut Option<(u128, bool, f64)>,
    t: &Tokens,
    out: &mut Commands,
) -> bool {
    let height = 42.0;
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    let selected = selection.selected(Item::Mark(row.id));
    if selected || response.hovered() {
        ui.painter().rect_filled(
            rect,
            CornerRadius::same(super::look::ROUND as u8),
            if selected { t.accent_soft } else { t.hover },
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(CursorIcon::PointingHand);
    }
    let stripe = Rect::from_min_size(rect.min + vec2(2.0, 9.0), vec2(3.0, height - 18.0));
    ui.painter()
        .rect_filled(stripe, 2.0, if row.bookmark { t.accent } else { t.line });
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
    if response.clicked() && selection.active() {
        selection.toggle(Item::Mark(row.id));
        false
    } else {
        response.clicked()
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
