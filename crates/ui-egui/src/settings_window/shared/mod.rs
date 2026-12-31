//! Shared egui row, section, group, fold, and picker builders for Settings.

mod folds;
mod pickers;
mod rows;

pub(in crate::settings_window) use folds::{disclosure_with, folded, glow};
pub use folds::{fold_open, reveal, voice_fold};
pub(in crate::settings_window) use pickers::{
    build_picker, font_picker, idle_picker, read_aloud_language_picker,
};
#[cfg(not(target_arch = "wasm32"))]
pub(in crate::settings_window) use pickers::{
    cards_picker, language_picker, preset_picker, provider_picker,
};
#[cfg(target_arch = "wasm32")]
pub(in crate::settings_window) use rows::pending;
pub(in crate::settings_window) use rows::{
    ROW_H, Rows, choice_row, choices, detail_row, detail_row_tip, divider, flagged_row, group,
    note, padded_group, pick_row, radio, row, rows, section, section_help, stacked_row, switch_row,
    switch_row_with_accessible_label,
};
