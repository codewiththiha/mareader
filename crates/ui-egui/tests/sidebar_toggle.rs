//! Sidebar toggle and edge-preview behavior.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable as _;
use mareader_ui_egui::ui_command::{Sent, UiCommand};

use super::shell::with;
use crate::common::{reader, shown};

#[test]
fn toggling_a_hovered_sidebar_docks_it_and_keeps_it_open() {
    let mut h = with(&[]);
    let before = h.state().pane_rects()[0].1;
    h.hover_at(egui::pos2(2.0, 400.0));
    h.run_steps(30);
    assert!(h.state().sidebar().is_open());
    assert!(!h.state().sidebar().is_docked());
    assert_eq!(
        h.state().pane_rects()[0].1,
        before,
        "hover does not resize the page"
    );
    assert!(h.query_by_label("Dock sidebar").is_none());
    h.get_by_label("Keep sidebar open").click();
    h.run_steps(30);
    assert!(h.state().sidebar().is_docked());
    assert!(h.state().pane_rects()[0].1.left() > before.left());
    h.hover_at(egui::pos2(800.0, 400.0));
    h.run_steps(45);
    assert!(
        h.state().sidebar().is_open(),
        "toggle stays open after leaving"
    );
    h.get_by_label("Collapse sidebar").click();
    h.run_steps(45);
    assert!(!h.state().sidebar().is_open());
    assert!(!h.state().sidebar().is_docked());
    h.hover_at(egui::pos2(2.0, 400.0));
    h.run_steps(15);
    assert!(
        h.state().sidebar().is_open(),
        "hover still works after close"
    );
    assert!(!h.state().sidebar().is_docked());
}

#[test]
fn sidebar_shortcut_collapses_overlay_and_toggles_docked_rail() {
    let mut h = with(&[("platform", "mac")]);
    h.hover_at(egui::pos2(2.0, 400.0));
    h.run_steps(30);
    assert!(h.state().sidebar().is_open());
    assert!(!h.state().sidebar().is_docked());
    let keys = egui::Modifiers::COMMAND | egui::Modifiers::ALT;
    h.key_press_modifiers(keys, egui::Key::Z);
    h.run_steps(6);
    assert!(!h.state().sidebar().is_open());
    assert!(!h.state().sidebar().is_docked());
    h.key_press_modifiers(keys, egui::Key::Z);
    h.run_steps(6);
    assert!(h.state().sidebar().is_open());
    assert!(h.state().sidebar().is_docked());
    h.key_press_modifiers(keys, egui::Key::Z);
    h.run_steps(6);
    assert!(!h.state().sidebar().is_open());
}

#[test]
fn docked_sidebar_hosts_history_controls_and_collapses_from_its_header() {
    use mareader_ui_egui::sidebar::Panel;

    let mut h = with(&[]);
    h.state_mut()
        .queue(Sent::Ui(UiCommand::OpenSidebar(Some(Panel::Outline))));
    h.run_steps(30);
    assert!(h.state().sidebar().is_docked());
    h.hover_at(egui::pos2(600.0, 20.0));
    h.run_steps(5);

    assert_eq!(h.query_all_by_label("Back").count(), 1);
    assert_eq!(h.query_all_by_label("Forward").count(), 1);
    assert!(h.query_by_label("Collapse sidebar").is_some());
    assert!(h.query_by_label("Toggle sidebar").is_none());
    assert!(h.query_by_label("Search").is_some());
    assert!(h.query_by_label("Settings").is_none());
    assert!(h.query_all_by_label("Library").count() >= 2);
    assert!(h.query_by_label("Dictionary").is_some());

    h.get_by_label("Collapse sidebar").click();
    h.run_steps(40);
    assert!(!h.state().sidebar().is_open());
    assert!(!h.state().sidebar().is_docked());
    h.hover_at(egui::pos2(600.0, 20.0));
    h.run_steps(5);
    assert_eq!(h.query_all_by_label("Back").count(), 1);
    assert_eq!(h.query_all_by_label("Forward").count(), 1);
    assert!(h.query_by_label("Toggle sidebar").is_some());
}

#[test]
fn closing_at_the_edge_does_not_immediately_reopen() {
    let mut h = with(&[]);
    h.hover_at(egui::pos2(2.0, 400.0));
    h.run_steps(15);
    assert!(h.state().sidebar().is_open());
    h.state_mut().queue(mareader_ui_egui::ui_command::Sent::Ui(
        UiCommand::CloseSidebar,
    ));
    h.run_steps(40);
    assert!(!h.state().sidebar().is_open());
    h.hover_at(egui::pos2(600.0, 400.0));
    h.run_steps(4);
    h.hover_at(egui::pos2(2.0, 400.0));
    h.run_steps(4);
    assert!(h.state().sidebar().is_open());
}

#[test]
fn choosing_a_panel_in_the_preview_does_not_dock_it() {
    let mut h = with(&[]);
    h.hover_at(egui::pos2(2.0, 400.0));
    h.run_steps(30);
    h.get_by_role_and_label(Role::Button, "Outline").click();
    h.run_steps(4);
    assert_eq!(
        h.state().sidebar().panel(),
        mareader_ui_egui::sidebar::Panel::Outline
    );
    assert!(!h.state().sidebar().is_docked());
    h.hover_at(egui::pos2(800.0, 400.0));
    h.run_steps(30);
    assert!(!h.state().sidebar().is_open());
    h.hover_at(egui::pos2(2.0, 400.0));
    h.run_steps(15);
    assert_eq!(
        h.state().sidebar().panel(),
        mareader_ui_egui::sidebar::Panel::Outline
    );
}

#[test]
fn legacy_overlay_setting_no_longer_changes_the_behavior() {
    for old in ["true", "false"] {
        let mut h = with(&[("float", old)]);
        let before = h.state().pane_rects()[0].1;
        h.hover_at(egui::pos2(600.0, 20.0));
        h.run_steps(8);
        h.get_by_label("Toggle sidebar").click();
        h.run_steps(30);
        assert!(h.state().sidebar().is_docked());
        assert!(h.state().pane_rects()[0].1.left() > before.left());
        h.get_by_label("Collapse sidebar").click();
        h.run_steps(30);
        h.hover_at(egui::pos2(2.0, 400.0));
        h.run_steps(30);
        assert!(h.state().sidebar().is_open());
        assert!(!h.state().sidebar().is_docked());
        assert_eq!(h.state().pane_rects()[0].1, before);
    }
}

#[test]
fn programmatic_open_promotes_a_preview_and_escape_closes_it() {
    use mareader_ui_egui::sidebar::Panel;
    use mareader_ui_egui::ui_command::Sent;
    let mut h = with(&[]);
    h.hover_at(egui::pos2(2.0, 400.0));
    h.run_steps(15);
    h.state_mut()
        .queue(Sent::Ui(UiCommand::OpenSidebar(Some(Panel::Outline))));
    h.run_steps(30);
    assert!(h.state().sidebar().is_docked());
    assert_eq!(h.state().sidebar().panel(), Panel::Outline);
    h.key_press(egui::Key::Escape);
    h.run_steps(30);
    assert!(!h.state().sidebar().is_open());
    assert!(!h.state().sidebar().is_docked());
}

#[test]
fn old_overlay_preference_does_not_hide_titlebar_lights() {
    for old in ["true", "false"] {
        let mut h = with(&[("platform", "mac"), ("float", old)]);
        h.hover_at(egui::pos2(600.0, 20.0));
        h.run_steps(40);
        assert_eq!(h.state().native_lights().opacity, 1.0);
        h.hover_at(egui::pos2(2.0, 400.0));
        h.run_steps(30);
        assert!(h.state().sidebar().is_open());
        assert!(!h.state().sidebar().is_docked());
        h.hover_at(egui::pos2(600.0, 400.0));
        h.run_steps(45);
        assert!(!h.state().sidebar().is_open());
        h.hover_at(egui::pos2(600.0, 20.0));
        h.run_steps(40);
        assert_eq!(h.state().native_lights().opacity, 1.0);
        assert_eq!(h.state().native_lights().shift, 0.0);
    }
}

#[test]
fn floating_sidebar_hosts_history_controls_over_the_shrunk_bar() {
    let mut h = with(&[]);
    h.hover_at(egui::pos2(2.0, 400.0));
    h.run_steps(30);
    assert!(h.state().sidebar().is_open());
    assert!(!h.state().sidebar().is_docked());
    h.hover_at(egui::pos2(700.0, 20.0));
    h.run_steps(6);
    assert!(h.state().bar_shown(), "the band right of the rail");
    assert!(h.state().sidebar().is_open(), "still within the grace");
    assert_eq!(h.query_all_by_label("Back").count(), 1);
    assert_eq!(h.query_all_by_label("Forward").count(), 1);
    assert!(h.query_by_label("Keep sidebar open").is_some());
    assert!(h.query_by_label("Collapse sidebar").is_none());
    assert!(h.query_by_label("Toggle sidebar").is_none());
    assert!(h.query_by_label("Settings").is_none());
    assert_eq!(h.query_all_by_label("Search").count(), 1, "the bar's tool");
}

#[test]
fn the_sidebar_header_opens_the_books_details() {
    let raven = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../epub/tests/books/the-raven-gutenberg-17192.epub");
    let mut h = reader(&[("epub", raven.to_str().unwrap())]);
    h.hover_at(egui::pos2(2.0, 400.0));
    h.run_steps(30);
    assert!(h.state().sidebar().is_open());
    h.get_by_label("Book details").click();
    shown(&mut h, "Book Details");
}
