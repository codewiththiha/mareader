//! The app's loading mark: three dots stepping round a square.

// Animations off, it still moves, as in mareader; reduced motion fades it.

use std::sync::OnceLock;

use egui::{Color32, Rect, Ui, Vec2, vec2};
use mareader_choreo::{Axis, Channel, Ease, Idle, Timeline};

use crate::motion;

/// A dot's side, as a share of the mark's.
const DOT: f32 = 0.4;
/// The far corner's offset: what's left after a dot.
const FAR: f32 = 1.0 - DOT;
/// Seconds for one lap of hops; for one breath of the fade.
const LAP: f64 = 1.0;
const BREATH: f64 = 1.6;

/// One dot's lap as engine keys: holds at corners, linear between.
fn lap(keys: &[(Channel, f64, f32)]) -> Timeline {
    let mut timeline = Timeline::new();
    for &(channel, at, value) in keys {
        timeline.key(channel, at, value, Ease::Linear);
    }
    timeline
}

/// The three dots' laps, built once; sampling never allocates.
fn laps() -> &'static [Timeline; 3] {
    static LAPS: OnceLock<[Timeline; 3]> = OnceLock::new();
    LAPS.get_or_init(|| {
        let q = LAP / 4.0;
        let x = Channel::Offset(Axis::X);
        let y = Channel::Offset(Axis::Y);
        [
            lap(&[(x, 0.0, 0.0), (x, q, FAR), (y, 3.0 * q, 0.0), (y, LAP, FAR)]),
            lap(&[(x, 0.0, 0.0), (y, q, FAR), (y, 2.0 * q, 0.0)]),
            lap(&[(x, 2.0 * q, FAR), (x, 3.0 * q, 0.0), (y, 0.0, FAR)]),
        ]
    })
}

/// Where each dot's top left sits at `t` seconds, in shares of the side.
fn hops(t: f64) -> [Vec2; 3] {
    let at = t.rem_euclid(LAP);
    std::array::from_fn(|i| {
        let (frame, _) = laps()[i].sample(at);
        vec2(frame.offset[0], frame.offset[1])
    })
}

/// The fade's opacity at `t` seconds: 0.3 at rest, 1 mid-breath.
fn breath(t: f64) -> f32 {
    Idle::Pulse {
        floor: 0.3,
        secs: BREATH,
    }
    .at(t)
    .opacity
}

/// Paints the mark in `rect`'s largest centred square.
pub fn paint(ui: &Ui, rect: Rect, color: Color32) {
    let ctx = ui.ctx();
    let t = ctx.input(|i| i.time);
    let side = rect.width().min(rect.height());
    let square = Rect::from_center_size(rect.center(), Vec2::splat(side));
    let reduced = motion::reduced(ctx);
    let (spots, alpha) = if reduced {
        ([vec2(0.0, 0.0), vec2(0.0, FAR), vec2(FAR, FAR)], breath(t))
    } else {
        (hops(t), 1.0)
    };
    let r = side * DOT / 2.0 * 0.9;
    for at in spots {
        let centre = square.min + (at + Vec2::splat(DOT / 2.0)) * side;
        ui.painter()
            .circle_filled(centre, r, color.gamma_multiply(alpha));
    }
    // Paced: a lap reads fine at 30 fps; the reduced breath steps slower.
    if reduced {
        motion::frame_within(ctx, 1.0 / 10.0);
    } else {
        motion::frame_within(ctx, 1.0 / 30.0);
    }
}

const OPENING_MARK: f32 = 48.0;

fn opening_mark_rect(rect: Rect) -> Rect {
    Rect::from_center_size(rect.center(), Vec2::splat(OPENING_MARK))
}

/// Paints the full-size opening mark centred in `ui.max_rect()`.
pub fn paint_opening(ui: &Ui, color: Color32) {
    paint(ui, opening_mark_rect(ui.max_rect()), color);
}

/// The mark at `size` in the flow, where a spinner stood.
pub fn slot(ui: &mut Ui, size: f32, color: Color32) -> Rect {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(size), egui::Sense::hover());
    paint(ui, rect, color);
    rect
}

/// The opening-size mark centred in all the room offered.
pub fn waiting(ui: &mut Ui, color: Color32) {
    let room = vec2(ui.available_width(), ui.available_height());
    let (rect, _) = ui.allocate_exact_size(room, egui::Sense::hover());
    paint(ui, opening_mark_rect(rect), color);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_opening_mark_is_large_and_centered() {
        let pane = Rect::from_min_size(egui::pos2(20.0, 30.0), Vec2::new(400.0, 300.0));
        let mark = opening_mark_rect(pane);
        assert_eq!(mark.center(), pane.center());
        assert_eq!(mark.size(), Vec2::splat(OPENING_MARK));
    }

    fn near(a: Vec2, b: Vec2) -> bool {
        (a - b).length() < 1e-4
    }

    #[test]
    fn a_lap_ends_where_it_began_with_the_dots_traded() {
        let start = hops(0.0);
        let end = hops(LAP - 1e-6);
        // Every resting corner is taken again, by another dot.
        for spot in start {
            assert!(end.iter().any(|e| near(*e, spot)), "{spot:?} in {end:?}");
        }
        assert!(!near(start[0], end[0]), "the first dot moved on");
    }

    #[test]
    fn one_dot_moves_per_quarter() {
        let moved = |from: f64, to: f64| {
            let (a, b) = (hops(from), hops(to));
            (0..3).filter(|&i| !near(a[i], b[i])).count()
        };
        for q in 0..4 {
            let at = f64::from(q) * LAP / 4.0;
            assert_eq!(moved(at + 0.01, at + 0.2), 1, "quarter {q}");
        }
    }

    #[test]
    fn the_mark_paces_its_repaints_instead_of_demanding_them() {
        use egui_kittest::Harness;

        fn step(reduced: bool) -> std::time::Duration {
            let mut harness = Harness::new_ui(move |ui| {
                motion::set(
                    ui.ctx(),
                    &mareader_settings::MotionSettings::default(),
                    reduced,
                );
                paint(
                    ui,
                    Rect::from_min_size(egui::pos2(0.0, 0.0), Vec2::splat(24.0)),
                    Color32::BLACK,
                );
            });
            harness.run_steps(3);
            harness
                .output()
                .viewport_output
                .get(&egui::ViewportId::ROOT)
                .map_or(std::time::Duration::MAX, |view| view.repaint_delay)
        }
        assert!(step(false) >= std::time::Duration::from_millis(25));
        assert!(step(true) >= std::time::Duration::from_millis(90));
    }

    #[test]
    fn the_fade_breathes_between_its_floor_and_full() {
        assert!((breath(0.0) - 0.3).abs() < 1e-4);
        assert!((breath(BREATH / 2.0) - 1.0).abs() < 1e-4);
        assert!((breath(BREATH) - 0.3).abs() < 1e-3);
    }
}
