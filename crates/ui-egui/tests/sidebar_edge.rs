//! Toggling the fixed-width sidebar from its edge.

use egui::{Event, Modifiers, PointerButton, Pos2, pos2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable as _;
use mareader_ui_egui::MareaderApp;
use mareader_ui_egui::sidebar::{Panel, WIDTH};

use super::shell::with;

type H = Harness<'static, MareaderApp>;

fn button(h: &mut H, at: Pos2, pressed: bool) {
    h.event(Event::PointerButton {
        pos: at,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    });
    h.step();
}

#[test]
fn clicking_the_edge_toggles_persistent_sidebar_state() {
    let mut h = with(&[]);
    let before = h.state().pane_rects()[0].1;
    h.hover_at(pos2(2.0, 400.0));
    h.run_steps(30);
    assert!(h.state().sidebar().is_open());
    assert!(!h.state().sidebar().is_docked());
    assert_eq!(h.state().pane_rects()[0].1, before);
    let edge = pos2(WIDTH - 3.0, 400.0);
    h.hover_at(edge);
    h.run_steps(45);
    assert_eq!(
        h.output().platform_output.cursor_icon,
        egui::CursorIcon::ResizeHorizontal
    );
    assert!(h.query_by_label("Keep sidebar open at edge").is_some());
    assert!(
        h.query_by_label("Click to keep sidebar open · drag to resize")
            .is_some()
    );
    button(&mut h, edge, true);
    button(&mut h, edge, false);
    h.run_steps(45);
    assert!(h.state().sidebar().is_open());
    assert!(h.state().sidebar().is_docked());
    assert!(h.state().pane_rects()[0].1.left() > before.left());
    h.hover_at(pos2(800.0, 400.0));
    h.run_steps(45);
    assert!(h.state().sidebar().is_open(), "it stays open after leaving");
    h.hover_at(edge);
    h.run_steps(45);
    assert_eq!(
        h.output().platform_output.cursor_icon,
        egui::CursorIcon::ResizeHorizontal
    );
    assert!(h.query_by_label("Close sidebar at edge").is_some());
    assert!(
        h.query_by_label("Click to close sidebar · drag to resize")
            .is_some()
    );
    button(&mut h, edge, true);
    button(&mut h, edge, false);
    h.run_steps(45);
    assert!(!h.state().sidebar().is_open());
    assert!(!h.state().sidebar().is_docked());
    assert_eq!(h.state().pane_rects()[0].1, before);
}

#[test]
fn dragging_the_edge_resizes_and_persists_the_sidebar_width() {
    let mut h = with(&[("sidebar", "outline")]);
    h.run_steps(30);
    let pane = h.state().pane_rects()[0].1;
    let start = pos2(WIDTH - 3.0, 400.0);
    let end = pos2(WIDTH - 60.0, 400.0);
    h.hover_at(start);
    h.run_steps(2);
    button(&mut h, start, true);
    h.hover_at(end);
    h.run_steps(4);
    button(&mut h, end, false);
    h.run_steps(10);
    assert!(h.state().sidebar().is_open());
    assert!(h.state().sidebar().is_docked());
    let width = h.state().settings().chrome.sidebar_width;
    assert!(
        (width - (WIDTH - 57.0)).abs() < 2.0,
        "drag persisted: {width}"
    );
    assert_eq!(h.state().sidebar().drawn_width(), width);
    assert!(
        (pane.left() - h.state().pane_rects()[0].1.left() - 57.0).abs() < 3.0,
        "the pane gave back the drag: {:?} then {:?}",
        pane,
        h.state().pane_rects()[0].1
    );
}

#[test]
fn space_width_expands_without_snapping_or_leaking_into_reader() {
    let mut h = with(&[
        ("route", "space"),
        ("space", "words"),
        ("sidebar", "outline"),
        ("set", "chrome.sidebar_width:300"),
    ]);
    h.run_steps(30);
    assert_eq!(h.state().sidebar().drawn_width(), 256.0);

    let start = pos2(253.0, 400.0);
    let end = pos2(350.0, 400.0);
    h.hover_at(start);
    h.run_steps(2);
    button(&mut h, start, true);
    h.hover_at(end);
    h.run_steps(4);
    button(&mut h, end, false);
    h.run_steps(10);

    let expanded = h
        .state()
        .settings()
        .chrome
        .space_sidebar_width
        .expect("Space drag persists its own width");
    assert!(expanded > 256.0, "the drag expanded Space: {expanded}");
    assert_eq!(h.state().settings().chrome.sidebar_width, 300.0);
    assert_eq!(h.state().sidebar().drawn_width(), expanded);

    let mut notes = with(&[
        ("route", "space"),
        ("space", "notes"),
        ("sidebar", "outline"),
        ("set", "chrome.sidebar_width:300"),
        ("set", "chrome.space_sidebar_width:350"),
    ]);
    notes.run_steps(30);
    assert_eq!(notes.state().sidebar().drawn_width(), 350.0);
    assert_eq!(notes.state().settings().chrome.sidebar_width, 300.0);

    let mut reader = with(&[
        ("route", "reader"),
        ("sidebar", "outline"),
        ("set", "chrome.sidebar_width:300"),
        ("set", "chrome.space_sidebar_width:350"),
    ]);
    reader.run_steps(30);
    assert_eq!(reader.state().sidebar().drawn_width(), 300.0);
    assert_eq!(
        reader.state().settings().chrome.space_sidebar_width,
        Some(350.0)
    );
}

#[test]
fn hovering_changes_the_edge_pixels_and_leaving_restores_them() -> Result<(), String> {
    let mut h = with(&[("sidebar", "outline")]);
    h.hover_at(pos2(100.0, 400.0));
    h.run_steps(30);
    let plain = h.render()?.get_pixel(285, 400).0;
    h.hover_at(pos2(285.0, 400.0));
    h.run_steps(4);
    let lit = h.render()?.get_pixel(285, 400).0;
    assert_ne!(plain, lit, "hover changes the edge surface");
    h.hover_at(pos2(100.0, 400.0));
    h.run_steps(4);
    let restored = h.render()?.get_pixel(285, 400).0;
    assert_eq!(plain, restored, "the highlight leaves with the pointer");
    Ok(())
}

#[test]
fn edge_tooltip_waits_then_tracks_the_pointer_in_both_modes() {
    for docked in [false, true] {
        let options = if docked {
            vec![("sidebar", "outline")]
        } else {
            vec![]
        };
        let mut h = with(&options);
        if !docked {
            h.hover_at(pos2(2.0, 400.0));
        }
        h.run_steps(30);
        let hint = if docked {
            "Click to close sidebar · drag to resize"
        } else {
            "Click to keep sidebar open · drag to resize"
        };
        h.hover_at(pos2(WIDTH - 3.0, 300.0));
        h.run_steps(5);
        assert!(h.query_by_label(hint).is_none());
        h.run_steps(45);
        let before = h.get_by_label(hint).rect();
        h.hover_at(pos2(WIDTH - 3.0, 450.0));
        h.run_steps(3);
        let after = h.get_by_label(hint).rect();
        assert!(
            (after.top() - before.top() - 150.0).abs() < 5.0,
            "tooltip should follow pointer: {before:?} to {after:?}"
        );
    }
}

#[test]
fn the_header_buttons_never_overlap_at_the_narrowest_width() {
    let mut h = with(&[
        ("pdf", "sample:5"),
        ("sidebar", "outline"),
        ("set", "chrome.sidebar_width:228"),
    ]);
    h.run_steps(30);
    assert!(h.state().sidebar().is_docked());
    let back = h.get_by_label("Back").rect();
    let forward = h.get_by_label("Forward").rect();
    let toggle = h.get_by_label("Collapse sidebar").rect();
    assert!(
        forward.left() >= back.right() - 0.5,
        "back then fwd: {back:?} {forward:?}"
    );
    assert!(
        toggle.left() >= forward.right() - 0.5,
        "fwd then toggle: {toggle:?}"
    );
    if let Some(details) = h.query_by_label("Book details") {
        let details = details.rect();
        assert!(
            toggle.right() <= details.left() + 0.5,
            "toggle then details: {toggle:?} {details:?}"
        );
    }

    h.get_by_label("Library").click();
    h.run_steps(3);
    assert_eq!(h.state().sidebar().panel(), Panel::Library);
}

#[test]
fn the_floating_rail_sits_on_screen_at_the_set_width() {
    let mut h = with(&[("pdf", "sample:5"), ("set", "chrome.sidebar_width:228")]);
    h.hover_at(pos2(2.0, 400.0));
    h.run_steps(30);
    assert!(h.state().sidebar().is_open());
    assert!(!h.state().sidebar().is_docked());
    let back = h.get_by_label("Back").rect();
    assert!(back.left() >= 0.0, "back stays on screen: {back:?}");
    let toggle = h.get_by_label("Keep sidebar open").rect();
    assert!(
        toggle.right() <= 228.5,
        "toggle inside the set width: {toggle:?}"
    );
}
