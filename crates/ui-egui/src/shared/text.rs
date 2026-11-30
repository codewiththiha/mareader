//! Shared egui text wrapping and single-line ellipsis layout helpers.

use std::sync::Arc;

use egui::text::{LayoutJob, TextWrapping};
use egui::{Color32, FontId, Galley, Ui};

/// Builds a `TextWrapping` capped at `max_rows` with an ellipsis overflow mark.
pub fn wrap_elided(max_width: f32, max_rows: usize, break_anywhere: bool) -> TextWrapping {
    TextWrapping {
        max_width: max_width.max(0.0),
        max_rows,
        break_anywhere,
        overflow_character: Some('…'),
    }
}

/// Builds a single-line `LayoutJob` that elides past `max_width`.
pub fn one_line(text: &str, font: FontId, color: Color32, max_width: f32) -> LayoutJob {
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = wrap_elided(max_width, 1, true);
    job
}

/// Lays out a single-line elided galley fitting within `width`.
pub fn elided(ui: &Ui, text: &str, font: FontId, color: Color32, width: f32) -> Arc<Galley> {
    ui.painter()
        .layout_job(one_line(text, font, color, width.max(8.0)))
}
