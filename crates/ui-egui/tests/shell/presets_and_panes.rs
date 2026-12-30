//! Traffic lights, user appearance presets, and split-pane looks.

use egui_kittest::kittest::{NodeT as _, Queryable as _};

use super::*;

#[test]
fn an_open_stack_holds_its_toasts() {
    let mut h = with(&[("toast", "Saved notes"), ("toast", "Copied link")]);
    h.run_steps(2);
    h.state_mut().set_option("toasts", "open").ok();
    h.hover_at(egui::pos2(300.0, 300.0));
    wait(&mut h, 8.0);
    assert_eq!(stacked(&h).len(), 2);
    h.get_by_label("Clear all").click();
    wait(&mut h, 0.5);
    assert!(stacked(&h).is_empty());
    assert!(!h.state().toasts().1);
}

#[test]
fn a_refused_split_says_why() {
    use mareader_workspace::SplitAxis;
    let mut h = with(&[("panes", "4")]);
    h.state_mut()
        .queue(mareader_ui_egui::ui_command::Sent::Engine(Command::Split(
            SplitAxis::Horizontal,
        )));
    h.run_steps(3);
    let toast = h.state().toast().map(|t| t.message.clone());
    assert!(toast.is_some_and(|m| m.contains("4 panes")));
}

#[test]
fn an_open_sidebar_keeps_the_lights_while_the_bar_hides() {
    let mut h = with(&[("platform", "mac"), ("sidebar", "outline")]);
    h.hover_at(egui::pos2(700.0, 500.0));
    wait(&mut h, 1.0);
    assert!(!h.state().bar_shown());
    assert_eq!((lights(&h).shift, lights(&h).opacity), (0.0, 1.0));
}

#[test]
fn closing_the_sidebar_slides_the_lights_away() {
    let mut h = with(&[("platform", "mac"), ("sidebar", "outline")]);
    h.hover_at(egui::pos2(700.0, 500.0));
    wait(&mut h, 1.0);
    h.state_mut().queue(mareader_ui_egui::ui_command::Sent::Ui(
        UiCommand::CloseSidebar,
    ));
    wait(&mut h, 0.15);
    let mid = lights(&h);
    assert!(
        mid.shift < 0.0 && mid.shift > -mareader_ui_egui::sidebar::WIDTH,
        "{mid:?}"
    );
    assert_eq!(mid.opacity, 1.0, "they ride the rail, no fade");
    wait(&mut h, 0.5);
    assert_eq!(lights(&h).opacity, 0.0, "gone with it; the bar is hidden");
}

#[test]
fn without_a_sidebar_the_lights_come_with_the_bar() {
    let mut h = with(&[("platform", "mac")]);
    h.hover_at(egui::pos2(700.0, 500.0));
    wait(&mut h, 1.0);
    assert_eq!(lights(&h).opacity, 0.0);
    h.hover_at(egui::pos2(600.0, 20.0));
    wait(&mut h, 0.5);
    assert_eq!((lights(&h).shift, lights(&h).opacity), (0.0, 1.0));
}

#[test]
fn the_hovered_sidebar_takes_over_the_titlebar_lights() {
    let mut h = with(&[("platform", "mac"), ("float", "true")]);
    h.hover_at(egui::pos2(600.0, 20.0));
    wait(&mut h, 0.5);
    assert!(h.state().bar_shown());
    assert_eq!(
        lights(&h).opacity,
        1.0,
        "the bar hosts lights while the rail is closed"
    );
    h.hover_at(egui::pos2(2.0, 400.0));
    wait(&mut h, 0.12);
    h.hover_at(egui::pos2(100.0, 400.0));
    let mid = lights(&h);
    assert!(mid.shift < 0.0 && mid.opacity == 1.0, "{mid:?}");
    wait(&mut h, 0.5);
    assert_eq!((lights(&h).shift, lights(&h).opacity), (0.0, 1.0));
}

#[test]
fn the_closed_bar_keeps_its_gutter_regardless_of_old_overlay_setting() {
    for old in ["true", "false"] {
        let mut h = with(&[("platform", "mac"), ("float", old)]);
        h.hover_at(egui::pos2(600.0, 20.0));
        wait(&mut h, 0.5);
        let inset = mareader_ui_egui::platform::Platform::Mac.leading_inset();
        assert!(h.get_by_label("Toggle sidebar").rect().left() >= inset);
    }
}

#[test]
fn the_floating_rail_slides_in_solid_not_fading() {
    let mut h = with(&[("float", "true"), ("platform", "gnome")]);
    h.hover_at(egui::pos2(2.0, 400.0));
    wait(&mut h, 0.15);
    let shift = h.state().sidebar().offset().unwrap_or(0.0);
    assert!(shift < -20.0, "still on its way in: {shift}");
    let image = h.render().map_err(|e| e.to_string());
    let Ok(image) = image else {
        return;
    };
    let x = (mareader_ui_egui::sidebar::WIDTH + shift - 10.0) as u32;
    let [r, g, b, _] = image.get_pixel(x, 400).0;
    let [pr, pg, pb, _] = image.get_pixel(900, 400).0;
    assert_ne!((r, g, b), (pr, pg, pb), "the rail shows");
    let settled = {
        h.hover_at(egui::pos2(100.0, 400.0));
        wait(&mut h, 0.6);
        h.render()
            .map(|i| i.get_pixel(278, 400).0)
            .unwrap_or([r, g, b, 255])
    };
    assert_eq!([r, g, b], settled[..3], "same colour mid-slide as at rest");
}

#[test]
fn saving_the_look_adds_a_preset_that_is_picked() {
    let mut h = with(&[("preset", "sepia")]);
    open_appearance(&mut h);
    h.get_by_label("Save current look").click();
    h.run_steps(2);
    h.event(egui::Event::Text("Night owl".into()));
    h.run_steps(1);
    h.key_press(egui::Key::Enter);
    h.run_steps(2);
    let s = h.state().settings();
    let saved = s
        .user_presets
        .first()
        .map(|p| (p.name.as_str(), p.appearance));
    assert_eq!(saved, Some(("Night owl", s.appearance)));
    assert!(h.query_all_by_label("Custom").count() > 0, "named section");
    let picked = h.get_by_label("Night owl").accesskit_node().toggled();
    assert_eq!(picked, Some(egui::accesskit::Toggled::True));
    assert!(
        h.query_by_label("Save current look").is_some(),
        "the form closed"
    );
}

#[test]
fn a_user_preset_shows_in_its_section_and_deletes_from_its_card() {
    let mut h = with(&[("save_preset", "Owl/Evening")]);
    open_appearance(&mut h);
    h.get_by_label("Evening");
    assert!(h.query_by_label("Delete Sepia").is_none(), "built-ins stay");
    h.get_by_label("Owl").hover();
    h.run_steps(2);
    h.get_by_label("Delete Owl").click();
    h.run_steps(2);
    assert!(h.state().settings().user_presets.is_empty());
    assert!(h.query_by_label("Owl").is_none());
}

#[test]
fn a_hue_landmark_tints_at_a_gentle_strength() {
    let mut h = with(&[]);
    open_appearance(&mut h);
    h.get_by_label("Rose hue").click();
    h.run_steps(2);
    let a = h.state().settings().appearance;
    assert_eq!((a.tint_hue, a.tint_strength), (14, 18));
}

#[test]
fn the_appearance_popover_grows_to_its_cap_then_scrolls() {
    let looks: Vec<_> = (0..12)
        .map(|i| ("save_preset", format!("L{i}/S{}", i % 4)))
        .collect();
    let looks: Vec<_> = looks.iter().map(|(k, v)| (*k, v.as_str())).collect();
    let mut h = with(&looks);
    open_appearance(&mut h);
    h.run_steps(4);
    let id = egui::Id::unique(mareader_ui_egui::titlebar::APPEARANCE_POPOVER);
    let rect = h
        .ctx
        .memory(|m| m.area_rect(id))
        .unwrap_or(egui::Rect::NOTHING);
    let cap = mareader_ui_egui::appearance_menu::MAX_HEIGHT;
    assert!(rect.height() >= cap, "{} tall", rect.height());
    assert!(rect.height() < cap + 40.0, "{} tall", rect.height());
}

#[test]
fn slider_values_never_widen_the_appearance_popover() {
    let mut h = with(&[]);
    open_appearance(&mut h);
    let id = egui::Id::unique(mareader_ui_egui::titlebar::APPEARANCE_POPOVER);
    let width = |h: &Harness<'static, MareaderApp>| {
        h.ctx.memory(|m| m.area_rect(id)).map_or(0.0, |r| r.width())
    };
    let mut a = h.state().settings().appearance;
    (a.tint_strength, a.overlay_scale, a.noise_intensity) = (0, 25, 0);
    h.state_mut()
        .queue(mareader_ui_egui::ui_command::Sent::Engine(
            Command::SetAppearance(a),
        ));
    h.run_steps(3);
    let narrow = width(&h);
    (a.tint_strength, a.overlay_scale, a.noise_intensity) = (100, 400, 100);
    h.state_mut()
        .queue(mareader_ui_egui::ui_command::Sent::Engine(
            Command::SetAppearance(a),
        ));
    h.run_steps(3);
    assert!(narrow > 0.0, "the popover is open");
    assert_eq!(
        width(&h),
        narrow,
        "\"400 %\" takes no more room than \"25 %\""
    );
}

#[test]
fn the_popover_offers_pane_modes_only_while_split() {
    let modes = ["Theme per pane", "Separate overlay per pane"];
    let mut h = with(&[]);
    open_appearance(&mut h);
    for label in modes {
        assert!(h.query_by_role_and_label(Role::CheckBox, label).is_none());
    }
    let mut h = with(&[("panes", "2")]);
    open_appearance(&mut h);
    let last = h.get_by_label("Animated").rect().bottom();
    for label in modes {
        let top = h.get_by_role_and_label(Role::CheckBox, label).rect().top();
        assert!(top > last, "{label} sits at {top}, above {last}");
    }
}

#[test]
fn clicking_a_group_label_folds_and_unfolds_it() {
    let mut h = with(&[]);
    open_appearance(&mut h);
    for (group, inside) in [("Film grain", "Static"), ("Presets", "Sepia")] {
        h.get_by_label(group).click();
        h.run_steps(2);
        assert!(h.query_by_label(inside).is_none(), "{group} folded");
        h.get_by_label(group).click();
        h.run_steps(2);
        assert!(h.query_by_label(inside).is_some(), "{group} unfolded");
    }
}

#[test]
fn a_preset_section_folds_on_its_own() {
    let mut h = with(&[("save_preset", "Owl/Evening")]);
    open_appearance(&mut h);
    h.get_by_label("Evening").click();
    h.run_steps(2);
    assert!(h.query_by_label("Owl").is_none(), "its cards fold away");
    assert!(h.query_by_label("Sepia").is_some(), "other sections stay");
}

#[test]
fn independent_themes_from_settings_colour_the_other_pane() {
    let mut h = with(&[("panes", "2"), ("settings", "panes")]);
    independent_themes(&mut h);
    h.run_steps(3);
    let app = h.state();
    assert!(app.settings().workspace.independent_themes);
    let (one, two) = match app.panes()[..] {
        [one, two] => (one, two),
        _ => panic!("two panes"),
    };
    assert_eq!(
        app.look(one),
        app.settings().appearance,
        "the front keeps it"
    );
    let own = app.look(two);
    assert_eq!(own.tint_strength, mareader_appearance::PANE_TINT_STRENGTH);
    assert_ne!(own.tint_hue, app.look(one).tint_hue);
}

#[test]
fn a_mode_switch_changes_only_the_active_pane_unless_shared() {
    for shared in [false, true] {
        let flag = if shared { "true" } else { "false" };
        let options = [
            ("panes", "2"),
            ("independent", "true"),
            ("shared_base", flag),
        ];
        let mut h = with(&options);
        h.state_mut().set_option("focus", "2").ok();
        h.run();
        open_appearance(&mut h);
        h.get_by_label("Dark").click();
        h.run_steps(2);
        let app = h.state();
        let dark = |p| app.look(p).base == mareader_appearance::BaseMode::Dark;
        let (one, two) = (app.panes()[0], app.panes()[1]);
        assert!(dark(two), "the active pane is dark");
        assert_eq!(dark(one), shared, "the other follows only when shared");
        assert_eq!(app.settings().appearance.base.is_dark(), shared);
    }
}

#[test]
fn picture_scope_segments_take_over_without_leaving_both_flags_on() {
    let mut h = with(&[("panes", "2"), ("backdrop", "misty-pine")]);
    open_appearance(&mut h);
    let pics = |h: &Harness<'static, MareaderApp>| {
        let w = &h.state().settings().workspace;
        (w.independent_backdrops, w.backdrop_window)
    };
    let click = |h: &mut Harness<'static, MareaderApp>, label: &str| {
        h.get_by_role_and_label(egui::accesskit::Role::Button, label)
            .click();
        h.run_steps(2);
    };

    assert!(h.query_by_label("Picture scope").is_some());
    assert!(h.query_by_label("Picture per pane").is_none());
    assert!(h.query_by_label("One picture for all panes").is_none());
    click(&mut h, "Window");
    assert_eq!(pics(&h), (false, true));
    click(&mut h, "Per pane");
    assert_eq!(
        pics(&h),
        (true, false),
        "one click takes over, not both off"
    );
    click(&mut h, "Window");
    assert_eq!(pics(&h), (false, true));
    click(&mut h, "Shared");
    assert_eq!(pics(&h), (false, false));
}

#[test]
fn the_interface_wears_the_look_of_the_pane_split_from() {
    let options = [("panes", "3"), ("independent", "true")];
    let mut h = with(&options);
    let panes = h.state().panes();
    let (one, two) = (panes[0], panes[1]);
    open_appearance(&mut h);
    h.get_by_label("Dark").click();
    h.run_steps(2);
    assert!(h.state().settings().appearance.base.is_dark());
    assert_eq!(h.state().look(one), h.state().settings().appearance);
    let heir = h.state().look(two);
    h.state_mut()
        .queue(mareader_ui_egui::ui_command::Sent::Engine(
            Command::ClosePane(one),
        ));
    h.run_steps(3);
    assert_eq!(h.state().panes().len(), 2);
    assert_eq!(h.state().settings().appearance, heir, "the heir's look");
}

#[test]
fn closing_to_one_pane_keeps_the_survivor_s_own_look() {
    let mut h = with(&[("panes", "2"), ("independent", "true")]);
    let two = h.state().panes()[1];
    let own = h.state().look(two);
    let one = h.state().panes()[0];
    h.state_mut()
        .queue(mareader_ui_egui::ui_command::Sent::Engine(
            Command::ClosePane(one),
        ));
    h.run_steps(3);
    assert_eq!(h.state().panes(), vec![two]);
    assert_eq!(
        h.state().settings().appearance,
        own,
        "the window took it over"
    );
}

#[test]
fn view_menu_exposes_switch_state_and_updates_it_without_closing() {
    use egui::accesskit::Toggled;

    let mut h = with(&[("pinned", "true")]);
    h.get_by_label("View & tools").click();
    h.run_steps(3);
    assert_eq!(
        h.get_by_label("Keep title bar shown")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    assert_eq!(
        h.get_by_label("Distraction-free")
            .accesskit_node()
            .toggled(),
        Some(Toggled::False)
    );
    h.get_by_label("Keep title bar shown").click();
    h.run_steps(3);
    assert_eq!(
        h.get_by_label("Keep title bar shown")
            .accesskit_node()
            .toggled(),
        Some(Toggled::False)
    );
    h.get_by_label("Keep title bar shown").click();
    h.run_steps(3);
    assert_eq!(
        h.get_by_label("Keep title bar shown")
            .accesskit_node()
            .toggled(),
        Some(Toggled::True)
    );
    assert!(h.query_by_label("Settings").is_some());
    assert!(h.query_by_label("Keyboard shortcuts").is_some());
}
