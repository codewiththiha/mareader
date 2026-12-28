//! Confirmation for deleting an imported backdrop picture.

use std::path::Path;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mareader_appearance::BackdropChoice;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::ui_command::{Sent, UiCommand};

fn custom_reader(dir: &Path) -> Harness<'static, MareaderApp> {
    let mut app = MareaderApp::kept(dir);
    app.set_option("workers", "0").unwrap();
    app.set_option("pdf", "sample:3").unwrap();
    app.set_option("pinned", "true").unwrap();
    app.set_option("appearance_menu", "dial_deck").unwrap();
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(1200.0, 900.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(400)
        .build_eframe(|_| app);
    h.run_steps(6);
    let source =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/backdrops/lake-sunrise.jpg");
    h.state_mut()
        .queue(Sent::Ui(UiCommand::BackdropPicked(source)));
    h.run_steps(6);
    h
}

fn open_picker(h: &mut Harness<'static, MareaderApp>) {
    h.state_mut().queue(Sent::Ui(UiCommand::ShowAppearance));
    h.run_steps(4);
    h.get_by_label("Page").click();
    h.run_steps(3);
    h.get_by_role_and_label(Role::Button, "Lake sunrise")
        .hover();
    h.run_steps(2);
}

#[test]
fn backdrop_delete_waits_for_confirmation() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = custom_reader(dir.path());
    let pane = h.state().active_pane();

    open_picker(&mut h);
    h.get_by_label("Remove picture").click();
    h.run_steps(4);
    assert!(h.query_by_label("Are you sure?").is_some());
    assert_eq!(h.state().look(pane).backdrop, BackdropChoice::Custom(1));
    assert!(
        h.query_by_role_and_label(Role::Button, "Lake sunrise")
            .is_some()
    );

    h.get_by_label("Cancel").click();
    h.run_steps(4);
    assert!(h.query_by_label("Are you sure?").is_none());
    assert_eq!(h.state().look(pane).backdrop, BackdropChoice::Custom(1));

    open_picker(&mut h);
    h.get_by_label("Remove picture").click();
    h.run_steps(4);
    assert!(h.query_by_label("Are you sure?").is_some());
    h.get_by_label("Remove").click();
    h.run_steps(6);
    assert!(h.query_by_label("Are you sure?").is_none());
    assert_eq!(h.state().look(pane).backdrop, BackdropChoice::None);
}
