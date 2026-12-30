use egui::accesskit::Role;
use egui::{Event, Key, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use mareader_appearance::Rgb;
use mareader_engine::command::Command;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::titlebar::APPEARANCE_POPOVER;
use mareader_ui_egui::ui_command::{Sent, UiCommand};

use crate::common::click_at;

fn reader(options: &[(&str, &str)]) -> Harness<'static, MareaderApp> {
    reader_with_size(options, egui::vec2(1200.0, 800.0))
}

fn reader_with_size(options: &[(&str, &str)], size: egui::Vec2) -> Harness<'static, MareaderApp> {
    let mut app = MareaderApp::default();
    app.set_option("workers", "0").ok();
    for (key, value) in options {
        app.set_option(key, value).expect("valid test option");
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(400)
        .build_eframe(|_| app);
    h.run_steps(6);
    h
}

fn show_appearance(h: &mut Harness<'static, MareaderApp>) {
    h.state_mut().queue(Sent::Ui(UiCommand::ShowAppearance));
    h.run_steps(4);
}

fn click(h: &mut Harness<'static, MareaderApp>, label: &str) {
    h.get_by_label(label).scroll_to_me();
    h.run();
    h.get_by_label(label).click();
    h.run_steps(3);
}

fn first_rect(h: &Harness<'static, MareaderApp>, label: &str) -> Rect {
    h.query_all_by_label(label)
        .next()
        .unwrap_or_else(|| panic!("missing label {label}"))
        .rect()
}

fn assert_dim_order(h: &Harness<'static, MareaderApp>) {
    let dim = first_rect(h, "Dim colour");
    let strength = first_rect(h, "Dim strength");
    let readability = first_rect(h, "Readability");
    assert!(
        dim.top() < strength.top(),
        "Dim colour stays above strength"
    );
    assert!(
        strength.top() < readability.top(),
        "Dim strength stays before Readability"
    );
}

fn popover_rect(h: &Harness<'static, MareaderApp>) -> Rect {
    h.ctx
        .memory(|memory| memory.area_rect(egui::Id::unique(APPEARANCE_POPOVER)))
        .expect("Appearance popover is laid out")
}

fn color_well(h: &Harness<'static, MareaderApp>, label: &str) -> Option<Rect> {
    h.query_by_role_and_label(Role::ColorWell, label)
        .map(|node| node.rect())
}

fn click_color_well(h: &mut Harness<'static, MareaderApp>, label: &str) {
    h.get_by_role_and_label(Role::ColorWell, label)
        .scroll_to_me();
    h.run();
    let rect = color_well(h, label).unwrap_or_else(|| panic!("missing colour well for {label}"));
    click_at(h, rect.center());
    h.run_steps(3);
}

fn assert_detached_popup(h: &Harness<'static, MareaderApp>, label: &str) {
    if h.query_by_label("Hue").is_none() {
        let mut nodes = Vec::new();
        for node in h.root().children_recursive() {
            let info = node.accesskit_node();
            let name = info.label().unwrap_or_default();
            if info.role() == Role::Slider
                || info.role() == Role::TextInput
                || name.contains("Hue")
                || name.contains("colour")
            {
                nodes.push((info.role(), name.to_owned(), node.rect()));
            }
        }
        let parent_open = egui::Popup::is_id_open(
            &h.ctx,
            egui::Id::unique(mareader_ui_egui::titlebar::APPEARANCE_POPOVER),
        );
        let colour_open = mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx);
        panic!(
            "detached popup missing for {label}: parent_open={parent_open}, colour_open={colour_open}, nodes={nodes:#?}"
        );
    }
    assert!(h.query_by_label("Hue").is_some());
    assert!(h.query_by_label("Colour spectrum").is_none());
    assert!(h.query_by_label("Hue ring").is_none());
    assert!(
        h.query_by_label("Stroke colour hue and dark/light")
            .is_none()
    );
}

#[test]
fn classic_rows_use_shared_popup_color_wells() {
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("backdrop", "misty-pine"),
        ("appearance_menu", "classic"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Backdrop");
    assert!(egui::Popup::is_id_open(
        &h.ctx,
        egui::Id::unique(APPEARANCE_POPOVER)
    ));
    assert_dim_order(&h);
    let width = popover_rect(&h).width();

    assert!(color_well(&h, "Dim colour").is_some());
    click(&mut h, "Stroke");
    assert!(egui::Popup::is_id_open(
        &h.ctx,
        egui::Id::unique(APPEARANCE_POPOVER)
    ));
    let well = color_well(&h, "Stroke colour").expect("Stroke colour well");
    let parent = popover_rect(&h);
    assert!(
        parent.contains(well.center()),
        "colour well {well:?} is outside Appearance {parent:?}"
    );
    click_at(&mut h, well.center());
    h.run_steps(3);
    assert_eq!(popover_rect(&h).width(), width);
    assert_detached_popup(&h, "Stroke colour");
}

#[test]
fn dial_wheel_uses_hue_and_radial_dark_light_without_changing_tint() {
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("panes", "2"),
        ("pinned", "true"),
        ("appearance_menu", "dial_deck"),
        ("backdrop", "misty-pine"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Page");
    assert_dim_order(&h);
    let width = popover_rect(&h).width();
    click(&mut h, "Stroke");
    let tint_before = {
        let a = h.state().settings().appearance;
        (a.tint_hue, a.tint_strength)
    };

    click(&mut h, "Stroke colour custom colour");
    let wheel_label = "Stroke colour hue and dark/light";
    h.get_by_role_and_label(Role::Slider, wheel_label)
        .scroll_to_me();
    h.run();
    assert!(h.query_by_label("Hue").is_none(), "no detached egui popup");
    assert!(h.query_by_label("Colour spectrum").is_none());
    assert!(h.query_by_label("Hue ring").is_none());
    assert_eq!(popover_rect(&h).width(), width);
    let wheel = h.get_by_role_and_label(Role::Slider, wheel_label).rect();
    click_at(&mut h, wheel.center() + egui::vec2(30.0, 0.0));
    let light = h.state().settings().appearance.backdrop_stroke_color;
    assert!(light.luminance() > 0.0, "outward is light: {light:?}");

    let wheel = h.get_by_role_and_label(Role::Slider, wheel_label).rect();
    click_at(&mut h, wheel.center());
    let dark = h.state().settings().appearance.backdrop_stroke_color;
    assert_eq!(dark, Rgb(0, 0, 0), "inward is dark: {dark:?}");
    assert!(dark.luminance() < light.luminance());
    let tint_after = {
        let a = h.state().settings().appearance;
        (a.tint_hue, a.tint_strength)
    };
    assert_eq!(tint_after, tint_before, "the tint wheel is unchanged");

    click(&mut h, "Stroke colour");
    h.get_by_label("Stroke size").scroll_to_me();
    h.run();
    let row = h.get_by_label("Stroke size").rect();
    let mut chips = Vec::new();
    for label in ["1", "2", "3", "4"] {
        let chip = h
            .query_all_by_role_and_label(Role::Button, label)
            .find(|node| {
                let rect = node.rect();
                (rect.center().y - row.center().y).abs() < 24.0 && rect.left() >= row.right()
            })
            .unwrap_or_else(|| panic!("missing stroke segment {label}"));
        chips.push(chip.rect());
    }
    for pair in chips.windows(2) {
        assert!((pair[0].width() - pair[1].width()).abs() < 0.6);
    }
    let fourth = h
        .query_all_by_role_and_label(Role::Button, "4")
        .find(|node| {
            let rect = node.rect();
            (rect.center().y - row.center().y).abs() < 24.0 && rect.left() >= row.right()
        })
        .expect("stroke segment 4");
    fourth.click();
    h.run_steps(3);
    assert_eq!(h.state().settings().appearance.backdrop_stroke_size, 4);
}

#[test]
fn settings_rows_keep_fixed_popup_layout() {
    let mut h = reader(&[
        ("settings", "appearance"),
        ("panes", "2"),
        ("backdrop", "misty-pine"),
    ]);
    click(&mut h, "Stroke");
    let dim = first_rect(&h, "Dim colour");
    let strength = first_rect(&h, "Dim strength");
    let row_gap = strength.top() - dim.top();
    assert!((40.0..=50.0).contains(&row_gap), "fixed row gap {row_gap}");
    assert_dim_order(&h);
    assert!(color_well(&h, "Dim colour").is_some());
    assert!(color_well(&h, "Stroke colour").is_some());

    click_color_well(&mut h, "Stroke colour");
    assert_detached_popup(&h, "Stroke colour");
    assert!(
        (first_rect(&h, "Dim strength").top() - first_rect(&h, "Dim colour").top() - row_gap).abs()
            < 0.1
    );
}

#[test]
fn fixed_dim_colour_survives_save_and_reload() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = MareaderApp::kept(dir.path());
    app.set_option("workers", "0").ok();
    for (key, value) in [
        ("pdf", "sample:3"),
        ("backdrop", "misty-pine"),
        ("appearance_menu", "classic"),
    ] {
        app.set_option(key, value).unwrap();
    }
    let mut h = Harness::builder()
        .allow_missing_glyphs()
        .with_size(egui::vec2(1200.0, 800.0))
        .with_step_dt(1.0 / 60.0)
        .with_max_steps(400)
        .build_eframe(|_| app);
    h.run_steps(6);

    let fixed = Rgb(12, 120, 240);
    let mut appearance = h.state().settings().appearance;
    appearance.select_backdrop_dim_color(fixed);
    h.state_mut()
        .queue(Sent::Engine(Command::SetAppearance(appearance)));
    h.run_steps(3);
    show_appearance(&mut h);
    click(&mut h, "Backdrop");
    assert_dim_order(&h);

    click(&mut h, "Save current look");
    h.event(Event::Text("Fixed dim".into()));
    h.run_steps(1);
    h.key_press(Key::Enter);
    h.run_steps(5);
    let saved = h
        .state()
        .settings()
        .user_presets
        .iter()
        .find(|preset| preset.name == "Fixed dim")
        .expect("fixed colour look was saved");
    assert_eq!(saved.appearance.backdrop_dim_color, fixed);
    assert!(!saved.appearance.backdrop_dim_follow_theme);

    h.state_mut().flush();
    let back = MareaderApp::kept(dir.path());
    let settings = back.settings();
    assert_eq!(settings.appearance.backdrop_dim_color, fixed);
    assert!(!settings.appearance.backdrop_dim_follow_theme);
    assert!(settings.user_presets.iter().any(|preset| {
        preset.name == "Fixed dim"
            && preset.appearance.backdrop_dim_color == fixed
            && !preset.appearance.backdrop_dim_follow_theme
    }));
}
