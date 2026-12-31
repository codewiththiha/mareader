//! Confirmation for deleting an imported backdrop picture.

use std::path::Path;

use egui::accesskit::Role;
use egui::{Event, Key};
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

fn open_settings(h: &mut Harness<'static, MareaderApp>) {
    h.state_mut().queue(Sent::Engine(
        mareader_engine::command::Command::OpenSettings(
            mareader_engine::settings::Tab::Appearance,
        ),
    ));
    h.run_steps(6);
}

fn click_caption(h: &mut Harness<'static, MareaderApp>, title: &str) {
    let label = format!("Rename backdrop {title}");
    h.get_by_role_and_label(Role::Button, &label)
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::Button, &label).click();
    h.run_steps(3);
    assert!(h.ctx.text_edit_focused(), "the caption takes focus");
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

#[test]
fn custom_caption_edits_in_place_and_persists() {
    let dir = tempfile::tempdir().unwrap();
    let mut h = custom_reader(dir.path());
    let pane = h.state().active_pane();
    open_settings(&mut h);

    click_caption(&mut h, "Lake sunrise");
    assert_eq!(h.state().look(pane).backdrop, BackdropChoice::Custom(1));
    // The whole old name is selected, so this replaces it rather than appending.
    h.event(Event::Text("  Misty Pine Custom  ".into()));
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(6);
    assert!(h.state().settings_window().is_open());
    assert_eq!(h.state().look(pane).backdrop, BackdropChoice::Custom(1));
    assert!(
        h.query_by_role_and_label(Role::Button, "Rename backdrop Misty Pine Custom")
            .is_some()
    );
    let sidecar = dir.path().join("backdrops/1-lake-sunrise.title");
    assert_eq!(
        std::fs::read_to_string(&sidecar).unwrap().trim(),
        "Misty Pine Custom"
    );

    // Escape cancels only the draft and leaves Settings open.
    click_caption(&mut h, "Misty Pine Custom");
    h.event(Event::Text("Discard this".into()));
    h.run_steps(2);
    h.key_press(Key::Escape);
    h.run_steps(4);
    assert!(h.state().settings_window().is_open());
    assert!(
        h.query_by_role_and_label(Role::Button, "Rename backdrop Misty Pine Custom")
            .is_some()
    );
    assert_eq!(
        std::fs::read_to_string(&sidecar).unwrap().trim(),
        "Misty Pine Custom"
    );

    // Blank input reverts instead of writing an empty caption.
    click_caption(&mut h, "Misty Pine Custom");
    h.event(Event::Text("   ".into()));
    h.run_steps(2);
    h.key_press(Key::Enter);
    h.run_steps(4);
    assert!(
        h.query_by_role_and_label(Role::Button, "Rename backdrop Misty Pine Custom")
            .is_some()
    );
    assert_eq!(
        std::fs::read_to_string(&sidecar).unwrap().trim(),
        "Misty Pine Custom"
    );
    assert_eq!(h.state().look(pane).backdrop, BackdropChoice::Custom(1));
}
