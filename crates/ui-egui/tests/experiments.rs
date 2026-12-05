//! The Experiments tab renders every preset variant; debug builds only.

use egui_kittest::kittest::{NodeT as _, Queryable as _};
use mareader_engine::command::Command;
use mareader_engine::settings::Tab;
use mareader_ui_egui::ui_command::{Sent, UiCommand};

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

#[test]
fn an_experiments_pick_is_selected_in_the_real_appearance_menu() {
    use egui::accesskit::Toggled;
    mareader_ui_egui::shared::debug::unlock();
    let mut h = reader(&[("pdf", "sample:3"), ("animations", "false")]);
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Experiments)));
    h.run_steps(6);
    h.get_by_label("Night").click();
    h.run_steps(3);
    // Swap the settings window for the real appearance popover.
    h.state_mut().queue(Sent::Ui(UiCommand::CloseSettings));
    h.run_steps(2);
    h.state_mut().queue(Sent::Ui(UiCommand::ShowAppearance));
    h.run_steps(4);
    assert_eq!(
        h.get_by_label("Night").accesskit_node().toggled(),
        Some(Toggled::True),
        "the Experiments pick is the picked card in the real menu"
    );
    for other in ["Sepia", "Green", "Parchment", "Cinema"] {
        assert_eq!(
            h.get_by_label(other).accesskit_node().toggled(),
            Some(Toggled::False),
            "{other} is not the picked card"
        );
    }
}
