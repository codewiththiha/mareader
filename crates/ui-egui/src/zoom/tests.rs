use egui::Vec2;

use super::*;

const LETTER: PageSize = PageSize {
    width: 612.0,
    height: 792.0,
};

#[test]
fn steps_climb_to_the_next_preset_and_stop_at_the_ends() {
    assert_eq!(next(1.0, Step::In), Some(1.25));
    assert_eq!(next(1.0, Step::Out), Some(0.9));
    assert_eq!(next(1.2, Step::In), Some(1.25));
    assert_eq!(next(1.2, Step::Out), Some(1.0));
    assert_eq!(next(MAX, Step::In), None);
    assert_eq!(next(MIN, Step::Out), None);
    assert_eq!(next(1.249, Step::In), Some(1.5));
}

#[test]
fn chained_steps_walk_the_whole_ladder() {
    let mut zoom = MIN;
    let mut seen = vec![zoom];
    while let Some(z) = next(zoom, Step::In) {
        zoom = z;
        seen.push(z);
    }
    assert_eq!(seen, PRESETS);
}

#[test]
fn fit_page_takes_the_tighter_side() {
    let room = Vec2::new(612.0, 2000.0);
    assert!((fit(Fit::Width, room, LETTER) - 1.0).abs() < 1e-6);
    assert!((fit(Fit::Page, room, LETTER) - 1.0).abs() < 1e-6);
    let short = Vec2::new(612.0, 396.0);
    assert!((fit(Fit::Page, short, LETTER) - 0.5).abs() < 1e-6);
}

#[test]
fn fits_clamp_and_garbage_does_not_leak() {
    assert_eq!(fit(Fit::Width, Vec2::new(10.0, 10.0), LETTER), MIN);
    assert_eq!(fit(Fit::Width, Vec2::new(1e6, 10.0), LETTER), MAX);
    assert_eq!(clamp(f32::NAN), MIN);
    let state = ZoomState {
        zoom: 1.25,
        fit: None,
    };
    assert_eq!(state.percent(), "125%");
    assert!(
        !ZoomState {
            zoom: MAX,
            fit: None
        }
        .can_step(Step::In)
    );
}

#[test]
fn steps_glide_and_leave_the_fit() {
    let mut z = PaneZoom::default();
    z.command(ZoomCommand::Step(Step::In), Some(1.0), 0, 10.0);
    assert_eq!(
        z.state(),
        ZoomState {
            zoom: 1.25,
            fit: None
        }
    );
    let (mid, gliding) = z.advance(10.0 + GLIDE / 2.0);
    assert!(gliding && (mid - 1.125).abs() < 1e-3, "{mid}");
    assert_eq!(z.advance(10.0 + GLIDE), (1.25, false));
    assert_eq!(z.sharpen(10.0), None);
    assert_eq!(z.sharp(), 1.25);
    z.command(ZoomCommand::Fit(Fit::Page), Some(1.25), 4, 11.0);
    assert_eq!((z.fit, z.fit_page), (Some(Fit::Page), 4));
}

#[test]
fn a_pinch_stretches_until_it_settles() {
    let mut z = PaneZoom::default();
    z.pinch(1.1, Vec2::new(10.0, 10.0), 3.0);
    assert!((z.target - 1.1).abs() < 1e-6);
    assert_eq!(z.fit, None);
    assert!(z.sharpen(3.05).is_some());
    assert_eq!(z.sharp(), 1.0);
    assert_eq!(z.sharpen(3.0 + SETTLE), None);
    assert!((z.sharp() - 1.1).abs() < 1e-6);
    z.pinch(100.0, Vec2::ZERO, 4.0);
    assert_eq!(z.target, MAX);
}

#[test]
fn a_fit_follows_the_room() {
    let mut z = PaneZoom::default();
    z.refit(Some(LETTER), Vec2::new(612.0, 900.0), false, true, 0.0);
    assert!((z.state().zoom - 1.0).abs() < 1e-6);
    z.refit(Some(LETTER), Vec2::new(1224.0, 900.0), true, true, 1.0);
    assert!((z.state().zoom - 2.0).abs() < 1e-6);
    assert!(z.sharpen(1.0).is_some());
}

fn near(z: &PaneZoom, want: f32) -> bool {
    (z.state().zoom - want).abs() < 1e-4
}

fn set_at_90(room: Vec2) -> PaneZoom {
    let mut z = PaneZoom::default();
    z.refit(Some(LETTER), room, false, true, 0.0);
    z.command(ZoomCommand::Step(Step::Out), None, 0, 1.0);
    z.hold(true, Some(LETTER));
    assert!(near(&z, 0.9));
    z
}

#[test]
fn a_kept_zoom_shrinks_like_a_fit_and_grows_back_only_to_itself() {
    let room = Vec2::new(612.0, 900.0);
    let mut z = set_at_90(room);
    let at = |z: &mut PaneZoom, x: f32| {
        z.refit(Some(LETTER), Vec2::new(x, 900.0), true, true, 2.0);
        z.state().zoom
    };
    assert!((at(&mut z, 306.0) - 0.45).abs() < 1e-4);
    assert_eq!(z.state().fit, None, "still set by hand");
    assert!((at(&mut z, 1224.0) - 0.9).abs() < 1e-4);
    assert!((at(&mut z, 612.0) - 0.9).abs() < 1e-4);
    assert!((at(&mut z, 20.0) - 0.9).abs() < 1e-4);
    assert!((at(&mut z, 459.0) - 0.675).abs() < 1e-4);
    assert!((at(&mut z, 612.0) - 0.9).abs() < 1e-4);
}

#[test]
fn a_new_zoom_replaces_the_kept_one() {
    let mut z = set_at_90(Vec2::new(612.0, 900.0));
    let half = Vec2::new(306.0, 900.0);
    z.refit(Some(LETTER), half, true, true, 2.0);
    assert!(near(&z, 0.45));
    z.command(ZoomCommand::Step(Step::In), None, 0, 3.0);
    assert!(near(&z, 0.5));
    z.hold(true, Some(LETTER));
    z.refit(Some(LETTER), Vec2::new(612.0, 900.0), true, true, 4.0);
    assert!(near(&z, 0.5), "never past the new one");
    z.refit(Some(LETTER), Vec2::new(153.0, 900.0), true, true, 5.0);
    assert!(near(&z, 0.25));
    z.pinch(2.0, Vec2::ZERO, 6.0);
    z.hold(true, Some(LETTER));
    z.refit(Some(LETTER), Vec2::new(612.0, 900.0), true, true, 7.0);
    assert!(near(&z, 0.5));
}

#[test]
fn a_kept_zoom_scales_down_on_wider_pages_never_up() {
    let mut z = set_at_90(Vec2::new(612.0, 900.0));
    let wide = PageSize {
        width: 792.0,
        height: 612.0,
    };
    let narrow = PageSize {
        width: 400.0,
        height: 600.0,
    };
    let room = Vec2::new(612.0, 900.0);
    z.refit(Some(wide), room, true, true, 2.0);
    assert!(near(&z, 0.9 * 612.0 / 792.0));
    z.refit(Some(narrow), room, true, true, 3.0);
    assert!(near(&z, 0.9));
}

#[test]
fn unkept_a_set_zoom_holds_where_it_shows() {
    let mut z = set_at_90(Vec2::new(612.0, 900.0));
    z.refit(Some(LETTER), Vec2::new(306.0, 900.0), true, true, 2.0);
    z.hold(false, Some(LETTER));
    z.refit(Some(LETTER), Vec2::new(1224.0, 900.0), true, true, 3.0);
    assert!(near(&z, 0.45));
    z.hold(true, Some(LETTER));
    z.refit(Some(LETTER), Vec2::new(1224.0, 1800.0), true, true, 4.0);
    assert!(near(&z, 0.45), "fit width ignores the height");
    z.refit(Some(LETTER), Vec2::new(816.0, 900.0), true, true, 5.0);
    assert!(near(&z, 0.3));
}

#[test]
fn a_set_zoom_scales_by_its_basis_fit() {
    let mut z = PaneZoom::default();
    z.command(ZoomCommand::Fit(Fit::Page), None, 0, 0.0);
    z.refit(Some(LETTER), Vec2::new(1224.0, 792.0), false, true, 0.0);
    assert!(near(&z, 1.0));
    z.command(ZoomCommand::Step(Step::Out), None, 0, 1.0);
    z.hold(true, Some(LETTER));
    z.refit(Some(LETTER), Vec2::new(900.0, 792.0), true, true, 2.0);
    assert!(near(&z, 0.9));
    z.refit(Some(LETTER), Vec2::new(1224.0, 396.0), true, true, 3.0);
    assert!(near(&z, 0.45));
}

#[test]
fn without_follow_a_fit_waits_for_the_resize_to_rest() {
    let mut z = PaneZoom::default();
    z.refit(Some(LETTER), Vec2::new(612.0, 900.0), false, false, 0.0);
    let wide = Vec2::new(1224.0, 900.0);
    assert!(z.refit(Some(LETTER), wide, true, false, 1.0).is_some());
    assert!((z.state().zoom - 1.0).abs() < 1e-6);
    assert!(z.refit(Some(LETTER), wide, true, false, 1.1).is_some());
    let rested = 1.01 + SETTLE;
    assert_eq!(z.refit(Some(LETTER), wide, true, false, rested), None);
    assert!((z.state().zoom - 2.0).abs() < 1e-6);
}
