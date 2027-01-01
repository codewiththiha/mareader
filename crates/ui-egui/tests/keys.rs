//! Keys and glides: arrows, page keys, holds and page jumps, headless.

use egui::{Event, Key, Modifiers};
use egui_kittest::Harness;
use mareader_engine::command::Command;
use mareader_engine::pane::ViewMode;
use mareader_engine::pane::{Step, ZoomCommand};
use mareader_settings::ShortcutRow;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::pdf_view::{line_step, screen_step};
use mareader_ui_egui::ui_command::{Sent, UiCommand};

const HEIGHT: f32 = 700.0;

fn reader(options: &[(&str, &str)]) -> Harness<'static, MareaderApp> {
    let mut app = MareaderApp::default();
    app.set_option("workers", "0").ok();
    for (k, v) in options {
        app.set_option(k, v).ok();
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(900.0, HEIGHT))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(400)
        .build_eframe(|_| app);
    h.run_steps(3);
    h.run();
    h
}

fn offset(h: &Harness<'static, MareaderApp>) -> egui::Vec2 {
    let pane = h.state().active_pane();
    h.state().documents().offset(pane).unwrap_or_default()
}

fn current(h: &Harness<'static, MareaderApp>) -> usize {
    let pane = h.state().active_pane();
    h.state().documents().current(pane).unwrap_or(0)
}

fn near(a: f32, b: f32) -> bool {
    (a - b).abs() < 1.5
}

/// Edits settings as the settings window does.
fn settings(
    h: &mut Harness<'static, MareaderApp>,
    edit: impl FnOnce(&mut mareader_settings::Settings),
) {
    let mut s = h.state().settings().clone();
    edit(&mut s);
    h.state_mut()
        .queue(Sent::Engine(Command::SetSettings(Box::new(s))));
    h.run_steps(2);
}

#[test]
fn a_tap_moves_a_line_and_page_keys_nearly_a_screen() {
    let mut h = reader(&[("pdf", "sample:40")]);
    h.key_press(Key::ArrowDown);
    h.run();
    let line = line_step(HEIGHT);
    assert!(near(offset(&h).y, line), "{} after a tap", offset(&h).y);
    h.key_press(Key::J);
    h.run();
    assert!(near(offset(&h).y, 2.0 * line), "vim's j is the arrow");
    h.key_press(Key::PageDown);
    h.run();
    let screen = screen_step(HEIGHT);
    assert!(near(offset(&h).y, 2.0 * line + screen));
    h.key_press(Key::Space);
    h.run();
    assert!(near(offset(&h).y, 2.0 * line + 2.0 * screen));
    h.key_press_modifiers(egui::Modifiers::SHIFT, Key::Space);
    h.run();
    assert!(
        near(offset(&h).y, 2.0 * line + screen),
        "Shift+Space goes back"
    );
}

#[test]
fn a_key_pressed_mid_glide_adds_to_where_it_was_going() {
    let mut h = reader(&[("pdf", "sample:40")]);
    // The harness turns scroll glides off; the app's motion turns them on.
    assert!(h.ctx.global_style().scroll_animation.duration.max > 0.0);
    h.key_press(Key::PageDown);
    h.run_steps(3);
    let mid = offset(&h).y;
    assert!(mid > 0.0 && mid < screen_step(HEIGHT), "{mid} on the way");
    h.key_press(Key::PageDown);
    h.run();
    assert!(
        near(offset(&h).y, 2.0 * screen_step(HEIGHT)),
        "{}",
        offset(&h).y
    );
}

#[test]
fn a_held_arrow_glides_after_a_beat_and_stops_on_release() {
    let mut h = reader(&[("pdf", "sample:40")]);
    h.key_down(Key::ArrowDown);
    // Within the beat: only the tap's line.
    h.run_steps(15);
    let beat = offset(&h).y;
    assert!(near(beat, line_step(HEIGHT)), "{beat} before the glide");
    // A second more: the beat's last 0.1 s, then 0.9 s at 1000 pt/s.
    h.run_steps(60);
    let glided = offset(&h).y - beat;
    assert!((glided - 900.0).abs() < 20.0, "glided {glided}");
    h.key_up(Key::ArrowDown);
    h.run_steps(3);
    let stopped = offset(&h).y;
    h.run_steps(20);
    assert_eq!(offset(&h).y, stopped, "the glide ended with the key");
}

#[test]
fn across_the_column_arrows_turn_and_paged_modes_turn_on_page_keys() {
    let mut h = reader(&[("pdf", "sample:40")]);
    h.key_press(Key::ArrowRight);
    h.run();
    assert_eq!(current(&h), 1, "right turns even in the column");
    h.state_mut()
        .queue(Sent::Engine(Command::View(ViewMode::Single)));
    h.run();
    h.key_press(Key::PageDown);
    h.run();
    assert_eq!(current(&h), 2);
    h.key_press(Key::End);
    h.run();
    assert_eq!(current(&h), 39);
    h.key_press(Key::Home);
    h.run();
    assert_eq!(current(&h), 0);
}

#[test]
fn a_jump_glides_and_only_its_landing_is_drawn() {
    let mut h = reader(&[("pdf", "sample:300")]);
    let pane = h.state().active_pane();
    let (_, before) = h.state().documents().stats();
    h.state_mut()
        .queue(Sent::Engine(Command::GoTo { pane, page: 200 }));
    h.run_steps(4);
    let mid = offset(&h).y;
    assert_eq!(current(&h), 200, "the counter shows where it's going");
    h.run();
    assert!(offset(&h).y > mid, "it travelled over frames");
    let shown = h.state().documents().visible(pane).unwrap_or(0..0);
    assert!(shown.contains(&200), "landed on {shown:?}");
    // Two hundred pages flew past; none of them were drawn.
    let (_, after) = h.state().documents().stats();
    assert!(
        after <= before + shown.len() + 2,
        "{before} then {after} pages"
    );
}

#[test]
fn a_wheel_during_a_jump_takes_the_strip_back() {
    let mut h = reader(&[("pdf", "sample:300")]);
    let pane = h.state().active_pane();
    h.state_mut()
        .queue(Sent::Engine(Command::GoTo { pane, page: 200 }));
    h.run_steps(6);
    h.hover_at(egui::pos2(450.0, 400.0));
    h.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 100.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
        source: egui::MouseWheelSource::Wheel,
    });
    h.run();
    let stopped = offset(&h).y;
    h.run_steps(30);
    assert_eq!(offset(&h).y, stopped, "it stays where the wheel left it");
    // The page read follows the scroll again, not the other way about.
    let shown = h.state().documents().visible(pane).unwrap_or(0..0);
    assert!(shown.contains(&current(&h)), "{} in {shown:?}", current(&h));
    assert!(current(&h) < 200);
}

#[test]
fn with_scroll_to_page_off_a_jump_lands_at_once() {
    let mut h = reader(&[("pdf", "sample:300")]);
    settings(&mut h, |s| s.motion.scroll_jumps = false);
    let pane = h.state().active_pane();
    h.state_mut()
        .queue(Sent::Engine(Command::GoTo { pane, page: 200 }));
    h.run_steps(3);
    let shown = h.state().documents().visible(pane).unwrap_or(0..0);
    assert!(shown.contains(&200), "already on {shown:?}");
    let landed = offset(&h).y;
    h.key_press(Key::ArrowDown);
    h.run_steps(2);
    assert!(
        near(offset(&h).y - landed, line_step(HEIGHT)),
        "a tap lands too"
    );
}

#[test]
fn with_zoom_ease_off_a_step_lands_on_its_first_frame() {
    let scale = |h: &Harness<'static, MareaderApp>| {
        let pane = h.state().active_pane();
        h.state()
            .documents()
            .sheets(pane)
            .first()
            .map_or(0.0, |s| s.scale)
    };
    let mut h = reader(&[("pdf", "sample:10")]);
    h.state_mut()
        .queue(Sent::Engine(Command::Zoom(ZoomCommand::Step(Step::In))));
    h.run_steps(2);
    assert!(
        (scale(&h) - 1.5).abs() > 0.01,
        "eased: {} on the way",
        scale(&h)
    );
    h.run();
    settings(&mut h, |s| s.motion.zoom = false);
    h.state_mut()
        .queue(Sent::Engine(Command::Zoom(ZoomCommand::Step(Step::In))));
    h.run_steps(2);
    assert!((scale(&h) - 1.75).abs() < 0.01, "landed: {}", scale(&h));
}

#[test]
fn find_opens_the_bar_which_holds_the_title_bar_until_escape() {
    use egui_kittest::kittest::Queryable as _;
    let mut h = reader(&[("pdf", "sample:20")]);
    h.hover_at(egui::pos2(450.0, 400.0));
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::F);
    h.run();
    let pane = h.state().active_pane();
    assert_eq!(h.state().find().pane(), Some(pane));
    let _ = h.get_by_label("Close search");
    // Well past the bar's grace, the open search keeps it.
    h.run_steps(60);
    assert!(h.state().bar_shown());
    // The field takes typing: a bare j scrolls nothing.
    let before = offset(&h);
    h.event(egui::Event::Text("j".into()));
    h.key_press(Key::J);
    h.run();
    assert_eq!(offset(&h), before);
    h.key_press(Key::Escape);
    h.run_steps(60);
    assert!(!h.state().find().is_open());
    assert!(!h.state().bar_shown(), "it hides again");
}

#[test]
fn find_without_a_document_opens_the_library() {
    use egui_kittest::kittest::Queryable as _;
    let mut h = reader(&[]);
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::F);
    h.run();
    assert!(!h.state().find().is_open());
    assert!(h.state().library_showing());
    let search = h.get_by_label(mareader_ui_egui::library::search::LABEL);
    assert!(search.is_focused(), "its search takes the keys");
}

#[test]
fn a_press_outside_the_find_bar_closes_it() {
    let mut h = reader(&[("pdf", "sample:5")]);
    h.key_press_modifiers(egui::Modifiers::COMMAND, Key::F);
    h.run();
    assert!(h.state().find().is_open());
    let at = egui::pos2(200.0, 500.0);
    h.hover_at(at);
    for pressed in [true, false] {
        h.event(egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        h.step();
    }
    h.run();
    assert!(!h.state().find().is_open());
}

#[test]
fn the_search_button_toggles_the_find_bar() {
    use egui_kittest::kittest::Queryable as _;
    let mut h = reader(&[("pdf", "sample:5"), ("pinned", "true")]);
    h.get_by_label("Search").click();
    h.run();
    assert!(h.state().find().is_open());
    h.get_by_label("Search").click();
    h.run();
    assert!(!h.state().find().is_open(), "its own button closes it");
}

#[test]
fn opening_a_menu_closes_the_find_bar() {
    use egui_kittest::kittest::Queryable as _;
    let mut h = reader(&[("pdf", "sample:5"), ("pinned", "true")]);
    h.get_by_label("Search").click();
    h.run();
    assert!(h.state().find().is_open());

    h.get_by_label("Appearance").click();
    h.run_steps(4);
    assert!(
        !h.state().find().is_open(),
        "opening a menu dismisses the find bar"
    );

    h.get_by_label("Search").click();
    h.run_steps(4);
    assert!(h.state().find().is_open());
    let menu = egui::Id::unique(mareader_ui_egui::titlebar::APPEARANCE_POPOVER);
    assert!(!egui::Popup::is_id_open(&h.ctx, menu));
}

type App = Harness<'static, MareaderApp>;

fn combo(h: &mut App, key: Key, modifiers: Modifiers) {
    for pressed in [true, false] {
        h.event(Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        });
        h.run();
    }
}

fn open_shortcuts_tab(h: &mut App) {
    use egui_kittest::kittest::Queryable as _;
    h.state_mut().queue(Sent::Ui(UiCommand::ShowSettings));
    h.run_steps(6);
    for _ in 0..12 {
        h.get_by_label("Shortcuts").scroll_to_me();
        h.run_steps(2);
        h.get_by_label("Shortcuts").click();
        h.run_steps(3);
        if h.query_by_label("Find shortcut").is_some() {
            return;
        }
    }
}

fn retake_find(h: &mut App) {
    retake_binding(h, Key::F5, Modifiers::COMMAND);
}

fn retake_binding(h: &mut App, key: Key, modifiers: Modifiers) {
    use egui_kittest::kittest::Queryable as _;
    open_shortcuts_tab(h);
    for _ in 0..12 {
        h.get_by_label("Find shortcut").scroll_to_me();
        h.run_steps(2);
        h.get_by_label("Find shortcut").click();
        h.run_steps(2);
        if mareader_ui_egui::keymap::capturing(&h.ctx).is_some() {
            break;
        }
    }
    combo(h, key, modifiers);
    h.run_steps(3);
}

#[test]
fn a_retaken_shortcut_replaces_the_default() {
    use egui_kittest::kittest::Queryable as _;
    let mut h = reader(&[("pdf", "sample:5")]);
    retake_find(&mut h);
    let rows = &h.state().settings().chrome.shortcuts;
    assert!(
        rows.iter()
            .flatten()
            .any(|r| matches!(r, ShortcutRow::Set(c) if c.key == "F5")),
        "the retaken row is saved: {rows:?}"
    );
    h.state_mut().queue(Sent::Ui(UiCommand::CloseSettings));
    h.run_steps(2);
    combo(&mut h, Key::F5, Modifiers::COMMAND);
    h.run_steps(2);
    assert!(h.state().find().is_open(), "F5 opens find now");
    h.get_by_label("Close search").click();
    h.run_steps(2);
    assert!(!h.state().find().is_open());
    combo(&mut h, Key::F, Modifiers::COMMAND);
    h.run_steps(2);
    assert!(!h.state().find().is_open(), "the old key stays silent");
}

#[test]
fn a_removed_shortcut_stays_removed() {
    use egui_kittest::kittest::Queryable as _;
    let mut h = reader(&[("pdf", "sample:5")]);
    retake_find(&mut h);
    h.get_by_label("Clear Find shortcut").scroll_to_me();
    h.run_steps(2);
    h.get_by_label("Clear Find shortcut").click();
    h.run_steps(3);
    let rows = &h.state().settings().chrome.shortcuts;
    assert!(
        rows.iter()
            .flatten()
            .all(|r| !matches!(r, ShortcutRow::Set(c) if c.key == "F5")),
        "the retaken key is gone: {rows:?}"
    );
    h.state_mut().queue(Sent::Ui(UiCommand::CloseSettings));
    h.run_steps(2);
    combo(&mut h, Key::F5, Modifiers::COMMAND);
    h.run_steps(2);
    assert!(
        !h.state().find().is_open(),
        "a removed shortcut does nothing"
    );
}

#[test]
fn stealing_a_shortcut_names_what_it_cleared() {
    use egui_kittest::kittest::Queryable as _;
    let mut h = reader(&[("pdf", "sample:5")]);
    retake_binding(&mut h, Key::H, Modifiers::NONE);
    let rows = &h.state().settings().chrome.shortcuts;
    assert!(
        rows.iter()
            .flatten()
            .any(|r| matches!(r, ShortcutRow::Set(c) if c.key == "H")),
        "find took H: {rows:?}"
    );
    assert!(
        rows.iter()
            .flatten()
            .any(|r| matches!(r, ShortcutRow::Cleared)),
        "the old owner was cleared: {rows:?}"
    );
    assert!(
        h.query_by_label("Moved H from “Previous page”").is_some(),
        "the notice names both sides"
    );
    h.get_by_label("Undo").click();
    h.run_steps(3);
    let rows = &h.state().settings().chrome.shortcuts;
    assert!(
        rows.iter()
            .flatten()
            .all(|r| !matches!(r, ShortcutRow::Cleared)),
        "undo restored the cleared slot: {rows:?}"
    );
    assert!(
        rows.iter()
            .flatten()
            .all(|r| !matches!(r, ShortcutRow::Set(c) if c.key == "H")),
        "undo restored find too: {rows:?}"
    );
}

#[test]
fn restoring_defaults_can_be_undone() {
    use egui_kittest::kittest::Queryable as _;
    let mut h = reader(&[("pdf", "sample:5")]);
    retake_find(&mut h);
    h.get_by_label("Restore defaults").click();
    h.run_steps(3);
    let rows = &h.state().settings().chrome.shortcuts;
    assert!(
        rows.iter()
            .flatten()
            .all(|r| !matches!(r, ShortcutRow::Set(c) if c.key == "F5")),
        "defaults restored: {rows:?}"
    );
    assert!(h.query_by_label("Restored defaults").is_some());
    h.get_by_label("Undo").click();
    h.run_steps(3);
    let rows = &h.state().settings().chrome.shortcuts;
    assert!(
        rows.iter()
            .flatten()
            .any(|r| matches!(r, ShortcutRow::Set(c) if c.key == "F5")),
        "undo brought the retake back: {rows:?}"
    );
}

#[test]
fn the_shortcuts_search_filters_by_name() {
    use egui_kittest::kittest::Queryable as _;
    let mut h = reader(&[("pdf", "sample:5")]);
    open_shortcuts_tab(&mut h);
    h.get_by_label("Search shortcuts").click();
    h.run_steps(2);
    h.get_by_label("Search shortcuts").type_text("zoom");
    h.run_steps(3);
    assert!(
        h.query_by_label("Zoom in shortcut 1").is_some(),
        "zoom stays"
    );
    assert!(
        h.query_by_label("Find shortcut").is_none(),
        "find is filtered out"
    );
}

fn add_to_find(h: &mut App, key: Key, modifiers: Modifiers) {
    use egui_kittest::kittest::Queryable as _;
    open_shortcuts_tab(h);
    for _ in 0..12 {
        h.get_by_label("Add shortcut to Find").scroll_to_me();
        h.run_steps(2);
        h.get_by_label("Add shortcut to Find").click();
        h.run_steps(2);
        if mareader_ui_egui::keymap::capturing(&h.ctx).is_some() {
            break;
        }
    }
    combo(h, key, modifiers);
    h.run_steps(3);
}

#[test]
fn an_added_shortcut_joins_its_row_once() {
    use egui_kittest::kittest::Queryable as _;
    // Pin macOS glyphs; the host platform must not change them.
    let mut h = reader(&[("pdf", "sample:5"), ("platform", "mac")]);
    add_to_find(&mut h, Key::F5, Modifiers::COMMAND);
    let adds = &h.state().settings().chrome.shortcut_adds;
    assert!(
        adds.iter()
            .any(|a| a.action == "Find" && a.combo.key == "F5"),
        "the add is saved: {adds:?}"
    );
    assert!(
        h.query_by_label("Find shortcut 2").is_some(),
        "the added chip shows"
    );
    add_to_find(&mut h, Key::F5, Modifiers::COMMAND);
    let adds = &h.state().settings().chrome.shortcut_adds;
    assert_eq!(
        adds.iter().filter(|a| a.action == "Find").count(),
        1,
        "a duplicate is not added twice: {adds:?}"
    );
    assert!(
        h.query_by_label("“Find” already has ⌘F5").is_some(),
        "the duplicate is named"
    );
}

#[test]
fn folding_a_section_hides_its_rows() {
    use egui_kittest::kittest::Queryable as _;
    let mut h = reader(&[("pdf", "sample:5")]);
    open_shortcuts_tab(&mut h);
    h.get_by_label("Moving around").scroll_to_me();
    h.run_steps(2);
    h.get_by_label("Moving around").click();
    h.run_steps(2);
    assert!(
        h.query_by_label("Back shortcut 1").is_some(),
        "the rows remain while the body eases shut"
    );
    h.run_steps(30);
    assert!(
        h.query_by_label("Back shortcut 1").is_none(),
        "folded rows are gone"
    );
    assert!(
        h.query_by_label("Zoom in shortcut 1").is_some(),
        "other sections stay"
    );
}

#[test]
fn go_to_expands_the_section_that_lost_its_key() {
    use egui_kittest::kittest::Queryable as _;
    let mut h = reader(&[("pdf", "sample:5")]);
    open_shortcuts_tab(&mut h);
    h.get_by_label("Moving around").scroll_to_me();
    h.run_steps(2);
    h.get_by_label("Moving around").click();
    h.run_steps(30);
    assert!(h.query_by_label("Previous page shortcut 1").is_none());
    retake_binding(&mut h, Key::H, Modifiers::NONE);
    assert!(
        h.query_by_label("Moved H from “Previous page”").is_some(),
        "the toast names the loser"
    );
    h.get_by_label("Moved H from “Previous page”").click();
    h.run_steps(6);
    for _ in 0..6 {
        if h.query_by_label("Previous page shortcut 1").is_some() {
            break;
        }
        h.run_steps(2);
    }
    assert!(
        h.query_by_label("Previous page shortcut 1").is_some(),
        "go to expanded and scrolled to the row"
    );
}
