//! The Experiments tab renders every preset variant; debug builds only.

use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_engine::settings::Tab;
use mareader_ui_egui::ui_command::Sent;

use crate::common::reader;

#[test]
fn experiments_tab_switches_preset_variants() {
    mareader_ui_egui::shared::debug::unlock();
    let mut h = reader(&[("pdf", "sample:3"), ("animations", "false")]);
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Experiments)));
    h.run_steps(6);
    assert!(
        h.query_by_label("Sepia").is_some(),
        "cards name the presets"
    );
    for variant in ["List", "Square labels", "Masonry text"] {
        h.get_by_label(variant).click();
        h.run_steps(3);
        assert!(
            h.query_by_label("Sepia").is_some(),
            "{variant} names the presets"
        );
    }
}

#[test]
fn a_preset_label_applies_its_look() {
    mareader_ui_egui::shared::debug::unlock();
    let mut h = reader(&[("pdf", "sample:3"), ("animations", "false")]);
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Experiments)));
    h.run_steps(6);
    h.get_by_label("List").click();
    h.run_steps(3);
    h.get_by_label("Night").click();
    h.run_steps(3);
    assert_eq!(
        h.state().settings().appearance.base,
        mareader_appearance::BaseMode::Dark,
        "Night is a dark look"
    );
}
