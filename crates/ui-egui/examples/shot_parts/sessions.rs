//! Realistic multi-pane and single-pane recent session fixture for `shot`.

use std::path::PathBuf;

use egui_kittest::Harness;
use mareader_engine::command::Command;
use mareader_engine::documents::{OpenRequest, Placement};
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::ui_command::{Sent, UiCommand};
use mareader_workspace::SplitAxis;

/// Writes the four sample books and returns their paths, in book order 1 to 4.
fn write_books() -> Result<Vec<PathBuf>, String> {
    let dir = std::env::temp_dir().join(format!("mareader-shot-sessions-{}", std::process::id()));
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;

    let write = |name: &str, pages: usize, title: &str| -> Result<PathBuf, String> {
        let path = dir.join(name);
        std::fs::write(&path, mareader_pdf::sample::pdf(pages, title))
            .map_err(|e| e.to_string())?;
        Ok(path.canonicalize().unwrap_or(path))
    };

    Ok(vec![
        write("principia.pdf", 24, "Principia Mathematica")?,
        write("optics.pdf", 18, "Treatise on Light")?,
        write("notes.pdf", 14, "Field Notebook")?,
        write("essays.pdf", 16, "Selected Letters")?,
    ])
}

/// Builds a reader workspace from `plan` and shows it in Library as a recent session.
///
/// Tokens are joined by `_`: `oN` opens book N in the active pane, `h` and `v`
/// split the active pane side by side or stacked, and `fN` focuses pane N.
pub(super) fn seed_plan(harness: &mut Harness<'_, MareaderApp>, plan: &str) -> Result<(), String> {
    let books = write_books()?;
    for token in plan.split('_') {
        let (head, rest) = token.split_at(token.len().min(1));
        match (head, rest) {
            ("o", n) => {
                let index: usize = n.parse().map_err(|_| format!("bad book in {token}"))?;
                let path = index
                    .checked_sub(1)
                    .and_then(|at| books.get(at))
                    .ok_or_else(|| format!("no book {index}"))?
                    .clone();
                let mut request = OpenRequest::path(path);
                request.page = index + 2;
                harness
                    .state_mut()
                    .queue(Sent::Engine(Command::Open(request)));
                harness.run_steps(12);
            }
            ("h", "") => {
                harness
                    .state_mut()
                    .queue(Sent::Engine(Command::Split(SplitAxis::Horizontal)));
                harness.run_steps(4);
            }
            ("v", "") => {
                harness
                    .state_mut()
                    .queue(Sent::Engine(Command::Split(SplitAxis::Vertical)));
                harness.run_steps(4);
            }
            ("f", n) => {
                harness.state_mut().set_option("focus", n)?;
                harness.run_steps(4);
            }
            _ => return Err(format!("unknown plan token {token}")),
        }
    }
    harness.state_mut().queue(Sent::Ui(UiCommand::ShowLibrary));
    harness.run_steps(10);
    harness.state_mut().queue(Sent::Ui(UiCommand::ClearToasts));
    harness.run_steps(2);
    Ok(())
}

pub(super) fn seed(harness: &mut Harness<'_, MareaderApp>) -> Result<(), String> {
    let books = write_books()?;
    let [p1, p2, p3, p4]: [PathBuf; 4] = books
        .try_into()
        .map_err(|_| "expected four sample books".to_owned())?;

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
    Ok(())
}
