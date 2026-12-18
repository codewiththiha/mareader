//! Option-key smoke tests and command-palette sizing under shell.

use egui::Id;
use egui_kittest::kittest::Queryable as _;
use mareader_settings::Bar;
use mareader_ui_egui::ui_command::{Sent, UiCommand};

use crate::common::reader;

#[test]
fn a_pin_key_reaches_every_bar() {
    let h = reader(&[("pinned", "true")]);
    for bar in Bar::ALL {
        assert!(h.state().settings().chrome.pinned(bar), "{bar:?} is free");
    }
}

#[test]
fn a_panes_key_splits_and_leaves_the_focus_alone() {
    let h = reader(&[("panes", "3")]);
    let app = h.state();
    assert_eq!(app.tree().len(), 3);
    assert_eq!(Some(app.active()), app.tree().panes().first().copied());
}

#[test]
fn a_preset_key_keeps_the_look_it_finds() {
    let h = reader(&[("save_preset", "Look/Page")]);
    let kept = &h.state().settings().user_presets;
    assert_eq!(kept.len(), 1);
    assert_eq!(kept.first().map(|p| p.name.as_str()), Some("Look"));
    assert_eq!(kept.first().map(|p| p.group.as_str()), Some("Page"));
}

#[test]
fn command_palette_expands_to_show_comfortable_list_height() {
    let mut h = reader(&[("pdf", "sample:5")]);
    h.state_mut().queue(Sent::Ui(UiCommand::ShowPalette));
    h.run_steps(6);
    let palette_rect = h
        .ctx
        .memory(|m| m.area_rect(Id::unique("command-palette")))
        .expect("command palette modal rect");
    assert!(palette_rect.height() >= 360.0, "{palette_rect:?}");
    assert!(h.query_by_label("Command palette filter").is_some());
}
