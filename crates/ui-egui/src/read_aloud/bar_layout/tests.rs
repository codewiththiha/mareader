use egui::{RawInput, pos2, vec2};
use mareader_settings::EdgeParking;

use super::*;
use crate::theme::Tokens;

fn motion(room: Rect) -> Motion {
    Motion {
        pane: Some(room),
        room,
        k: 0.0,
        f: 0.0,
        shown: 1.0,
        at: pos2(room.center().x, room.bottom() - 48.0),
        morph: 0.0,
        colours: Tokens::new(&Default::default()),
    }
}

fn stage(room: Rect, dict: Option<Rect>, parking: EdgeParking) -> Stage<'static> {
    Stage {
        reader: true,
        panes: &[],
        focused: None,
        content: room,
        shown: Some(true),
        title: "Book",
        book: None,
        tint: None,
        toasts: None,
        dict,
        parking,
    }
}

fn step_place(
    ctx: &Context,
    time: f64,
    bubble: Option<Rect>,
    shape: &mut Shape,
    stage: &Stage<'_>,
    m: &Motion,
) -> Placement {
    let mut out = None;
    let input = RawInput {
        time: Some(time),
        screen_rect: Some(m.room),
        ..RawInput::default()
    };
    let mut full = ctx.run_ui(input, |ui| {
        let ctx = ui.ctx();
        if let Some(rect) = bubble {
            crate::toast::keep_clear(ctx, rect);
        }
        out = Some(place_bar(
            ctx,
            shape,
            m,
            stage,
            &ReadAloudSettings::default(),
            (time, false),
        ));
    });
    full.textures_delta.clear();
    out.unwrap_or(Placement {
        rect: Rect::NOTHING,
        width: 0.0,
        span: (0.0, 0.0, 0.0),
        orb_k: 0.0,
        parked: false,
        tucked_rest: false,
    })
}

#[test]
fn bubble_overlap_tucks_below_even_with_player_priority() {
    let ctx = Context::default();
    let room = Rect::from_min_size(pos2(0.0, 40.0), vec2(900.0, 760.0));
    let m = motion(room);
    let mut shape = Shape {
        player_priority: true,
        ..Shape::default()
    };
    let st = stage(room, None, EdgeParking::Sliver);
    let home = step_place(&ctx, 1.0, None, &mut shape, &st, &m);
    let bubble = Rect::from_center_size(
        pos2(home.rect.center().x, home.rect.top() - 40.0),
        vec2(300.0, 140.0),
    );
    assert!(bubble.intersects(home.rect));
    let _ = step_place(&ctx, 2.0, Some(bubble), &mut shape, &st, &m);
    let tucked = step_place(&ctx, 2.5, Some(bubble), &mut shape, &st, &m);
    assert!(tucked.parked, "bubble must tuck the bar to the bottom edge");
    assert!(
        tucked.rect.top() > home.rect.top(),
        "bar must move downward, never above: {:?} vs {:?}",
        tucked.rect,
        home.rect
    );
    assert!(
        (room.bottom() - tucked.rect.top() - crate::park::PEEK).abs() < 1.0,
        "bar should peek from the bottom edge: {:?}",
        tucked.rect
    );
    // Once the bubble closes and passes expire, the bar returns home.
    let _ = step_place(&ctx, 3.0, None, &mut shape, &st, &m);
    let _ = step_place(&ctx, 3.1, None, &mut shape, &st, &m);
    let back = step_place(&ctx, 3.6, None, &mut shape, &st, &m);
    assert!(!back.parked, "bar should unpark after the bubble closes");
    assert!(
        (back.rect.top() - home.rect.top()).abs() < 1.0,
        "bar should return to home: {:?} vs {:?}",
        back.rect,
        home.rect
    );
}

#[test]
fn parking_off_drops_under_and_never_rises_above_home() {
    let ctx = Context::default();
    let room = Rect::from_min_size(pos2(0.0, 40.0), vec2(900.0, 760.0));
    let m = motion(room);
    let mut shape = Shape::default();
    let base = stage(room, None, EdgeParking::Off);
    let home = step_place(&ctx, 1.0, None, &mut shape, &base, &m);
    let dict = Rect::from_min_size(
        pos2(home.rect.left() - 20.0, home.rect.top() - 180.0),
        vec2(440.0, 210.0),
    );
    let with_dict = stage(room, Some(dict), EdgeParking::Off);
    let dropped = step_place(&ctx, 2.0, None, &mut shape, &with_dict, &m);
    assert!(
        dropped.rect.top() >= home.rect.top(),
        "bar must never rise above home: {:?} vs {:?}",
        dropped.rect,
        home.rect
    );
    assert!(
        dropped.rect.bottom() <= room.bottom(),
        "bar stays inside room: {:?}",
        dropped.rect
    );
    let tall_bubble = Rect::from_min_size(
        pos2(home.rect.left(), home.rect.top() - 200.0),
        vec2(360.0, 260.0),
    );
    let under = step_place(&ctx, 3.0, Some(tall_bubble), &mut shape, &base, &m);
    assert!(
        under.rect.top() >= home.rect.top(),
        "tall bubble must never push bar upward: {:?} vs {:?}",
        under.rect,
        home.rect
    );
}

#[test]
fn under_drop_is_strictly_non_negative() {
    let room = Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0));
    let bar = Rect::from_min_size(pos2(200.0, 500.0), vec2(320.0, 44.0));
    let high_foe = Rect::from_min_size(pos2(200.0, 300.0), vec2(300.0, 150.0));
    assert_eq!(under_drop(bar, high_foe, room), 0.0);
    let low_foe = Rect::from_min_size(pos2(200.0, 420.0), vec2(300.0, 100.0));
    let dy = under_drop(bar, low_foe, room);
    assert!(dy > 0.0);
    assert!(bar.bottom() + dy <= room.bottom() - 4.0 + 0.01);
}
