//! Realistic multi-pane and single-pane recent session fixture for `shot`.

use std::path::PathBuf;

use egui_kittest::Harness;
use mareader_engine::command::Command;
use mareader_engine::documents::{OpenRequest, Placement};
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::ui_command::{Sent, UiCommand};
use mareader_workspace::SplitAxis;

pub(super) fn seed(harness: &mut Harness<'_, MareaderApp>) -> Result<(), String> {
    let dir = std::env::temp_dir().join(format!("mareader-shot-sessions-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let write = |name: &str, pages: usize, title: &str| -> Result<PathBuf, String> {
        let path = dir.join(name);
        std::fs::write(&path, mareader_pdf::sample::pdf(pages, title))
            .map_err(|e| e.to_string())?;
        Ok(path.canonicalize().unwrap_or(path))
    };

    let p1 = write("principia.pdf", 24, "Principia Mathematica")?;
    let p2 = write("optics.pdf", 18, "Treatise on Light")?;
    let p3 = write("notes.pdf", 14, "Field Notebook")?;
    let p4 = write("essays.pdf", 16, "Selected Letters")?;

    // Build a 3-pane research session first.
    let mut r1 = OpenRequest::path(p1);
    r1.page = 5;
    harness.state_mut().queue(Sent::Engine(Command::Open(r1)));
    harness.run_steps(12);

    harness
        .state_mut()
        .queue(Sent::Engine(Command::Split(SplitAxis::Horizontal)));
    harness.run_steps(4);
    let mut r2 = OpenRequest::path(p2);
    r2.page = 8;
    harness.state_mut().queue(Sent::Engine(Command::Open(r2)));
    harness.run_steps(12);

    harness
        .state_mut()
        .queue(Sent::Engine(Command::Split(SplitAxis::Vertical)));
    harness.run_steps(4);
    let mut r3 = OpenRequest::path(p3);
    r3.page = 3;
    harness.state_mut().queue(Sent::Engine(Command::Open(r3)));
    harness.run_steps(12);

    // Step to Library to record the 3-pane session, then open 1 pane.
    harness.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    harness.run_steps(6);

    let mut r4 = OpenRequest::path(p4);
    r4.page = 6;
    r4.placement = Placement::Into;
    harness.state_mut().queue(Sent::Engine(Command::Open(r4)));
    harness.run_steps(12);

    // Return to Library so both pinned session cards show at the front.
    harness.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    harness.run_steps(10);
    harness.state_mut().queue(Sent::Ui(UiCommand::ClearToasts));
    harness.run_steps(2);
    eprintln!("RECENT_DUMP {:#?}", harness.state().session().recent_sessions());
    Ok(())
}
