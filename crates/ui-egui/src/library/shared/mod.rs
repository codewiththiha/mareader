//! Shared egui library helpers across grid, tree, menus, and sheets.

pub(in crate::library) mod missing;

use egui::{RichText, Ui};

use crate::theme::Tokens;

/// A quiet muted line: the sheets' small print.
pub(in crate::library) fn small(ui: &mut Ui, text: &str, t: &Tokens) {
    ui.label(RichText::new(text).size(t.text_small).color(t.muted));
}
