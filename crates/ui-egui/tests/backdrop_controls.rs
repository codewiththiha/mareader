use egui::accesskit::Role;
use egui::{Event, Key, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT as _, Queryable as _};
use mareader_appearance::Rgb;
use mareader_engine::command::Command;
use mareader_engine::settings::Tab;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::titlebar::APPEARANCE_POPOVER;
use mareader_ui_egui::ui_command::{Sent, UiCommand};
use mareader_ui_egui::z_order::{self, Tier};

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

fn open_settings(h: &mut Harness<'static, MareaderApp>, tab: Tab) {
    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(tab)));
    h.run_steps(6);
}

fn appearance_open(h: &Harness<'static, MareaderApp>) -> bool {
    egui::Popup::is_id_open(&h.ctx, egui::Id::unique(APPEARANCE_POPOVER))
}

fn press(h: &mut Harness<'static, MareaderApp>, key: Key) {
    h.key_press(key);
    h.run_steps(4);
}

fn click_segment(h: &mut Harness<'static, MareaderApp>, label: &str) {
    h.get_by_role_and_label(Role::Button, label)
        .click_accesskit();
    h.run_steps(3);
}

fn assert_stroke_slider(h: &mut Harness<'static, MareaderApp>) {
    h.get_by_label("Stroke size").scroll_to_me();
    h.run_steps(2);
    let rect = {
        let slider = h.get_by_role_and_label(Role::Slider, "Stroke size");
        let node = slider.accesskit_node();
        assert_eq!(node.min_numeric_value(), Some(1.0));
        assert_eq!(node.max_numeric_value(), Some(16.0));
        assert_eq!(node.numeric_value(), Some(6.0));
        slider.rect()
    };
    for label in ["1", "2", "3", "4", "5", "6", "7", "8"] {
        let chip = h
            .query_all_by_role_and_label(Role::Button, label)
            .any(|node| (node.rect().center().y - rect.center().y).abs() < 40.0);
        assert!(!chip, "stroke size chip {label} remains beside the slider");
    }
    {
        let slider = h.get_by_role_and_label(Role::Slider, "Stroke size");
        slider.set_value_accesskit(16.0);
    }
    h.run_steps(2);
    assert_eq!(h.state().settings().appearance.backdrop_stroke_size, 16);
    {
        let slider = h.get_by_role_and_label(Role::Slider, "Stroke size");
        slider.set_value_accesskit(1.0);
    }
    h.run_steps(2);
    assert_eq!(h.state().settings().appearance.backdrop_stroke_size, 1);
    {
        let slider = h.get_by_role_and_label(Role::Slider, "Stroke size");
        slider.set_value_accesskit(6.0);
    }
    h.run_steps(2);
    {
        let slider = h.get_by_role_and_label(Role::Slider, "Stroke size");
        slider.focus();
    }
    h.run();
    h.key_press(Key::ArrowRight);
    h.run_steps(2);
    assert_eq!(
        h.state().settings().appearance.backdrop_stroke_size,
        7,
        "the slider increments the saved stroke size"
    );
    h.key_press(Key::ArrowLeft);
    h.run_steps(2);
    assert_eq!(
        h.state().settings().appearance.backdrop_stroke_size,
        6,
        "the slider decrements the saved stroke size"
    );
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
    h.run_steps(20);
}

/// Delivers press and release to one frame, the ordering that exposed the
/// Appearance-menu flicker. The hover is allowed to settle first.
fn click_same_frame(h: &mut Harness<'static, MareaderApp>, at: egui::Pos2) {
    let button = |pressed| Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.hover_at(at);
    h.run_steps(1);
    h.event(button(true));
    h.event(button(false));
    h.run_steps(1);
}

fn paste_hex(h: &mut Harness<'static, MareaderApp>, value: &str) {
    assert!(
        mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
        "the chooser is open before editing HEX"
    );
    h.get_by_role_and_label(Role::TextInput, "HEX").click();
    h.run_steps(2);
    assert!(
        mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
        "clicking HEX keeps the chooser open (Appearance open: {})",
        egui::Popup::is_id_open(&h.ctx, egui::Id::unique(APPEARANCE_POPOVER))
    );
    assert!(h.ctx.text_edit_focused(), "the HEX field takes focus");
    h.event(Event::Paste(value.to_owned()));
    h.run_steps(4);
    assert_eq!(
        h.get_by_role_and_label(Role::TextInput, "HEX")
            .accesskit_node()
            .value()
            .as_deref(),
        Some(value),
        "the paste reaches the HEX text buffer"
    );
}

fn assert_detached_popup(h: &Harness<'static, MareaderApp>, label: &str) {
    let popup = mareader_ui_egui::shared::feedback::custom_color_popup_rect(&h.ctx)
        .unwrap_or_else(|| panic!("the detached egui popup did not open for {label}"));
    assert!(
        (210.0..=220.0).contains(&popup.width()),
        "the compact popup for {label} has the wrong width: {popup:?}"
    );
    assert!(
        (195.0..=215.0).contains(&popup.height()),
        "the compact popup for {label} has the wrong height: {popup:?}"
    );
    let trigger = color_well(h, label).unwrap_or_else(|| panic!("missing trigger for {label}"));
    assert!(
        !popup.intersects(trigger),
        "the popup for {label} covers its trigger: {popup:?} vs {trigger:?}"
    );
    let screen = h.ctx.content_rect();
    assert!(
        screen.contains(popup.left_top()) && screen.contains(popup.right_bottom()),
        "the popup for {label} is clipped by the window: {popup:?} vs {screen:?}"
    );
    assert!(
        h.query_by_role_and_label(Role::Menu, label).is_some(),
        "the detached popup for {label} has no accessible popup name"
    );
    // egui's hue strip lacks Slider metadata; scope Hue to this popup.
    assert!(
        h.query_all_by_label("Hue")
            .any(|node| popup.contains(node.rect().center())),
        "the detached popup for {label} has no Hue control"
    );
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
    click_color_well(&mut h, "Stroke colour");
    assert!(egui::Popup::is_id_open(
        &h.ctx,
        egui::Id::unique(APPEARANCE_POPOVER)
    ));
    assert_eq!(popover_rect(&h).width(), width);
    assert_detached_popup(&h, "Stroke colour");
    let layers: Vec<_> = h.ctx.memory(|memory| memory.layer_ids().collect());
    let nested = layers
        .into_iter()
        .find(|layer| z_order::tier_of(&h.ctx, *layer) == Some(Tier::NestedPopover))
        .expect("the colour chooser has a nested tier");
    let appearance = z_order::layer(Tier::Popover, egui::Id::unique(APPEARANCE_POPOVER));
    assert!(
        z_order::is_above(&h.ctx, nested, appearance),
        "the chooser stays above Appearance without changing parent order"
    );
}

#[test]
fn dial_rows_use_detached_popup_without_changing_tint() {
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("panes", "2"),
        ("pinned", "true"),
        ("appearance_menu", "dial_deck"),
        ("backdrop", "misty-pine"),
        ("backdrop_stroke_size", "6"),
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

    assert!(color_well(&h, "Stroke colour").is_some());
    click_color_well(&mut h, "Stroke colour");
    assert!(appearance_open(&h));
    assert_eq!(popover_rect(&h).width(), width);
    assert_detached_popup(&h, "Stroke colour");
    assert!(
        h.query_by_label("Stroke colour hue and dark/light")
            .is_none()
    );
    assert!(
        h.query_by_role_and_label(Role::Slider, "Stroke colour hue and dark/light")
            .is_none()
    );
    let tint_after = {
        let a = h.state().settings().appearance;
        (a.tint_hue, a.tint_strength)
    };
    assert_eq!(tint_after, tint_before, "the tint wheel is unchanged");

    press(&mut h, Key::Escape);
    assert!(!mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx));
    assert!(
        appearance_open(&h),
        "the first Escape leaves Appearance open"
    );

    assert_stroke_slider(&mut h);
}

#[test]
fn classic_saved_stroke_six_has_a_slider() {
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("backdrop", "misty-pine"),
        ("backdrop_readability", "stroke"),
        ("backdrop_stroke_size", "6"),
        ("appearance_menu", "classic"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Backdrop");
    click(&mut h, "Stroke");
    assert_stroke_slider(&mut h);
}

#[test]
fn dial_saved_stroke_six_has_a_slider() {
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("pinned", "true"),
        ("backdrop", "misty-pine"),
        ("backdrop_readability", "stroke"),
        ("backdrop_stroke_size", "6"),
        ("appearance_menu", "dial_deck"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Page");
    click(&mut h, "Stroke");
    assert_stroke_slider(&mut h);
}

#[test]
fn settings_saved_stroke_six_has_a_slider() {
    let mut h = reader(&[
        ("settings", "appearance"),
        ("pdf", "sample:3"),
        ("backdrop", "misty-pine"),
        ("backdrop_readability", "stroke"),
        ("backdrop_stroke_size", "6"),
    ]);
    assert_stroke_slider(&mut h);
}

#[test]
fn nested_colour_popup_keys_and_parent_cleanup_are_hierarchical() {
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("pinned", "true"),
        ("appearance_menu", "dial_deck"),
        ("backdrop", "misty-pine"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Page");
    click(&mut h, "Stroke");
    click_color_well(&mut h, "Stroke colour");
    assert!(appearance_open(&h));

    press(&mut h, Key::Escape);
    assert!(!mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx));
    assert!(appearance_open(&h));

    click_color_well(&mut h, "Stroke colour");
    press(&mut h, Key::Enter);
    assert!(!mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx));
    assert!(appearance_open(&h), "Enter closes only the nested popup");

    click_color_well(&mut h, "Stroke colour");
    egui::Popup::close_id(&h.ctx, egui::Id::unique(APPEARANCE_POPOVER));
    h.run_steps(4);
    assert!(!appearance_open(&h));
    assert!(!mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx));
    show_appearance(&mut h);
    assert!(appearance_open(&h));
    assert!(
        !mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
        "reopening Appearance does not reopen its colour popup"
    );

    click_color_well(&mut h, "Stroke colour");
    press(&mut h, Key::Escape);
    assert!(appearance_open(&h));
    press(&mut h, Key::Escape);
    assert!(
        !appearance_open(&h),
        "a subsequent Escape closes Appearance"
    );
}

#[test]
fn appearance_colour_trigger_closes_without_reopening() {
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("backdrop", "misty-pine"),
        ("appearance_menu", "classic"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Backdrop");
    click(&mut h, "Stroke");
    h.get_by_role_and_label(Role::ColorWell, "Stroke colour")
        .scroll_to_me();
    h.run();
    let well = color_well(&h, "Stroke colour").expect("colour trigger");
    click_same_frame(&mut h, well.center());
    h.run_steps(20);
    assert!(mareader_ui_egui::shared::feedback::custom_color_popup_open(
        &h.ctx
    ));
    let well = color_well(&h, "Stroke colour").expect("colour trigger");
    click_same_frame(&mut h, well.center());
    assert!(
        !mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
        "the trigger closes its colour popup"
    );
    assert!(appearance_open(&h), "the parent Appearance stays open");
    for _ in 0..3 {
        h.run_steps(1);
        assert!(
            !mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
            "the colour popup does not reopen on a later frame"
        );
        assert!(appearance_open(&h), "the parent stays open while settling");
    }
}

#[test]
fn appearance_colour_outside_click_closes_only_colour_popup() {
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("backdrop", "misty-pine"),
        ("appearance_menu", "classic"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Backdrop");
    click(&mut h, "Stroke");
    click_color_well(&mut h, "Stroke colour");
    assert!(mareader_ui_egui::shared::feedback::custom_color_popup_open(
        &h.ctx
    ));
    let outside = first_rect(&h, "Readability");
    let popup = mareader_ui_egui::shared::feedback::custom_color_popup_rect(&h.ctx)
        .expect("the colour popup is visible");
    assert!(
        !popup.contains(outside.center()),
        "the outside-click target must not be covered by the colour popup"
    );
    click_same_frame(&mut h, outside.center());
    assert!(
        !mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
        "an outside click dismisses the colour popup"
    );
    assert!(appearance_open(&h), "the parent Appearance stays open");
    for _ in 0..3 {
        h.run_steps(1);
        assert!(
            !mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
            "the colour popup does not reopen on a later frame"
        );
        assert!(appearance_open(&h), "the parent stays open while settling");
    }
}

#[test]
fn compact_colour_picker_pastes_hex_live_in_appearance() {
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("backdrop", "misty-pine"),
        ("appearance_menu", "classic"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Backdrop");
    click(&mut h, "Stroke");
    click_color_well(&mut h, "Stroke colour");
    paste_hex(&mut h, "#12ab34");
    assert_eq!(
        h.state().settings().appearance.backdrop_stroke_color,
        Rgb(0x12, 0xab, 0x34),
        "a pasted HEX value updates the backdrop tint immediately"
    );
    assert!(appearance_open(&h), "pasting does not close Appearance");
    assert!(
        mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
        "pasting does not dismiss the chooser"
    );
}

#[test]
fn compact_colour_picker_pastes_hex_live_in_settings() {
    let mut h = reader(&[
        ("settings", "appearance"),
        ("pdf", "sample:3"),
        ("backdrop", "misty-pine"),
    ]);
    click(&mut h, "Stroke");
    click_color_well(&mut h, "Stroke colour");
    paste_hex(&mut h, "#12ab34");
    assert_eq!(
        h.state().settings().appearance.backdrop_stroke_color,
        Rgb(0x12, 0xab, 0x34),
        "Settings applies the pasted HEX value live"
    );
    assert!(h.state().settings_window().is_open());
    assert!(
        mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
        "Settings keeps its chooser open while editing HEX"
    );
}

#[test]
fn hex_text_is_centred_in_its_input() {
    let mut h = reader(&[
        ("settings", "appearance"),
        ("pdf", "sample:3"),
        ("backdrop", "misty-pine"),
    ]);
    click(&mut h, "Stroke");
    click_color_well(&mut h, "Stroke colour");
    paste_hex(&mut h, "#12ab34");

    let field = h.get_by_role_and_label(Role::TextInput, "HEX").rect();
    assert!(
        (field.height() - 26.0).abs() < 0.1,
        "the editor should fill the 26-point input: {field:?}"
    );
    let output = h.output();
    let mut shapes: Vec<&egui::Shape> =
        output.shapes.iter().map(|clipped| &clipped.shape).collect();
    let mut centres = Vec::new();
    while let Some(shape) = shapes.pop() {
        match shape {
            egui::Shape::Vec(children) => shapes.extend(children.iter()),
            egui::Shape::Text(text) if text.galley.job.text == "#12ab34" => {
                centres.push(text.pos.y + text.galley.rect.height() * 0.5);
            }
            _ => {}
        }
    }
    assert_eq!(centres.len(), 1, "expected one painted HEX value");
    assert!(
        (centres[0] - field.center().y).abs() <= 1.0,
        "HEX text is not vertically centred: text {}, field {:?}",
        centres[0],
        field
    );
}

#[test]
fn compact_copy_copies_without_closing_and_marks_briefly() {
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("backdrop", "misty-pine"),
        ("appearance_menu", "classic"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Backdrop");
    click(&mut h, "Stroke");
    click_color_well(&mut h, "Stroke colour");
    paste_hex(&mut h, "#12ab34");

    let copy = h.get_by_role_and_label(Role::Button, "Copy HEX");
    let rect = copy.rect();
    let at = rect.center();
    let button = |pressed| egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    h.hover_at(at);
    h.run_steps(1);
    h.event(button(true));
    h.run_steps(1);
    h.event(button(false));
    // CopyText is a one-frame output command; inspect it before the next
    // frame replaces the harness's output snapshot.
    h.step();
    assert!(
        mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
        "copying leaves the chooser open"
    );
    assert!(appearance_open(&h), "copying leaves Appearance open");
    let copied = h.output().platform_output.commands.iter().find_map(|cmd| {
        if let egui::OutputCommand::CopyText(text) = cmd {
            Some(text.clone())
        } else {
            None
        }
    });
    assert_eq!(copied, Some("#12AB34".to_owned()));

    // The copy button paints its own checkmark; the accessible tooltip remains
    // the stable name so a keyboard user does not lose the target.
    assert_eq!(
        h.get_by_role_and_label(Role::Button, "Copy HEX").rect(),
        rect
    );
    assert!(
        mareader_ui_egui::shared::feedback::custom_color_copy_mark_visible(&h.ctx),
        "the checkmark is visible immediately after copying"
    );
    h.run_steps(80);
    assert!(
        !mareader_ui_egui::shared::feedback::custom_color_copy_mark_visible(&h.ctx),
        "the checkmark clears after about 1.2 seconds"
    );
    assert!(
        mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
        "the delayed checkmark does not dismiss the chooser"
    );
}

#[test]
fn compact_close_button_preserves_both_hosts() {
    {
        let mut h = reader(&[
            ("pdf", "sample:3"),
            ("backdrop", "misty-pine"),
            ("appearance_menu", "classic"),
        ]);
        show_appearance(&mut h);
        click(&mut h, "Backdrop");
        click(&mut h, "Stroke");
        click_color_well(&mut h, "Stroke colour");
        h.get_by_role_and_label(Role::Button, "Close colour picker")
            .click();
        h.run_steps(20);
        assert!(!mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx));
        assert!(
            appearance_open(&h),
            "the close button leaves Appearance open"
        );
        for _ in 0..3 {
            h.run_steps(1);
            assert!(!mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx));
        }
    }
    {
        let mut h = reader(&[
            ("settings", "appearance"),
            ("pdf", "sample:3"),
            ("backdrop", "misty-pine"),
        ]);
        click(&mut h, "Stroke");
        click_color_well(&mut h, "Stroke colour");
        h.get_by_role_and_label(Role::Button, "Close colour picker")
            .click();
        h.run_steps(20);
        assert!(!mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx));
        assert!(h.state().settings_window().is_open());
    }
}

#[test]
fn dim_colour_uses_compact_picker_in_both_hosts() {
    {
        let mut h = reader(&[
            ("pdf", "sample:3"),
            ("backdrop", "misty-pine"),
            ("appearance_menu", "classic"),
        ]);
        show_appearance(&mut h);
        click(&mut h, "Backdrop");
        click_color_well(&mut h, "Dim colour");
        assert_detached_popup(&h, "Dim colour");
        paste_hex(&mut h, "#12ab34");
        assert_eq!(
            h.state()
                .settings()
                .appearance
                .resolved_backdrop_dim_color(),
            Rgb(0x12, 0xab, 0x34)
        );
        assert!(appearance_open(&h));
    }
    {
        let mut h = reader(&[
            ("settings", "appearance"),
            ("pdf", "sample:3"),
            ("backdrop", "misty-pine"),
        ]);
        click_color_well(&mut h, "Dim colour");
        assert_detached_popup(&h, "Dim colour");
        paste_hex(&mut h, "#12ab34");
        assert_eq!(
            h.state()
                .settings()
                .appearance
                .resolved_backdrop_dim_color(),
            Rgb(0x12, 0xab, 0x34)
        );
        assert!(h.state().settings_window().is_open());
    }
}

#[test]
fn remaining_settings_colour_controls_use_compact_picker() {
    {
        let mut h = reader(&[("pdf", "sample:3")]);
        open_settings(&mut h, Tab::Highlights);
        click_color_well(&mut h, "Highlight");
        assert_detached_popup(&h, "Highlight");
        paste_hex(&mut h, "#12ab34");
        assert_eq!(
            h.state().settings().study.highlights.full,
            Rgb(0x12, 0xab, 0x34)
        );
        assert!(h.state().settings_window().is_open());
        open_settings(&mut h, Tab::Panes);
        assert!(!mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx));
        assert!(h.state().settings_window().is_open());
    }
    {
        let mut h = reader(&[("pdf", "sample:3"), ("panes", "2")]);
        open_settings(&mut h, Tab::Panes);
        click_color_well(&mut h, "Outline colour");
        assert_detached_popup(&h, "Outline colour");
        paste_hex(&mut h, "#12ab34");
        assert_eq!(
            h.state().settings().workspace.look.outline_custom,
            Rgb(0x12, 0xab, 0x34)
        );
        assert_eq!(
            h.state().settings().workspace.look.outline_color,
            mareader_settings::Swatch::Custom
        );
        assert!(h.state().settings_window().is_open());
        press(&mut h, Key::Escape);
        assert!(!mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx));
        assert!(h.state().settings_window().is_open());
        press(&mut h, Key::Escape);
        assert!(!h.state().settings_window().is_open());
    }
}

#[test]
fn settings_nested_popup_keys_and_reopen_are_hierarchical() {
    let mut h = reader(&[
        ("settings", "appearance"),
        ("pdf", "sample:3"),
        ("backdrop", "misty-pine"),
    ]);
    click(&mut h, "Stroke");
    click_color_well(&mut h, "Stroke colour");
    assert!(h.state().settings_window().is_open());

    press(&mut h, Key::Enter);
    assert!(!mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx));
    assert!(h.state().settings_window().is_open());

    click_color_well(&mut h, "Stroke colour");
    press(&mut h, Key::Escape);
    assert!(!mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx));
    assert!(h.state().settings_window().is_open());
    press(&mut h, Key::Escape);
    assert!(!h.state().settings_window().is_open());

    h.state_mut()
        .queue(Sent::Engine(Command::OpenSettings(Tab::Appearance)));
    h.run_steps(4);
    assert!(h.state().settings_window().is_open());
    assert!(
        !mareader_ui_egui::shared::feedback::custom_color_popup_open(&h.ctx),
        "reopening Settings does not reopen its colour popup"
    );
}

#[test]
fn dial_format_segments_edit_the_settings_fields() {
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("pinned", "true"),
        ("appearance_menu", "dial_deck"),
        ("backdrop", "misty-pine"),
        ("blend", "true"),
        ("pdf_mode", "mode2"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Page");
    assert!(
        h.query_by_role_and_label(Role::Button, "PDF Cut out")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "PDF Solid")
            .is_some()
    );
    click_segment(&mut h, "PDF Cut out");
    assert!(h.state().settings().appearance.cut_pdf_images);
    click_segment(&mut h, "PDF Solid");
    assert!(!h.state().settings().appearance.cut_pdf_images);
}

#[test]
fn classic_format_segments_edit_the_settings_fields() {
    let mut h = reader(&[
        ("pdf", "sample:3"),
        ("pinned", "true"),
        ("appearance_menu", "classic"),
        ("backdrop", "misty-pine"),
        ("blend", "true"),
        ("pdf_mode", "mode2"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Backdrop");
    assert_eq!(
        h.query_all_by_role_and_label(Role::Button, "PDF Cut out")
            .count(),
        1
    );
    assert_eq!(
        h.query_all_by_role_and_label(Role::Button, "PDF Solid")
            .count(),
        1
    );
    click_segment(&mut h, "PDF Cut out");
    assert!(h.state().settings().appearance.cut_pdf_images);
    click_segment(&mut h, "PDF Solid");
    assert!(!h.state().settings().appearance.cut_pdf_images);
}

#[test]
fn dial_epub_format_segments_edit_the_settings_field() {
    let mut h = reader(&[
        ("epub", "sample:3"),
        ("pinned", "true"),
        ("appearance_menu", "dial_deck"),
        ("backdrop", "misty-pine"),
        ("blend", "true"),
        ("pdf_mode", "mode2"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Page");
    assert!(
        h.query_by_role_and_label(Role::Button, "EPUB Cut out")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "EPUB Solid")
            .is_some()
    );
    click_segment(&mut h, "EPUB Solid");
    assert!(!h.state().settings().appearance.knock_pictures);
    click_segment(&mut h, "EPUB Cut out");
    assert!(h.state().settings().appearance.knock_pictures);
}

#[test]
fn dial_comic_format_segments_edit_the_settings_field() {
    let mut h = reader(&[
        ("cbz", "sample:3"),
        ("pinned", "true"),
        ("appearance_menu", "dial_deck"),
        ("backdrop", "misty-pine"),
        ("blend", "true"),
        ("pdf_mode", "mode2"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Page");
    assert!(
        h.query_by_role_and_label(Role::Button, "Comic Cut out")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "Comic Solid")
            .is_some()
    );
    click_segment(&mut h, "Comic Solid");
    assert!(!h.state().settings().appearance.knock_comics);
    click_segment(&mut h, "Comic Cut out");
    assert!(h.state().settings().appearance.knock_comics);
}

#[test]
fn classic_epub_format_segments_edit_the_settings_field() {
    let mut h = reader(&[
        ("epub", "sample:3"),
        ("pinned", "true"),
        ("appearance_menu", "classic"),
        ("backdrop", "misty-pine"),
        ("blend", "true"),
        ("pdf_mode", "mode2"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Backdrop");
    assert!(
        h.query_by_role_and_label(Role::Button, "EPUB Cut out")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "EPUB Solid")
            .is_some()
    );
    click_segment(&mut h, "EPUB Solid");
    assert!(!h.state().settings().appearance.knock_pictures);
    click_segment(&mut h, "EPUB Cut out");
    assert!(h.state().settings().appearance.knock_pictures);
}

#[test]
fn classic_comic_format_segments_edit_the_settings_field() {
    let mut h = reader(&[
        ("cbz", "sample:3"),
        ("pinned", "true"),
        ("appearance_menu", "classic"),
        ("backdrop", "misty-pine"),
        ("blend", "true"),
        ("pdf_mode", "mode2"),
    ]);
    show_appearance(&mut h);
    click(&mut h, "Backdrop");
    assert!(
        h.query_by_role_and_label(Role::Button, "Comic Cut out")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "Comic Solid")
            .is_some()
    );
    click_segment(&mut h, "Comic Solid");
    assert!(!h.state().settings().appearance.knock_comics);
    click_segment(&mut h, "Comic Cut out");
    assert!(h.state().settings().appearance.knock_comics);
}

#[test]
fn settings_pdf_format_segments_edit_the_settings_field() {
    let mut h = reader(&[
        ("settings", "appearance"),
        ("pdf", "sample:3"),
        ("blend", "true"),
        ("pdf_mode", "mode2"),
    ]);
    assert!(
        h.query_by_role_and_label(Role::Button, "PDF Cut out")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "PDF Solid")
            .is_some()
    );
    click_segment(&mut h, "PDF Cut out");
    assert!(h.state().settings().appearance.cut_pdf_images);
    click_segment(&mut h, "PDF Solid");
    assert!(!h.state().settings().appearance.cut_pdf_images);
}

#[test]
fn settings_epub_format_segments_edit_the_settings_field() {
    let mut h = reader(&[
        ("settings", "appearance"),
        ("epub", "sample:3"),
        ("blend", "true"),
        ("pdf_mode", "mode2"),
    ]);
    assert!(
        h.query_by_role_and_label(Role::Button, "EPUB Cut out")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "EPUB Solid")
            .is_some()
    );
    click_segment(&mut h, "EPUB Solid");
    assert!(!h.state().settings().appearance.knock_pictures);
    click_segment(&mut h, "EPUB Cut out");
    assert!(h.state().settings().appearance.knock_pictures);
}

#[test]
fn settings_comic_format_segments_edit_the_settings_field() {
    let mut h = reader(&[
        ("settings", "appearance"),
        ("cbz", "sample:3"),
        ("blend", "true"),
        ("pdf_mode", "mode2"),
    ]);
    assert!(
        h.query_by_role_and_label(Role::Button, "Comic Cut out")
            .is_some()
    );
    assert!(
        h.query_by_role_and_label(Role::Button, "Comic Solid")
            .is_some()
    );
    click_segment(&mut h, "Comic Solid");
    assert!(!h.state().settings().appearance.knock_comics);
    click_segment(&mut h, "Comic Cut out");
    assert!(h.state().settings().appearance.knock_comics);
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
fn shot_theme_option_preserves_backdrop_and_treatment() {
    let mut h = reader(&[
        ("backdrop", "lake-sunrise"),
        ("backdrop_readability", "stroke"),
        ("backdrop_stroke_color", "#ff3b30"),
        ("backdrop_stroke_size", "6"),
    ]);
    h.state_mut().set_option("theme", "dark").unwrap();
    h.run_steps(3);

    let look = h.state().settings().appearance;
    assert_eq!(look.base, mareader_appearance::BaseMode::Dark);
    assert_eq!(
        look.backdrop,
        mareader_appearance::BackdropChoice::Builtin(1)
    );
    assert_eq!(
        look.backdrop_readability,
        mareader_appearance::BackdropReadability::Stroke
    );
    assert_eq!(look.backdrop_stroke_color, Rgb(255, 59, 48));
    assert_eq!(look.backdrop_stroke_size, 6);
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
