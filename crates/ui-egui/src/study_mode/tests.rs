//! Unit tests for Study Mode cursor, deck clock/keys, and 3D flip cards.

use std::f32::consts::PI;

use egui::{Key, pos2, vec2};

use super::Cursor;
use super::deck::{Press, clock};
use super::flip_card::{Faces, Pose, TURN_HINT, band, settle, taught};

#[test]
fn a_cursor_stays_on_the_deck_and_shows_each_new_card_face_up() {
    let mut cursor = Cursor {
        turned: true,
        ..Cursor::default()
    };
    cursor.step(-1, 3);
    assert_eq!((cursor.at, cursor.turned), (0, false));
    cursor.step(5, 3);
    assert_eq!(cursor.at, 2);
    cursor.step(1, 0);
    assert_eq!(cursor.at, 0);
}

#[test]
fn a_shuffle_keeps_every_card_and_a_known_one_leaves() {
    let mut cursor = Cursor::default();
    cursor.fit(5);
    cursor.at = 3;
    cursor.shuffle(42);
    let mut sorted = cursor.order.clone();
    sorted.sort_unstable();
    assert_eq!(sorted, [0, 1, 2, 3, 4]);
    assert_eq!(cursor.at, 0);
    let first = cursor.card();
    cursor.drop_card(2);
    assert_eq!(cursor.order.len(), 4);
    assert!(cursor.order.iter().all(|&i| i < 4));
    if first != Some(2) {
        assert_eq!(cursor.card(), first.map(|c| if c > 2 { c - 1 } else { c }));
    }
}

#[test]
fn the_clock_rounds_up_to_whole_seconds() {
    assert_eq!(clock(0.0), "0:00");
    assert_eq!(clock(0.2), "0:01");
    assert_eq!(clock(72.0), "1:12");
    assert_eq!(clock(-4.0), "0:00");
    assert_eq!(clock(f64::NAN), "0:00");
}

#[test]
fn deck_keys_are_taken_once() {
    let mut input = egui::InputState::default();
    input.events.push(egui::Event::Key {
        key: Key::K,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: egui::Modifiers::NONE,
    });
    assert_eq!(Press::read(&mut input), Some(Press::Known));
    assert_eq!(Press::read(&mut input), None);
}

fn pose(angle: f32) -> Pose {
    Pose {
        center: pos2(100.0, 100.0),
        angle,
        tilt: 0.0,
        scale: 1.0,
        depth: 1200.0,
    }
}

#[test]
fn a_card_facing_the_reader_keeps_its_size() {
    assert_eq!(pose(0.0).place(vec2(50.0, -30.0)), pos2(150.0, 70.0));
}

#[test]
fn a_card_on_its_edge_has_no_width() {
    let edge = pose(PI / 2.0);
    let left = edge.place(vec2(-200.0, 0.0));
    let right = edge.place(vec2(200.0, 0.0));
    assert!((right.x - left.x).abs() < 0.01, "{left:?} {right:?}");
}

#[test]
fn a_turning_card_shrinks_its_far_edge() {
    let turned = pose(0.4);
    let far = turned.place(vec2(200.0, 100.0)).y - 100.0;
    let near = turned.place(vec2(-200.0, 100.0)).y - 100.0;
    assert!(far < near, "far {far} near {near}");
}

#[test]
fn a_swipe_steps_past_the_threshold_or_on_a_flick() {
    assert_eq!(settle(-150.0, 0.0, 400.0, 0, 3), 1);
    assert_eq!(settle(150.0, 0.0, 400.0, 1, 3), -1);
    assert_eq!(settle(-40.0, 0.0, 400.0, 0, 3), 0);
    assert_eq!(settle(-40.0, -900.0, 400.0, 0, 3), 1);
    assert_eq!(settle(-40.0, 900.0, 400.0, 0, 3), 0, "a flick back");
}

#[test]
fn a_swipe_never_wraps_past_either_end() {
    assert_eq!(settle(150.0, 0.0, 400.0, 0, 3), 0);
    assert_eq!(settle(-150.0, 0.0, 400.0, 2, 3), 0);
    assert_eq!(band(100.0, 0, 3), 25.0);
    assert_eq!(band(-100.0, 0, 3), -100.0);
    assert_eq!(band(-100.0, 2, 3), -25.0);
}

#[test]
fn the_back_is_heard_once_turned() {
    let faces = Faces {
        word: "gaunt".into(),
        meaning: "very thin".into(),
        class: "adjective".into(),
        ..Faces::default()
    };
    assert_eq!(faces.label(false), format!("gaunt, {TURN_HINT}"));
    assert_eq!(faces.label(true), "very thin · adjective");
}

#[test]
fn the_hint_stops_once_a_card_was_turned_or_moved() {
    let ctx = egui::Context::default();
    assert!(!taught(&ctx, false), "a new reader sees it");
    assert!(taught(&ctx, true));
    assert!(taught(&ctx, false), "and never again after");
}
