//! Space's Vocab tab: how many tries a word keeps, and which one goes first.

use egui::Ui;
use mareader_library::CapMode;
use mareader_settings::{Settings, SpaceSettings};

use super::study::count_row;
use super::{choices, divider, group, row, section_help};

/// A try is one recall; a count's unit reads the same either way.
const TRIES: (&str, &str) = (" try", " tries");

/// The tab: the cap on a word's tries, and what goes past it.
pub fn tab(ui: &mut Ui, s: &mut Settings) {
    let help = "One word's tries are counted together across every book.";
    section_help(ui, "Tries", &[("", help)]);
    let space = &mut s.space;
    group(ui, |ui| {
        let hint = "A word keeps its newest tries and gives up the rest";
        let range = (SpaceSettings::KEPT_MIN, SpaceSettings::KEPT_MAX);
        let kept = &mut space.kept_tries;
        count_row(ui, ("Tries a word keeps", hint), kept, range, TRIES);
        divider(ui);
        let hint = "Which try goes when a word reaches the cap";
        row(ui, "When one goes", hint, |ui| {
            choices(ui, &mut space.mode, &CapMode::ALL, CapMode::label);
        });
    });
}
