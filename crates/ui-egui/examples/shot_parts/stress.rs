//! Large Notes fixture for screenshots.

use egui_kittest::Harness;
use mareader_engine::command::Command;
use mareader_ui_egui::MareaderApp;

pub(super) fn enable(app: &mut MareaderApp) -> Result<(), String> {
    app.set_option("books", "24")
}
use mareader_ui_egui::{MareaderApp, ui_command::Sent};

pub(super) fn show(harness: &mut Harness<'static, MareaderApp>) {
    harness.state_mut().queue(Sent::Engine(Command::Library(
        mareader_engine::library::Action::SeedNotesStress,
    )));
    harness.run_steps(4);
    harness.state_mut().queue(Sent::Engine(Command::ShowSpace(
        mareader_engine::space::Room::Notes,
    )));
    harness.run_steps(8);
}
