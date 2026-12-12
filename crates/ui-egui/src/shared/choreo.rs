//! Reusable `egui` drivers over `mareader_appearance` choreography math.
//!
//! Curves and drift live as toolkit-free data in L0; this module binds them
//! to `egui::Context` pass lifetimes, `motion` settings, and frame wakes.

use egui::{Context, Id, Rect, vec2};
pub use mareader_choreo::{DriftSpec, Exit, Frame, IntroSpec, drift, exit_frame, intro_frame};

use crate::motion;
use crate::shared::engine;

/// Idle float wakes at 30 Hz while visible to keep GPU work light.
const IDLE_STEP_SECS: f32 = 1.0 / 30.0;

/// Smoothly animates a mounted widget dimension such as input height.
///
/// Snaps on first mount so newly opened surfaces never balloon from zero,
/// then glides whenever content grows or shrinks.
pub fn grow(ctx: &Context, id: Id, target: f32, dur: f32) -> f32 {
    engine::grow(ctx, id, target, dur)
}

/// Evaluates staggered spring entrance and unbalanced float for a satellite.
///
/// `outward_down` flips entrance direction when placed below an input.
pub fn satellite_frame(
    ctx: &Context,
    opened: f64,
    (slot, seed): (usize, u32),
    (intro, spec): (IntroSpec, DriftSpec),
    outward_down: bool,
) -> Frame {
    if !motion::enabled(ctx) {
        return Frame::IDENTITY;
    }
    let now = ctx.input(|i| i.time);
    let elapsed = (now - opened).max(0.0) as f32;
    let (mut frame, settled) = intro_frame(elapsed, slot, intro);
    if !outward_down {
        // Flip sign when blooming upward above the input.
        frame.offset[1] = -frame.offset[1];
    }
    let float = drift(now, seed, spec);
    let frame = frame.with_drift(float);
    if !settled {
        ctx.request_repaint();
    } else if spec.amp_x > 0.0 || spec.amp_y > 0.0 {
        ctx.request_repaint_after_secs(IDLE_STEP_SECS);
    }
    frame
}

/// Evaluates the leave of a satellite, unwound from the seconds it reached.
///
/// `from` is the entrance time it stood at; the flag turns true once gone.
pub fn satellite_exit(
    ctx: &Context,
    left_at: f64,
    from: f32,
    (intro, exit): (IntroSpec, Exit),
    outward_down: bool,
) -> (Frame, bool) {
    if !motion::enabled(ctx) {
        return (Frame::IDENTITY, true);
    }
    let now = ctx.input(|i| i.time);
    let elapsed = (now - left_at).max(0.0) as f32;
    let (mut frame, gone) = exit_frame(elapsed, from, intro, exit);
    if !outward_down {
        frame.offset[1] = -frame.offset[1];
    }
    if !gone {
        ctx.request_repaint();
    }
    (frame, gone)
}

/// Applies `frame`'s scale (around `rect`'s centre) and translation to `rect`.
pub fn pose_rect(rect: Rect, frame: Frame) -> Rect {
    let sx = frame.scale.first().copied().unwrap_or(1.0).max(0.0);
    let sy = frame.scale.get(1).copied().unwrap_or(sx).max(0.0);
    let scaled = vec2(rect.width() * sx, rect.height() * sy);
    let centre = rect.center()
        + vec2(
            frame.offset.first().copied().unwrap_or(0.0),
            frame.offset.get(1).copied().unwrap_or(0.0),
        );
    Rect::from_center_size(centre, scaled)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grow_snaps_on_mount_then_glides_on_change() {
        let ctx = Context::default();
        let id = Id::new("grow-test");
        let mut t = 1.0;
        let frame = |time: f64, target: f32| {
            let raw = egui::RawInput {
                time: Some(time),
                ..Default::default()
            };
            let mut v = 0.0;
            let mut full = ctx.run_ui(raw, |ui| {
                v = grow(ui.ctx(), id, target, 0.2);
            });
            full.textures_delta.clear();
            v
        };
        assert_eq!(frame(t, 40.0), 40.0, "first mount never grows from zero");
        t += 0.016;
        let mid = frame(t, 80.0);
        assert!((40.0..80.0).contains(&mid) || (mid - 40.0).abs() < 1e-3);
        let mid2 = frame(t + 0.1, 80.0);
        assert!(mid2 > 45.0 && mid2 < 80.0, "glides smoothly: {mid2}");
        let end = frame(t + 0.25, 80.0);
        assert!((end - 80.0).abs() < 0.2);
    }
}
