//! What may animate. Off skips the in-between frames, never the end.

// Settings and the system's wish land here; views ask, not settings.

use egui::Context;
use egui::style::ScrollAnimation;
use mareader_settings::MotionSettings;

const ID: &str = "mareader-motion";

/// The frame's answer, kept in the context's data.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Allowed {
    all: bool,
    icons: bool,
    zoom: bool,
    jumps: bool,
    follow: bool,
    /// The system asks for less motion: everything stops, as off does.
    reduced: bool,
}

impl Default for Allowed {
    fn default() -> Self {
        Self {
            all: true,
            icons: true,
            zoom: true,
            jumps: true,
            follow: true,
            reduced: false,
        }
    }
}

fn allowed(ctx: &Context) -> Allowed {
    ctx.data(|d| d.get_temp::<Allowed>(egui::Id::unique(ID)))
        .unwrap_or_default()
}

/// Applies the Animations settings and the system's reduced-motion wish.
pub fn set(ctx: &Context, m: &MotionSettings, reduced: bool) {
    let a = Allowed {
        all: m.enabled && !reduced,
        icons: m.icon_animations() && !reduced,
        zoom: m.zoom() && !reduced,
        jumps: m.scroll_jumps() && !reduced,
        follow: m.canvas_resize() && !reduced,
        reduced,
    };
    ctx.data_mut(|d| d.insert_temp(egui::Id::unique(ID), a));
    ctx.global_style_mut(|s| {
        s.animation_time = if a.all { 1.0 / 12.0 } else { 0.0 };
        s.scroll_animation = if a.all {
            ScrollAnimation::default()
        } else {
            ScrollAnimation::none()
        };
    });
}

pub fn enabled(ctx: &Context) -> bool {
    allowed(ctx).all
}

/// How long one frame lasts at the display's rate, or at 60 when it is unknown.
fn frame_secs(hz: Option<f32>) -> f32 {
    1.0 / hz.filter(|h| *h > 1.0).unwrap_or(60.0)
}

/// The same, held to `slowest`: an animation may spend fewer frames.
fn paced(hz: Option<f32>, slowest: f32) -> f32 {
    frame_secs(hz).max(slowest)
}

/// The display's refresh in Hz, as the window reports it; `None` on the web.
pub fn rate(ctx: &Context) -> Option<f32> {
    ctx.input(|i| i.viewport().monitor_refresh_rate)
}

/// Asks for the next frame one refresh away, so a glide runs as its screen can.
pub fn frame_after(ctx: &Context) {
    ctx.request_repaint_after_secs(frame_secs(rate(ctx)));
}

/// The same, but no sooner than `slowest` seconds away.
pub fn frame_within(ctx: &Context, slowest: f32) {
    ctx.request_repaint_after_secs(paced(rate(ctx), slowest));
}

/// Smoothly accelerates then decelerates a value clamped to `0..=1`.
pub fn smoothstep(value: f32) -> f32 {
    mareader_choreo::Ease::Smooth.eval(value)
}

/// The unit direction at `angle`, from a table built once.
///
/// Half-degree steps: a ring's points snap by under a tenth of a point.
pub fn unit(angle: f32) -> egui::Vec2 {
    const STEPS: usize = 720;
    static DIRS: std::sync::OnceLock<[egui::Vec2; STEPS]> = std::sync::OnceLock::new();
    let dirs = DIRS.get_or_init(|| {
        std::array::from_fn(|i| egui::Vec2::angled(std::f32::consts::TAU * i as f32 / STEPS as f32))
    });
    let turn = (angle / std::f32::consts::TAU).rem_euclid(1.0);
    dirs[(turn * STEPS as f32).round() as usize % STEPS]
}

/// Fast out, gentle landing over `0..=1`.
pub fn ease_out(value: f32) -> f32 {
    mareader_choreo::Ease::Out.eval(value)
}

/// `secs` while animations are on, zero while they are off.
pub fn secs(ctx: &Context, secs: f32) -> f32 {
    if enabled(ctx) { secs } else { 0.0 }
}

/// `secs` while icon animations are on, zero while they are off.
pub fn icon_secs(ctx: &Context, secs: f32) -> f32 {
    if allowed(ctx).icons { secs } else { 0.0 }
}

/// A zoom step eases to its target instead of landing there.
pub fn zoom(ctx: &Context) -> bool {
    allowed(ctx).zoom
}

/// Pages re-fit on every frame of a resize, rather than once after.
pub fn follow(ctx: &Context) -> bool {
    allowed(ctx).follow
}

/// How a jump to a page, or a key's scroll, travels: glided or at once.
pub fn jump(ctx: &Context) -> ScrollAnimation {
    if allowed(ctx).jumps {
        ctx.global_style().scroll_animation
    } else {
        ScrollAnimation::none()
    }
}

/// The system asks for less motion; the loading mark fades instead.
pub fn reduced(ctx: &Context) -> bool {
    allowed(ctx).reduced
}

/// How far a view has opened, eased; 1 once settled.
pub fn entrance(ctx: &Context, opened: f64, now: f64, enter: f32) -> f32 {
    let span = secs(ctx, enter);
    let risen = mareader_choreo::reveal(now - opened, span, mareader_choreo::Ease::Out);
    if risen < 1.0 {
        ctx.request_repaint();
    }
    risen
}

/// Glides toward `target` with cubic ease-out; snaps when motion is off.
///
/// The engine's follower retargets without a jump. A subject unseen for a
/// couple of passes is new, so it starts at the target rather than sliding in.
pub fn slide(ctx: &Context, id: egui::Id, target: f32, dur: f32) -> f32 {
    crate::shared::engine::slide(ctx, id, target, dur)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(ctx: &Context, time: f64, id: egui::Id, target: f32) -> f32 {
        let mut out = 0.0;
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut full = ctx.run_ui(input, |ui| {
            out = slide(ui.ctx(), id, target, 0.2);
        });
        full.textures_delta.clear();
        out
    }

    #[test]
    fn unit_points_east_south_and_round_again() {
        let east = unit(0.0);
        assert!((east - egui::vec2(1.0, 0.0)).length() < 1e-4, "{east:?}");
        let south = unit(std::f32::consts::FRAC_PI_2);
        assert!((south - egui::vec2(0.0, 1.0)).length() < 1e-3, "{south:?}");
        assert!((unit(std::f32::consts::TAU) - east).length() < 1e-4);
        assert!((unit(-std::f32::consts::FRAC_PI_2) - egui::vec2(0.0, -1.0)).length() < 1e-3);
    }

    #[test]
    fn smoothstep_clamps_and_eases_both_ends() {
        assert_eq!(smoothstep(-1.0), 0.0);
        assert_eq!(smoothstep(0.0), 0.0);
        assert_eq!(smoothstep(0.5), 0.5);
        assert_eq!(smoothstep(1.0), 1.0);
        assert_eq!(smoothstep(2.0), 1.0);
    }

    #[test]
    fn slide_settles_on_first_frame_and_eases_cubic_out() {
        let ctx = Context::default();
        let id = egui::Id::unique("slide-test");
        assert_eq!(step(&ctx, 0.0, id, 0.0), 0.0);
        // Changing target begins smoothly from the settled value.
        assert_eq!(step(&ctx, 0.1, id, 2.0), 0.0);
        let mid = step(&ctx, 0.2, id, 2.0);
        // Cubic ease-out at t=0.5 reaches 1 - 0.5^3 = 0.875 of the span.
        assert!((mid - 1.75).abs() < 1e-3, "mid={mid}");
        assert_eq!(step(&ctx, 0.35, id, 2.0), 2.0);
        // Retargeting mid-flight starts from the live value without jumping.
        let _ = step(&ctx, 0.4, id, 0.0);
        let back = step(&ctx, 0.5, id, 0.0);
        assert!((back - 0.25).abs() < 1e-3, "back={back}");
        let pivot = step(&ctx, 0.5, id, 1.0);
        assert!((pivot - back).abs() < 1e-3, "pivot={pivot} vs {back}");
    }

    #[test]
    fn a_frame_is_one_refresh_unless_the_window_cannot_say() {
        assert_eq!(frame_secs(None), 1.0 / 60.0);
        assert_eq!(frame_secs(Some(120.0)), 1.0 / 120.0);
        assert_eq!(frame_secs(Some(0.0)), 1.0 / 60.0);
    }

    #[test]
    fn a_budgeted_animation_keeps_its_slowest() {
        assert_eq!(paced(Some(120.0), 0.033), 0.033);
        assert!(paced(Some(20.0), 0.033) > 0.033, "a slow screen wins");
    }

    #[test]
    fn slide_snaps_when_motion_is_off() {
        let ctx = Context::default();
        let m = MotionSettings {
            enabled: false,
            ..MotionSettings::default()
        };
        set(&ctx, &m, false);
        let id = egui::Id::unique("slide-off");
        assert_eq!(step(&ctx, 0.0, id, 0.0), 0.0);
        assert_eq!(step(&ctx, 0.1, id, 3.0), 3.0);
    }
}
