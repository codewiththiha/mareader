//! Reusable `egui` drivers over `mareader_appearance` choreography math.
//!
//! Curves and drift live as toolkit-free data in L0; this module binds them
//! to `egui::Context` pass lifetimes, `motion` settings, and frame wakes.

use egui::{Context, Id, Rect, vec2};
pub use mareader_appearance::{DriftSpec, IntroSpec, Pose, idle_drift, intro_pose, spring};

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
pub fn satellite_pose(
    ctx: &Context,
    opened: f64,
    (slot, seed): (usize, u32),
    (intro, drift): (IntroSpec, DriftSpec),
    outward_down: bool,
) -> Pose {
    if !motion::enabled(ctx) {
        return Pose::IDENTITY;
    }
    let now = ctx.input(|i| i.time);
    let elapsed = (now - opened).max(0.0) as f32;
    let (mut pose, settled) = intro_pose(elapsed, slot, intro);
    if !outward_down {
        // Flip sign when blooming upward above the input.
        pose.offset[1] = -pose.offset[1];
    }
    let float = idle_drift(now, seed, drift);
    let combined = pose.with_drift(float);
    if !settled {
        ctx.request_repaint();
    } else if drift.amp_x > 0.0 || drift.amp_y > 0.0 {
        ctx.request_repaint_after_secs(IDLE_STEP_SECS);
    }
    combined
}

/// Applies `pose`'s scale (around `rect`'s centre) and translation to `rect`.
pub fn pose_rect(rect: Rect, pose: Pose) -> Rect {
    let scaled = rect.size() * pose.scale.max(0.0);
    let centre = rect.center() + vec2(pose.offset[0], pose.offset[1]);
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
