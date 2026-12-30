use egui::accesskit::Role;
use egui::{Event, Key, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use mareader_engine::command::Command;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::titlebar::APPEARANCE_POPOVER;
use mareader_ui_egui::ui_command::{Sent, UiCommand};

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
    let node = h.get_by_label(label);
    node.scroll_to_me();
    h.run();
    node.click();
    h.run_steps(3);
}

fn first_rect(h: &Harness<'static, MareaderApp>, label: &str) -> Rect {
    h.query_all_by_label(label)
        .first()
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

#[test]
fn classic_inline_dim_edit_releases_theme_and_survives_reload() {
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

    let mut appearance = h.state().settings().appearance;
    let surface = appearance.ui_tokens().surface;
    appearance.select_theme_backdrop_dim(surface);
    h.state_mut()
        .queue(Sent::Engine(Command::SetAppearance(appearance)));
    h.run_steps(3);
    show_appearance(&mut h);
    click(&mut h, "Backdrop");
    assert_dim_order(&h);
    let width = popover_rect(&h).width();
    click(&mut h, "Dim colour");
    assert!(h.query_by_label("Colour spectrum").is_some());
    assert_eq!(popover_rect(&h).width(), width);

    let lightness = h.get_by_role_and_label(Role::Slider, "Lightness");
    lightness.scroll_to_me();
    h.run();
    lightness.click();
    h.run_steps(5);
    let edited = h.state().settings().appearance;
    assert!(!edited.backdrop_dim_follow_theme);
    assert_ne!(edited.backdrop_dim_color, surface);

    click(&mut h, "Done");
    click(&mut h, "Save current look");
    h.event(Event::Text("Inline dim".into()));
    h.run_steps(1);
    h.key_press(Key::Enter);
    h.run_steps(5);
    let saved = h
        .state()
        .settings()
        .user_presets
        .iter()
        .find(|preset| preset.name == "Inline dim")
        .expect("inline colour look was saved");
    assert_eq!(
        saved.appearance.backdrop_dim_color,
        edited.backdrop_dim_color
    );
    assert!(!saved.appearance.backdrop_dim_follow_theme);

    h.state_mut().flush();
    let back = MareaderApp::kept(dir.path());
    let settings = back.settings();
    assert_eq!(
        settings.appearance.backdrop_dim_color,
        edited.backdrop_dim_color
    );
    assert!(!settings.appearance.backdrop_dim_follow_theme);
    assert!(settings.user_presets.iter().any(|preset| {
        preset.name == "Inline dim"
            && preset.appearance.backdrop_dim_color == edited.backdrop_dim_color
            && !preset.appearance.backdrop_dim_follow_theme
    }));
}

#[test]
fn dial_inline_panels_keep_width_order_and_stroke_segments() {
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

    click(&mut h, "Dim colour");
    let ring = h.get_by_label("Hue ring");
    ring.scroll_to_me();
    h.run();
    assert!(h.query_by_label("Colour spectrum").is_none());
    assert_eq!(popover_rect(&h).width(), width);
    let area = popover_rect(&h);
    let ring_rect = ring.rect();
    assert!(
        area.contains(ring_rect.center()),
        "hue ring stays in the deck"
    );

    let saturation = h.get_by_role_and_label(Role::Slider, "Saturation");
    saturation.scroll_to_me();
    h.run();
    let slider = saturation.rect();
    assert!(slider.left() >= area.left() - 1.0);
    assert!(
        slider.right() <= area.right() + 1.0,
        "slider stays in the deck"
    );
    click(&mut h, "Done");

    click(&mut h, "Stroke");
    click(&mut h, "Stroke colour");
    assert!(h.query_by_label("Hue ring").is_some());
    click(&mut h, "Done");
    let stroke_size = h.get_by_label("Stroke size");
    stroke_size.scroll_to_me();
    h.run();
    let row = stroke_size.rect();
    let mut chips = Vec::new();
    for label in ["1", "2", "3", "4"] {
        let chip = h
            .query_all_by_role_and_label(Role::Button, label)
            .into_iter()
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
        .into_iter()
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
fn settings_inline_panels_expand_below_fixed_rows_without_widening() {
    let mut h = reader(&[
        ("settings", "appearance"),
        ("panes", "2"),
        ("backdrop", "misty-pine"),
    ]);
    let dim = first_rect(&h, "Dim colour");
    let strength = first_rect(&h, "Dim strength");
    let row_gap = strength.top() - dim.top();
    assert!((40.0..=50.0).contains(&row_gap), "fixed row gap {row_gap}");
    click(&mut h, "Dim colour custom colour");
    let spectrum = h.get_by_label("Colour spectrum");
    spectrum.scroll_to_me();
    h.run();
    let spectrum_rect = spectrum.rect();
    assert!((spectrum_rect.width() - 280.0).abs() < 1.0);
    assert!(spectrum_rect.top() >= first_rect(&h, "Dim colour").bottom());
    assert!(first_rect(&h, "Dim strength").top() > spectrum_rect.bottom());
    let screen = h.ctx.content_rect();
    assert!(screen.contains(spectrum_rect.center()));
    click(&mut h, "Done");

    click(&mut h, "Stroke");
    click(&mut h, "Stroke colour custom colour");
    let spectrum = h.get_by_label("Colour spectrum");
    spectrum.scroll_to_me();
    h.run();
    let spectrum_rect = spectrum.rect();
    assert!(spectrum_rect.top() >= first_rect(&h, "Stroke colour").bottom());
    assert!(first_rect(&h, "Stroke size").top() > spectrum_rect.bottom());
    assert!(screen.contains(spectrum_rect.center()));
}
