//! Shared egui row, section, group, disclosure, and fold builders for Settings.

mod folds;
mod rows;

pub(in crate::settings_window) use folds::{disclosure, fold_row, folded, glow};
pub use folds::{fold_open, reveal, voice_fold};
#[cfg(target_arch = "wasm32")]
pub(in crate::settings_window) use rows::pending;
pub(in crate::settings_window) use rows::{
    ROW_H, Rows, choice_row, choices, detail_row, detail_row_tip, divider, flagged_row, group,
    note, pick_row, radio, row, rows, section, section_help, switch_row,
};
