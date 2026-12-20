//! The whole app, headless: title bar, pin, panes and restyling.

mod bar_and_toasts;
mod options;
mod presets_and_panes;
mod toast_actions;

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mareader_engine::command::Command;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::ui_command::UiCommand;

fn harness(app: MareaderApp) -> Harness<'static, MareaderApp> {
    sized(app, egui::vec2(1200.0, 800.0))
}

fn sized(app: MareaderApp, size: egui::Vec2) -> Harness<'static, MareaderApp> {
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(64)
        .build_eframe(|_| app);
    h.run_steps(3);
    h
}

fn open_appearance(h: &mut Harness<'static, MareaderApp>) {
    h.hover_at(egui::pos2(600.0, 20.0));
    h.run_steps(2);
    h.get_by_label("Appearance").click();
    h.run_steps(2);
}

/// [`with`], with the engine's own two files kept in `dir`.
fn with_kept(dir: &std::path::Path, options: &[(&str, &str)]) -> Harness<'static, MareaderApp> {
    let mut app = MareaderApp::kept(dir);
    app.set_option("appearance_menu", "classic").ok();
    for (k, v) in options {
        app.set_option(k, v).map_err(|e| e.to_string()).ok();
    }
    harness(app)
}

pub(super) fn with(options: &[(&str, &str)]) -> Harness<'static, MareaderApp> {
    let mut app = MareaderApp::default();
    app.set_option("appearance_menu", "classic").ok();
    for (k, v) in options {
        app.set_option(k, v).map_err(|e| e.to_string()).ok();
    }
    harness(app)
}

/// [`with`], in a window tall enough for the whole sidebar, no scrolling.
fn with_tall(options: &[(&str, &str)]) -> Harness<'static, MareaderApp> {
    let mut app = MareaderApp::default();
    app.set_option("appearance_menu", "classic").ok();
    for (k, v) in options {
        app.set_option(k, v).map_err(|e| e.to_string()).ok();
    }
    sized(app, egui::vec2(1200.0, 1000.0))
}

fn open_settings(h: &mut Harness<'static, MareaderApp>) {
    h.hover_at(egui::pos2(700.0, 20.0));
    h.run_steps(8);
    // Settings stays in the reader menu, not the docked rail header.
    if h.query_by_label("Settings").is_none() {
        h.get_by_label("View & tools").click();
        h.run_steps(3);
    }
    if let Some(gear) = h.query_all_by_label("Settings").last() {
        gear.click();
    }
    h.run_steps(4);
}

/// Steps `secs` of app time at 60 frames a second.
fn wait(h: &mut Harness<'static, MareaderApp>, secs: f32) {
    h.run_steps((secs * 60.0).ceil() as usize);
}

/// Shown toasts, newest first.
fn stacked(h: &Harness<'static, MareaderApp>) -> Vec<String> {
    let (shown, _) = h.state().toasts();
    shown.iter().map(|t| t.message.clone()).collect()
}

/// Drags the toast saying `words` sideways by `by`, then lets go.
fn swipe(h: &mut Harness<'static, MareaderApp>, words: &str, by: f32) {
    let from = h.get_by_label(words).rect().center();
    h.hover_at(from);
    h.run_steps(1);
    h.drag_at(from);
    h.run_steps(1);
    for step in 1..=4 {
        h.hover_at(from + egui::vec2(by * step as f32 / 4.0, 0.0));
        h.run_steps(1);
    }
}

fn lights(h: &Harness<'static, MareaderApp>) -> mareader_ui_egui::platform::NativeLights {
    h.state().native_lights()
}

/// Split, the Panes tab opens on the pane looks; the switch is below.
fn independent_themes(h: &mut Harness<'static, MareaderApp>) {
    let switch = "Independent theme for each pane";
    h.get_by_role_and_label(Role::CheckBox, switch)
        .scroll_to_me();
    h.run();
    h.get_by_role_and_label(Role::CheckBox, switch).click();
}

#[test]
fn the_bar_appears_on_hover_and_hides_after_the_grace() {
    let mut h = with(&[]);
    assert!(!h.state().bar_shown());
    h.hover_at(egui::pos2(600.0, 20.0));
    h.run_steps(2);
    assert!(h.state().bar_shown());
    h.hover_at(egui::pos2(600.0, 400.0));
    h.run_steps(2);
    assert!(h.state().bar_shown(), "the 400 ms grace keeps it");
    for _ in 0..40 {
        h.step();
    }
    assert!(!h.state().bar_shown());
}

#[test]
fn a_split_adds_and_focuses_a_pane() {
    let mut h = with(&[]);
    h.state_mut()
        .queue(mareader_ui_egui::ui_command::Sent::Engine(Command::Split(
            mareader_workspace::SplitAxis::Horizontal,
        )));
    h.run_steps(2);
    assert_eq!(h.state().panes().len(), 2);
    assert_eq!(h.state().active_pane(), h.state().panes()[1]);
}

#[test]
fn the_bar_has_no_split_buttons() {
    let mut h = with(&[("platform", "windows")]);
    h.hover_at(egui::pos2(700.0, 20.0));
    h.run_steps(8);
    assert!(h.query_by_label("Search").is_some(), "the bar is up");
    h.get_by_label("View & tools").click();
    h.run_steps(3);
    // Panes split by dragging a book from the sidebar onto an edge.
    for gone in ["Split right", "Split down"] {
        assert!(h.query_by_label(gone).is_none(), "{gone}");
    }
}

#[test]
fn a_pinned_bar_stays_after_the_pointer_leaves() {
    let mut app = MareaderApp::default();
    app.set_option("pinned", "true")
        .map_err(|e| e.to_string())
        .ok();
    let mut h = harness(app);
    h.hover_at(egui::pos2(600.0, 500.0));
    for _ in 0..40 {
        h.step();
    }
    assert!(h.state().bar_shown());
}

#[test]
fn keep_title_bar_shown_holds_it_after_the_pointer_leaves() {
    let mut h = with(&[]);
    h.hover_at(egui::pos2(600.0, 20.0));
    h.run_steps(8);
    h.get_by_label("View & tools").click();
    h.run_steps(3);
    h.get_by_label("Keep title bar shown").click();
    h.run_steps(2);
    h.hover_at(egui::pos2(600.0, 500.0));
    for _ in 0..40 {
        h.step();
    }
    assert!(h.state().bar_shown());
}

#[test]
fn closing_a_pane_from_its_button_focuses_the_survivor() {
    let mut app = MareaderApp::default();
    app.set_option("panes", "2").map_err(|e| e.to_string()).ok();
    let mut h = harness(app);
    let survivor = h.state().panes()[0];
    h.hover_at(egui::pos2(900.0, 400.0));
    h.run_steps(2);
    h.get_by_label("Close pane").click();
    h.run_steps(2);
    assert_eq!(h.state().panes(), vec![survivor]);
    assert_eq!(h.state().active_pane(), survivor);
}

#[test]
fn an_appearance_change_restyles_on_the_frame_it_lands() {
    let mut h = with(&[]);
    let sepia = mareader_appearance::builtin_presets()
        .into_iter()
        .find(|p| p.id == "sepia")
        .map(|p| p.appearance)
        .unwrap_or_default();
    let want = mareader_ui_egui::theme::Tokens::new(&sepia);
    h.state_mut()
        .queue(mareader_ui_egui::ui_command::Sent::Engine(
            Command::SetAppearance(sepia),
        ));
    h.step();
    assert_eq!(mareader_ui_egui::theme::Tokens::get(&h.ctx), want);
    assert_eq!(h.ctx.global_style().visuals.panel_fill, want.surface);
}

#[test]
fn the_appearance_popover_switches_mode_and_keeps_the_bar() {
    let mut h = with(&[]);
    open_appearance(&mut h);
    h.get_by_label("Dark").click();
    h.run_steps(2);
    let base = h.state().settings().appearance.base;
    assert_eq!(base, mareader_appearance::BaseMode::Dark);
    assert!(mareader_ui_egui::theme::Tokens::get(&h.ctx).dark);
    h.hover_at(egui::pos2(600.0, 500.0));
    h.run_steps(40);
    assert!(h.state().bar_shown(), "an open popover holds the bar");
}

/// The popover hangs from the bar rather than its button.
#[test]
fn the_appearance_popover_hangs_off_the_bar_near_the_edge() {
    let mut h = with(&[]);
    open_appearance(&mut h);
    let id = egui::Id::unique(mareader_ui_egui::titlebar::APPEARANCE_POPOVER);
    let area = h
        .ctx
        .memory(|m| m.area_rect(id))
        .expect("the popover is laid out");
    let screen = h.ctx.content_rect();
    // The flyout rests at the window edge, inset by the margin.
    let margin = mareader_ui_egui::titlebar::FLYOUT_MARGIN;
    let off_right = screen.right() - area.right();
    assert!(
        (off_right - margin).abs() <= 1.0,
        "{off_right} points off the right edge, not {margin}"
    );
    // The flyout meets the bar without overlapping it.
    let bar_bottom = screen.top() + mareader_ui_egui::theme::TITLE_BAR_H;
    let off_bar = area.top() - bar_bottom;
    assert!(
        (-1.0..=1.0).contains(&off_bar),
        "{off_bar} points off the bar's underside at {bar_bottom}"
    );
}

#[test]
fn a_preset_swatch_applies_its_look() {
    let mut h = with(&[]);
    open_appearance(&mut h);
    h.get_by_label("Sepia").click();
    h.run_steps(2);
    let sepia = mareader_appearance::builtin_presets()
        .into_iter()
        .find(|p| p.id == "sepia")
        .map(|p| p.appearance);
    assert_eq!(Some(h.state().settings().appearance), sepia);
}

#[test]
fn preset_pills_are_content_sized_and_share_rows() {
    let mut h = with(&[]);
    open_appearance(&mut h);
    let long = h.get_by_label("Parchment").rect();
    let short = h.get_by_label("Night").rect();
    assert!(
        long.width() > short.width() + 4.0,
        "a longer name earns a wider pill: {:.1} vs {:.1}",
        long.width(),
        short.width()
    );
    let first = h.get_by_label("Cinema").rect().top();
    for label in ["Sepia", "Green", "Night", "Parchment"] {
        let top = h.get_by_label(label).rect().top();
        assert!(
            (top - first).abs() < 0.5,
            "{label} belongs on the first row with the other four"
        );
    }
}

#[test]
fn the_fixed_builtins_share_the_row_out_evenly() {
    let mut h = with(&[("save_preset", "Owl")]);
    open_appearance(&mut h);
    let names = ["Cinema", "Parchment", "Night", "Green", "Sepia"];
    let mut row: Vec<_> = names.iter().map(|n| h.get_by_label(n).rect()).collect();
    row.sort_by(|a, b| a.left().total_cmp(&b.left()));
    let gaps: Vec<f32> = row.windows(2).map(|p| p[1].left() - p[0].right()).collect();
    for g in &gaps {
        assert!(
            (g - gaps[0]).abs() < 0.6,
            "every built-in gap matches: {gaps:?}"
        );
    }
    let span = row[4].right() - row[0].left();
    let room = h.get_by_label("Custom").rect().width();
    assert!(
        (span - room).abs() < 1.5,
        "the five reach both edges: {span:.1} of {room:.1}"
    );
}

#[test]
fn the_last_pill_row_leaves_room_before_the_next_control() {
    let mut h = with(&[("save_preset", "Owl")]);
    open_appearance(&mut h);
    let mut bottom = f32::MIN;
    for n in ["Cinema", "Parchment", "Night", "Green", "Sepia"] {
        bottom = bottom.max(h.get_by_label(n).rect().bottom());
    }
    let next = h.get_by_label("Custom").rect().top();
    assert!(
        next - bottom >= 7.5,
        "a margin keeps the next control clear: {:.1}",
        next - bottom
    );
}

#[test]
fn pill_gaps_are_even_across_and_down() {
    let owned: Vec<_> = (0..8)
        .map(|i| ("save_preset", format!("Preset{i}/Wide")))
        .collect();
    let looks: Vec<_> = owned.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let mut h = with(&looks);
    open_appearance(&mut h);
    let mut rects: Vec<_> = (0..8)
        .map(|i| h.get_by_label(&format!("Preset{i}")).rect())
        .collect();
    rects.sort_by(|a, b| {
        a.top()
            .total_cmp(&b.top())
            .then(a.left().total_cmp(&b.left()))
    });
    let mut rows: Vec<Vec<egui::Rect>> = Vec::new();
    for r in rects {
        match rows.last_mut() {
            Some(row) if (row[0].top() - r.top()).abs() < 0.5 => row.push(r),
            _ => rows.push(vec![r]),
        }
    }
    assert!(rows.len() > 1, "eight names wrap onto more than one row");
    let across = rows[0][1].left() - rows[0][0].right();
    let down = rows[1][0].top() - rows[0][0].bottom();
    assert!(
        (across - down).abs() < 0.75,
        "even breathing room: {across:.2} across vs {down:.2} down"
    );
    assert!(across < 7.5, "the gap stays tight: {across:.2}");
}

#[test]
fn preset_pills_are_wide_enough_for_their_names() {
    let mut h = with(&[]);
    open_appearance(&mut h);
    let font = egui::FontId::proportional(11.0);
    for label in ["Sepia", "Green", "Night", "Parchment", "Cinema"] {
        let pill = h.get_by_label(label).rect();
        let name = h.ctx.fonts_mut(|f| {
            f.layout_no_wrap(label.into(), font.clone(), egui::Color32::WHITE)
                .size()
                .x
        });
        assert!(
            name <= pill.width(),
            "{label}: {name:.1} of text in a {:.1} pill",
            pill.width()
        );
    }
}

#[test]
fn the_bar_toggle_docks_the_sidebar_and_hands_closing_to_it() {
    let mut h = with(&[]);
    h.hover_at(egui::pos2(600.0, 20.0));
    h.run_steps(8);
    h.get_by_label("Toggle sidebar").click();
    h.run_steps(30);
    assert!(h.state().sidebar().is_open());
    assert!(h.query_by_label("Toggle sidebar").is_none());
    h.get_by_label("Collapse sidebar").click();
    h.run_steps(30);
    assert!(!h.state().sidebar().is_open());
}

#[test]
fn the_bar_band_starts_after_a_docked_sidebar() {
    let mut h = with(&[("sidebar", "outline")]);
    h.hover_at(egui::pos2(150.0, 20.0));
    h.run_steps(4);
    assert!(!h.state().bar_shown(), "the rail's header is not the band");
    h.hover_at(egui::pos2(700.0, 20.0));
    h.run_steps(4);
    assert!(h.state().bar_shown());
}

#[test]
fn the_switcher_changes_panel_and_a_reclick_keeps_it() {
    use mareader_ui_egui::sidebar::Panel;
    let mut h = with(&[("sidebar", "thumbnails")]);
    h.get_by_role_and_label(Role::Button, "Outline").click();
    h.run_steps(2);
    assert_eq!(h.state().sidebar().panel(), Panel::Outline);
    h.get_by_role_and_label(Role::Button, "Outline").click();
    h.run_steps(2);
    assert!(h.state().sidebar().is_open());
    assert_eq!(h.state().sidebar().panel(), Panel::Outline);
}

#[test]
fn a_floating_sidebar_opens_from_the_edge_and_closes_after_the_grace() {
    let mut h = with(&[("float", "true")]);
    h.hover_at(egui::pos2(600.0, 20.0));
    h.run_steps(8);
    assert!(h.query_by_label("Toggle sidebar").is_some());
    h.hover_at(egui::pos2(2.0, 400.0));
    h.run_steps(4);
    assert!(h.state().sidebar().is_open());
    h.hover_at(egui::pos2(150.0, 400.0));
    h.run_steps(30);
    assert!(h.state().sidebar().is_open(), "on the rail it stays");
    h.hover_at(egui::pos2(800.0, 400.0));
    h.run_steps(4);
    assert!(h.state().sidebar().is_open(), "the grace keeps it a moment");
    h.run_steps(30);
    assert!(!h.state().sidebar().is_open());
}

#[test]
fn the_edge_waits_while_the_pointer_is_in_the_title_bar() {
    let mut h = with(&[("platform", "mac"), ("float", "true")]);
    h.hover_at(egui::pos2(600.0, 20.0));
    wait(&mut h, 0.5);
    assert!(h.state().bar_shown());
    // Overshooting the bar's buttons onto the edge doesn't move them.
    h.hover_at(egui::pos2(2.0, 20.0));
    wait(&mut h, 0.2);
    assert!(!h.state().sidebar().is_open(), "a brush past the edge");
    wait(&mut h, 0.45);
    assert!(h.state().sidebar().is_open(), "resting there opens it");
    // Below the bar the edge opens at once.
    let mut h = with(&[("platform", "mac"), ("float", "true")]);
    h.hover_at(egui::pos2(600.0, 20.0));
    wait(&mut h, 0.5);
    h.hover_at(egui::pos2(2.0, 400.0));
    h.run_steps(2);
    assert!(h.state().sidebar().is_open());
}

#[test]
fn escape_closes_the_sidebar() {
    let mut h = with(&[("sidebar", "outline")]);
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().sidebar().is_open());
}

#[test]
fn a_command_schedules_the_frame_that_shows_it() {
    let mut h = with(&[("float", "true"), ("sidebar", "outline")]);
    h.run_steps(2);
    h.state_mut().queue(mareader_ui_egui::ui_command::Sent::Ui(
        UiCommand::CloseSidebar,
    ));
    // `run` steps only while the app asks for frames, like a real window.
    h.run();
    assert!(h.query_by_label("Collapse sidebar").is_none(), "faded out");
}

#[test]
fn the_gear_opens_settings_and_escape_closes_only_them() {
    let mut h = with(&[("sidebar", "outline")]);
    open_settings(&mut h);
    assert!(h.state().settings_window().is_open());
    h.key_press(egui::Key::Escape);
    h.run_steps(2);
    assert!(!h.state().settings_window().is_open());
    assert!(h.state().sidebar().is_open(), "Escape was the window's");
}

#[test]
fn a_settings_switch_applies_on_the_frame_it_flips() {
    let mut h = with(&[("settings", "layout")]);
    assert!(h.query_by_label("Overlay sidebar").is_none());
    h.get_by_role_and_label(Role::CheckBox, "Frosted glass")
        .click();
    h.step();
    h.step();
    assert!(!h.state().settings().chrome.glass);
}

#[test]
fn the_system_asking_for_less_motion_stills_it_like_the_master() {
    use mareader_ui_egui::motion;
    let mut h = with(&[]);
    assert!(motion::enabled(&h.ctx) && !motion::reduced(&h.ctx));
    h.state_mut().set_option("reduced", "true").ok();
    h.run_steps(2);
    assert!(!motion::enabled(&h.ctx) && motion::reduced(&h.ctx));
    assert_eq!(motion::icon_secs(&h.ctx, 0.5), 0.0);
    assert_eq!(h.ctx.global_style().animation_time, 0.0);
    assert!(
        h.state().settings().motion.enabled,
        "the setting is the user's"
    );
}

#[test]
fn the_glass_switch_starts_on_and_turns_it_off() {
    let mut h = with(&[("settings", "layout")]);
    assert!(h.state().settings().chrome.glass);
    h.get_by_role_and_label(Role::CheckBox, "Frosted glass")
        .click();
    h.step();
    h.step();
    assert!(!h.state().settings().chrome.glass);
}

#[test]
fn the_motion_tab_hides_each_switch_with_the_master() {
    use mareader_engine::settings::Tab;
    let mut h = with(&[("settings", "animations")]);
    let each = "Icon animations";
    assert!(h.query_by_role_and_label(Role::CheckBox, each).is_some());
    h.get_by_role_and_label(Role::CheckBox, "Animations")
        .click();
    h.run_steps(2);
    assert!(!h.state().settings().motion.enabled);
    assert!(h.query_by_role_and_label(Role::CheckBox, each).is_none());
    // The tab stays put, so the list never shifts.
    let tab = h.state().settings_window().tab();
    assert_eq!(tab, Tab::Motion);
}
