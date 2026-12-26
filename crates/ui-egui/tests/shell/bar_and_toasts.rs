//! Responsive titlebar overflow, shortcut sheet, and toast stack.

use egui_kittest::kittest::Queryable as _;

use super::*;

#[test]
fn the_icon_animation_switch_stills_only_icons() {
    use mareader_ui_egui::motion;
    let mut h = with(&[("settings", "animations")]);
    assert_eq!(motion::icon_secs(&h.ctx, 0.5), 0.5);
    h.get_by_role_and_label(Role::CheckBox, "Icon animations")
        .click();
    h.run_steps(2);
    assert!(h.state().settings().motion.enabled);
    assert!(!h.state().settings().motion.icon_animations);
    assert_eq!(motion::icon_secs(&h.ctx, 0.5), 0.0);
    assert!(
        h.query_by_role_and_label(Role::CheckBox, "Sidebar animation")
            .is_some()
    );
}

#[test]
fn every_settings_tab_is_named_in_its_sidebar() {
    use mareader_engine::settings::Tab;
    let mut h = with_tall(&[("settings", "layout")]);
    let study = Tab::Study.label();
    let named = |h: &Harness<'static, MareaderApp>, label| {
        let buttons = h.query_all_by_role_and_label(Role::Button, label);
        buttons.count()
    };
    let mut settings = h.state().settings().clone();
    settings.ai.presets.clear();
    h.state_mut().set_settings(settings.clone());
    h.run_steps(2);
    assert_eq!(named(&h, study), 0, "nothing could write study's cards");
    let ollama = mareader_settings::Provider::Ollama;
    let id = settings.ai.add_preset(ollama, "model");
    let cards = mareader_settings::TaskId::StudyCards;
    settings.ai.tasks.choose(cards, Some(id));
    h.state_mut().set_settings(settings);
    h.run_steps(2);
    for tab in Tab::ALL {
        let label = tab.label();
        assert!(named(&h, label) >= 1, "{label}");
    }
    h.get_by_role_and_label(Role::Button, "Panes").click();
    h.run_steps(2);
    assert_eq!(h.state().settings_window().tab(), Tab::Panes);
    assert_eq!(Tab::parse("fonts"), Some(Tab::Appearance));
    assert_eq!(Tab::parse("Theme"), Some(Tab::Appearance));
    assert_eq!(Tab::parse("animations"), Some(Tab::Motion));
    assert_eq!(Tab::parse("workspace"), Some(Tab::Panes));
}

#[test]
fn a_dependent_setting_shows_once_its_parent_is_on() {
    let mut h = with(&[("settings", "layout")]);
    let on = h.state().settings().layout.floating_label;
    assert_eq!(h.query_by_label("Label shows").is_some(), on);
    h.get_by_role_and_label(Role::CheckBox, "Floating label")
        .click();
    h.run_steps(2);
    assert_eq!(h.query_by_label("Label shows").is_some(), !on);
    let mut h = with(&[("panes", "2"), ("settings", "panes")]);
    let shared = "Light, Dark and Dim change every pane";
    assert!(h.query_by_role_and_label(Role::CheckBox, shared).is_none());
    independent_themes(&mut h);
    h.run_steps(2);
    assert!(h.query_by_role_and_label(Role::CheckBox, shared).is_some());
}

#[test]
fn split_pane_outline_colour_comes_from_the_workspace_tab() {
    let mut h = with(&[("panes", "2"), ("settings", "panes")]);
    h.get_by_label("Red").scroll_to_me();
    h.run();
    h.get_by_label("Red").click();
    h.run_steps(2);
    let look = h.state().settings().workspace.look;
    assert_eq!(look.outline_color, mareader_settings::Swatch::Red);
}

#[test]
fn settings_survive_a_save_and_relaunch() -> Result<(), String> {
    let dir = tempfile::tempdir().map_err(|e| e.to_string())?;
    let options = [("float", "true"), ("theme", "dim")];
    let mut h = with_kept(dir.path(), &options);
    h.state_mut().flush();
    let back = MareaderApp::kept(dir.path());
    assert_eq!(back.settings(), h.state().settings());
    assert!(back.settings().chrome.sidebar_overlay);
    Ok(())
}

#[test]
fn open_appearance_from_settings_swaps_the_window_for_the_popover() {
    let mut h = with(&[("settings", "theme")]);
    h.get_by_label("Open Appearance").click();
    h.run_steps(3);
    assert!(!h.state().settings_window().is_open());
    assert!(egui::Popup::is_id_open(
        &h.ctx,
        egui::Id::unique(mareader_ui_egui::titlebar::APPEARANCE_POPOVER)
    ));
}

#[test]
fn settings_remains_available_from_the_toolbar_menu() {
    let mut h = with(&[("platform", "gnome"), ("sidebar", "outline")]);
    h.hover_at(egui::pos2(700.0, 20.0));
    h.run_steps(8);
    h.get_by_label("View & tools").click();
    h.run_steps(3);
    h.get_by_label("Settings").click();
    h.run_steps(3);
    assert!(h.state().settings_window().is_open());
}

#[test]
fn a_narrow_bar_folds_tools_into_the_menu() {
    let mut app = MareaderApp::default();
    app.set_option("platform", "windows").ok();
    app.set_option("workers", "0").ok();
    app.set_option("pdf", "sample:3").ok();
    let mut h = sized(app, egui::vec2(660.0, 600.0));
    h.hover_at(egui::pos2(330.0, 20.0));
    h.run_steps(8);
    assert!(h.query_by_label("Search").is_some(), "room for Search");
    h.set_size(egui::vec2(520.0, 600.0));
    h.hover_at(egui::pos2(260.0, 20.0));
    h.run_steps(8);
    assert!(h.query_by_label("Search").is_none(), "it folds");
    h.get_by_label("View & tools").click();
    h.run_steps(3);
    h.get_by_label("Search").click();
    h.run_steps(3);
    assert!(h.state().find().is_open(), "a folded tool still works");
}

#[test]
fn settings_and_the_pin_live_in_the_menu() {
    let mut h = with(&[("platform", "windows")]);
    h.hover_at(egui::pos2(700.0, 20.0));
    h.run_steps(8);
    for gone in ["Settings", "Pin title bar"] {
        assert!(h.query_by_label(gone).is_none(), "{gone} on the bar");
    }
    h.get_by_label("View & tools").click();
    h.run_steps(3);
    h.get_by_label("Keep title bar shown");
    h.get_by_label("Settings").click();
    h.run_steps(3);
    assert!(h.state().settings_window().is_open());
}

#[test]
fn a_docked_sidebar_takes_the_bar_s_tools() {
    let mut h = with(&[("platform", "windows"), ("sidebar", "outline")]);
    h.hover_at(egui::pos2(700.0, 20.0));
    h.run_steps(8);
    assert_eq!(h.query_all_by_label("Search").count(), 1);
    h.get_by_label("View & tools").click();
    h.run_steps(3);
    assert_eq!(h.query_all_by_label("Search").count(), 1, "nor its menu");
}

#[test]
fn a_wide_bar_keeps_every_tool_out_of_the_menu() {
    let mut h = with(&[("platform", "windows")]);
    h.hover_at(egui::pos2(700.0, 20.0));
    h.run_steps(8);
    h.get_by_label("View & tools").click();
    h.run_steps(3);
    assert_eq!(h.query_all_by_label("Search").count(), 1, "bar only");
    assert!(h.query_by_label("Full screen").is_some());
}

#[test]
fn the_menu_opens_the_shortcut_sheet_in_the_middle() {
    let mut h = with(&[("platform", "gnome")]);
    h.hover_at(egui::pos2(700.0, 20.0));
    h.run_steps(8);
    h.get_by_label("View & tools").click();
    h.run_steps(3);
    assert!(h.query_by_label("Esc").is_none(), "no list in the menu");
    h.get_by_label("Keyboard shortcuts").click();
    h.run_steps(3);
    assert!(mareader_ui_egui::shortcuts::is_open(&h.ctx));
    let menu = egui::Id::unique(mareader_ui_egui::view_menu::VIEW_MENU);
    assert!(!egui::Popup::is_id_open(&h.ctx, menu), "the menu made way");
    assert!(h.query_by_label("Esc").is_some());
    let f11 = h.get_by_label("F11").rect();
    let middle = h.ctx.content_rect().center();
    let sheet = h
        .ctx
        .memory(|m| m.area_rect(egui::Id::unique("shortcut-sheet")))
        .expect("shortcut sheet rect");
    assert!(
        (sheet.center().x - middle.x).abs() < 4.0,
        "centred: {sheet:?}"
    );
    let filter = h.get_by_label("Filter shortcuts").rect();
    assert!(f11.top() > filter.bottom(), "keys sit under the filter");
}

#[test]
fn command_slash_toggles_the_sheet_and_escape_shuts_it() {
    let mut h = with(&[("platform", "gnome")]);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Slash);
    h.run_steps(3);
    assert!(mareader_ui_egui::shortcuts::is_open(&h.ctx));
    h.event(egui::Event::Text("pane".into()));
    h.run_steps(3);
    assert!(h.query_by_label("Next pane").is_some());
    assert!(
        h.query_by_label("F11").is_none(),
        "full screen filtered out"
    );
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Slash);
    h.run_steps(3);
    assert!(
        !mareader_ui_egui::shortcuts::is_open(&h.ctx),
        "its key shuts it"
    );
    h.state_mut().queue(mareader_ui_egui::ui_command::Sent::Ui(
        UiCommand::ShowShortcuts,
    ));
    h.run_steps(3);
    h.key_press(egui::Key::Escape);
    h.run_steps(3);
    assert!(
        !mareader_ui_egui::shortcuts::is_open(&h.ctx),
        "Esc shuts it"
    );
}

#[test]
fn command_comma_opens_settings() {
    let mut h = harness(MareaderApp::default());
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
    h.run_steps(3);
    assert!(h.state().settings_window().is_open());
}

#[test]
fn a_toast_leaves_by_itself() {
    let mut h = with(&[("toast", "Copied")]);
    assert!(h.query_by_label("Copied").is_some());
    wait(&mut h, 3.0);
    assert!(h.state().toast().is_some(), "still up before 3.5 s");
    wait(&mut h, 1.0);
    assert!(h.state().toast().is_none());
    assert!(h.query_by_label("Copied").is_none());
}

#[test]
fn reading_a_toast_keeps_it_up() {
    let mut h = with(&[("toast", "Copied")]);
    h.get_by_label("Copied").hover();
    wait(&mut h, 6.0);
    assert!(h.state().toast().is_some(), "hover holds it");
    h.hover_at(egui::pos2(600.0, 300.0));
    wait(&mut h, 2.0);
    assert!(
        h.state().toast().is_some(),
        "its clock picks up where it stopped"
    );
    wait(&mut h, 2.0);
    assert!(h.state().toast().is_none());
}

#[test]
fn a_toast_throws_away_by_drag() {
    let mut h = with(&[("toast", "error:Could not open the file")]);
    let rest = h.get_by_label("Could not open the file").rect();
    swipe(&mut h, "Could not open the file", 160.0);
    h.drop_at(rest.center() + egui::vec2(160.0, 0.0));
    wait(&mut h, 0.5);
    assert!(h.state().toast().is_none());
}

#[test]
fn a_toast_sits_in_the_bottom_right_bed() {
    let h = with(&[("toast", "Copied")]);
    let card = h.get_by_label("Copied").rect();
    assert!((card.center().x - 1108.0).abs() < 2.0, "{card:?}");
    assert!((card.bottom() - 788.0).abs() < 1.0, "{card:?}");
}

#[test]
fn undo_on_a_toast_is_a_button_not_a_handle() {
    let mut h = with(&[("toast", "Saved notes"), ("toast", "undo:Moved_a_book")]);
    let undo = h.get_by_label("Undo").rect().center();
    h.hover_at(undo);
    h.run_steps(2);
    let cursor = h.output().platform_output.cursor_icon;
    assert_eq!(cursor, egui::CursorIcon::PointingHand);
    let rest = h.get_by_label("Moved a book").rect();
    h.drag_at(undo);
    h.run_steps(1);
    for step in 1..=4 {
        h.hover_at(undo + egui::vec2(10.0 * step as f32, 0.0));
        h.run_steps(1);
    }
    let held = h.get_by_label("Moved a book").rect();
    assert!((held.left() - rest.left()).abs() < 1.0, "it drags nothing");
    h.drop_at(undo + egui::vec2(40.0, 0.0));
    h.run_steps(3);
    assert!(!h.state().toasts().1, "nor opens the list");
    assert_eq!(stacked(&h).len(), 2);
}

#[test]
fn the_newest_undo_toast_has_a_working_shortcut() {
    let mut h = with(&[("toast", "undo:Moved_a_book")]);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Z);
    h.run_steps(4);
    assert!(stacked(&h).is_empty());
}

#[test]
fn a_stack_never_takes_more_than_its_bed() {
    let h = with(&[("toast", "Saved notes"), ("toast", "Copied link")]);
    let layer = h.ctx.memory(|m| m.area_rect(egui::Id::unique("toasts")));
    let band = egui::Rect::from_min_max(egui::pos2(1000.0, 700.0), egui::pos2(1200.0, 800.0));
    assert!(layer.is_some_and(|r| band.contains_rect(r)), "{layer:?}");
}

#[test]
fn toasts_stack_newest_in_front_and_clear_all_empties_it() {
    let mut h = with(&[
        ("toast", "Saved notes"),
        ("toast", "Copied link"),
        ("toast", "Exported list"),
    ]);
    assert_eq!(stacked(&h), ["Exported list", "Copied link", "Saved notes"]);
    assert!(h.query_by_label("Exported list").is_some());
    assert!(
        h.query_by_label("Saved notes").is_none(),
        "the ones behind peek"
    );
    h.get_by_label("Exported list").click();
    h.run_steps(3);
    h.get_by_label("Clear all").click();
    wait(&mut h, 0.5);
    assert!(stacked(&h).is_empty());
}

#[test]
fn the_same_words_again_count_instead_of_stacking() {
    let h = with(&[("toast", "Saved"), ("toast", "Saved")]);
    assert_eq!(stacked(&h), ["Saved"]);
}

#[test]
fn a_toast_swiped_away_goes_and_a_short_pull_springs_back() {
    let mut h = with(&[("toast", "Copied")]);
    let rest = h.get_by_label("Copied").rect();
    swipe(&mut h, "Copied", 32.0);
    let pulled = h.get_by_label("Copied").rect();
    assert!(pulled.left() > rest.left() + 12.0, "it follows the pointer");
    h.drop_at(pulled.center());
    wait(&mut h, 0.5);
    assert_eq!(stacked(&h), ["Copied"], "a short pull springs back");
    let back = h.get_by_label("Copied").rect();
    assert!((back.left() - rest.left()).abs() < 1.0, "{back:?}");
    swipe(&mut h, "Copied", 160.0);
    h.drop_at(rest.center() + egui::vec2(160.0, 0.0));
    wait(&mut h, 0.5);
    assert!(stacked(&h).is_empty());
}

#[test]
fn hovering_a_stack_keeps_the_ones_behind_peeking() {
    let mut h = with(&[("toast", "Saved notes"), ("toast", "Copied link")]);
    assert!(h.query_by_label("Saved notes").is_none());
    let front = h.get_by_label("Copied link").rect();
    h.get_by_label("Copied link").hover();
    h.run_steps(20);
    assert!(
        h.query_by_label("Saved notes").is_none(),
        "behind stays tucked underneath"
    );
    let held = h.get_by_label("Copied link").rect();
    assert!(
        (held.top() - front.top()).abs() < 1.0,
        "hover does not rearrange the pile"
    );
}

#[test]
fn clicking_a_stack_opens_a_list_of_every_toast() {
    let mut h = with(&[("toast", "Saved notes"), ("toast", "Copied link")]);
    h.get_by_label("Copied link").click();
    h.run_steps(3);
    assert!(h.state().toasts().1, "the click opens it");
    assert!(h.query_by_label("Notifications").is_some());
    assert!(h.query_by_label("Saved notes").is_some());
    assert!(h.query_by_label("Copied link").is_some());
    h.get_by_label("Show less").click();
    h.run_steps(3);
    assert!(!h.state().toasts().1);
    h.hover_at(egui::pos2(300.0, 300.0));
    h.run_steps(3);
    h.get_by_label("Copied link").click();
    h.run_steps(3);
    assert!(h.state().toasts().1, "the pile opens it too");
    let away = egui::pos2(300.0, 300.0);
    h.drag_at(away);
    h.run_steps(1);
    h.drop_at(away);
    h.run_steps(3);
    assert!(!h.state().toasts().1, "a click elsewhere closes it");
    assert_eq!(stacked(&h).len(), 2, "closing the list keeps the toasts");
}
