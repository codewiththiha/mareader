//! The egui binding for the motion engine.
//!
//! The engine is pure: it has no clock and no state of its own. This gives
//! it the clock, the motion policy, and a place to keep a subject's state.

use egui::{Color32, Context, Id, Pos2, Rect, Shape, Stroke, Ui, Vec2, epaint::PathShape, pos2};
use mareader_choreo::Shape as ChoreoShape;
use mareader_choreo::Subject as ChoreoSubject;
use mareader_choreo::{
    BoolFollow, DriftSpec, Ease, Effect, Exit, Follow, Frame, Idle, IntroSpec, Life, Mode, Recipe,
    Reverse, Timeline,
};

use crate::motion;

/// Idle float wakes at 30 Hz while visible to keep GPU work light.
const IDLE_STEP_SECS: f32 = 1.0 / 30.0;

/// How many points a painted outline uses per corner.
const OUTLINE_STEPS: usize = 8;

/// What the engine remembers about a subject between frames.
#[derive(Clone, Debug, Default)]
struct Bound {
    life: Life,
    /// The exit is over at once, because motion is off.
    instant_exit: bool,
}

impl Bound {
    /// The subject's frame now, and whether anything is still moving.
    fn frame(&self, now: f64) -> (Frame, bool) {
        if self.instant_exit {
            return (Frame::IDENTITY, false);
        }
        let frame = self.life.sample(now);
        let moving = self.life.intro_running(now) || self.life.outro_running(now);
        (frame, moving)
    }

    /// Whether the subject has finished leaving.
    fn finished(&self, now: f64) -> bool {
        self.instant_exit || self.life.finished(now)
    }
}

/// Starts a subject's entrance, if it has not started already.
///
/// The entrance begins the first time the subject is asked for, so a
/// component opts in with one line and the clock is the engine's problem.
pub fn enter(ctx: &Context, id: Id, entrance: Effect) {
    if !motion::enabled(ctx) {
        return;
    }
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| {
        let bound = d.get_temp_mut_or_insert_with(id, Bound::default);
        if bound.life.intro().is_none() {
            bound.life.with_intro(entrance.bake());
            bound.life.enter_at(now);
        }
    });
}

/// Starts a subject's staggered spring entrance.
///
/// The spring is the one the satellites use, so a group of subjects may
/// share one feel: each takes its slot and waits its turn.
pub fn enter_spring(ctx: &Context, id: Id, spec: IntroSpec, slot: usize) {
    if !motion::enabled(ctx) {
        return;
    }
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| {
        let bound = d.get_temp_mut_or_insert_with(id, Bound::default);
        if !bound.life.has_entrance() && bound.life.exit_started().is_none() {
            bound.life.with_spring(spec, slot);
            bound.life.enter_at(now);
        }
    });
}

/// Starts a staggered spring entrance that keeps a slow float while it waits.
///
/// The satellites' own feel: the spring, plus the drift that never settles,
/// seeded so neighbours do not move in step.
pub fn enter_floating(
    ctx: &Context,
    id: Id,
    spec: IntroSpec,
    slot: usize,
    (drift, seed): (DriftSpec, u32),
) {
    if !motion::enabled(ctx) {
        return;
    }
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| {
        let bound = d.get_temp_mut_or_insert_with(id, Bound::default);
        if !bound.life.has_entrance() && bound.life.exit_started().is_none() {
            bound.life.with_spring(spec, slot);
            bound.life.with_idle(Idle::Drift { spec: drift, seed });
            bound.life.enter_at(now);
        }
    });
}

/// Starts a subject's exit on a given policy: fade, unwind, or none.
///
/// The policy comes from the same dials the popups use, so a floating surface
/// leaves the way its group is tuned to.
pub fn leave_exit(ctx: &Context, id: Id, exit: Exit) {
    let now = ctx.input(|i| i.time);
    let instant = !motion::enabled(ctx);
    ctx.data_mut(|d| {
        let bound = d.get_temp_mut_or_insert_with(id, Bound::default);
        if bound.life.exiting() {
            return;
        }
        match exit {
            Exit::Fade(fade) => {
                bound.life.with_outro(fade_timeline(fade.duration));
            }
            Exit::Reverse(reverse) => {
                bound.life.with_auto_outro(reverse);
            }
            Exit::Instant => {
                bound.life.no_outro();
            }
        }
        bound.life.begin_exit(now);
        bound.instant_exit = instant || matches!(exit, Exit::Instant);
    });
}

/// An only-fade exit as the engine's own timeline.
fn fade_timeline(secs: f32) -> Timeline {
    let mut recipe = Recipe::new();
    recipe.fade_out(f64::from(secs));
    recipe.build()
}

/// Whether a subject that was asked to leave is on its way out.
pub fn leaving(ctx: &Context, id: Id) -> bool {
    ctx.data(|d| d.get_temp::<Bound>(id))
        .is_some_and(|b| b.life.exiting())
}

/// Drops a subject's life, so its next entrance starts clean.
pub fn forget(ctx: &Context, id: Id) {
    ctx.data_mut(|d| {
        let _ = d.remove_temp::<Bound>(id);
    });
}

/// Asks for the next frame: at once while moving, slowly while drifting.
///
/// A settled subject that floats still needs frames, but only the idle rate
/// the engine keeps for it; one that is still moving needs every frame.
pub fn wake_moving(ctx: &Context, id: Id, moving: bool) {
    if moving {
        ctx.request_repaint();
        return;
    }
    let drifting = ctx.data(|d| {
        d.get_temp::<Bound>(id).is_some_and(|b| {
            matches!(b.life.idle(), Idle::Drift { spec, .. }
                if spec.amp_x > 0.0 || spec.amp_y > 0.0)
        })
    });
    if drifting {
        ctx.request_repaint_after_secs(IDLE_STEP_SECS);
    }
}

/// Starts a subject's exit, if it has not started already.
///
/// The subject is still drawn while the exit runs; ask
/// [`finished`] when it may be taken away.
pub fn leave(ctx: &Context, id: Id, exit: Effect) {
    let now = ctx.input(|i| i.time);
    let instant = !motion::enabled(ctx);
    ctx.data_mut(|d| {
        let bound = d.get_temp_mut_or_insert_with(id, Bound::default);
        if !bound.life.exiting() {
            bound.life.with_outro(exit.bake());
            bound.life.begin_exit(now);
            bound.instant_exit = instant;
        }
    });
}

/// Starts an automatic exit: the subject's own entrance, played backwards.
///
/// `reverse` may retime and re-curve the exit; the default mirrors it.
/// No entrance: nothing to reverse. Motion off ends the exit at once.
pub fn leave_reversed(ctx: &Context, id: Id, reverse: Reverse) {
    let now = ctx.input(|i| i.time);
    let instant = !motion::enabled(ctx);
    ctx.data_mut(|d| {
        let bound = d.get_temp_mut_or_insert_with(id, Bound::default);
        if !bound.life.exiting() {
            bound.life.with_auto_outro(reverse);
            bound.life.begin_exit(now);
            bound.instant_exit = instant;
        }
    });
}

/// The subject's frame now, and whether anything is still moving.
///
/// A subject with no entrance has nothing to play.
pub fn frame(ctx: &Context, id: Id) -> (Frame, bool) {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Bound>(id).frame(now))
}

/// Whether a subject that was asked to leave has finished leaving.
pub fn finished(ctx: &Context, id: Id) -> bool {
    let now = ctx.input(|i| i.time);
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Bound>(id).finished(now))
}

/// Asks for another frame while the subject is still moving.
pub fn wake(ctx: &Context, moving: bool) {
    if moving {
        ctx.request_repaint();
    }
}

/// The rect a subject occupies once its frame is applied.
///
/// The turn is left out: egui lays widgets out in rectangles, so a spun
/// widget cannot be placed by its rect alone.
pub fn moved(rect: Rect, frame: Frame) -> Rect {
    let scale = Vec2::new(
        frame.scale.first().copied().unwrap_or(1.0).max(0.0),
        frame.scale.get(1).copied().unwrap_or(1.0).max(0.0),
    );
    let size = rect.size() * scale;
    let centre = rect.center()
        + Vec2::new(
            frame.offset.first().copied().unwrap_or(0.0),
            frame.offset.get(1).copied().unwrap_or(0.0),
        );
    Rect::from_center_size(centre, size)
}

/// The colour a subject paints with, faded by its frame.
pub fn faded(color: Color32, frame: Frame) -> Color32 {
    let opacity = frame.opacity.clamp(0.0, 1.0);
    let [r, g, b, a] = color.to_array();
    Color32::from_rgba_unmultiplied(r, g, b, (f32::from(a) * opacity).round() as u8)
}

/// Paints a shape under its frame, so a turn is honest.
///
/// The outline is transformed with the frame, so a rounded shape keeps its
/// corners when it spins.
pub fn paint_shape(ui: &Ui, shape: ChoreoShape, frame: Frame, fill: Color32, stroke: Stroke) {
    let points: Vec<Pos2> = ChoreoSubject::new(shape)
        .posed_outline(frame, OUTLINE_STEPS)
        .iter()
        .map(|point| {
            pos2(
                point.first().copied().unwrap_or(0.0),
                point.get(1).copied().unwrap_or(0.0),
            )
        })
        .collect();
    ui.painter()
        .add(Shape::convex_polygon(points, fill, stroke));
}

/// Paints a shape's own outline under its frame.
pub fn paint_outline(ui: &Ui, shape: ChoreoShape, frame: Frame, steps: usize, stroke: Stroke) {
    let points: Vec<Pos2> = ChoreoSubject::new(shape)
        .posed_outline(frame, steps)
        .iter()
        .map(|point| {
            pos2(
                point.first().copied().unwrap_or(0.0),
                point.get(1).copied().unwrap_or(0.0),
            )
        })
        .collect();
    ui.painter()
        .add(Shape::Path(PathShape::closed_line(points, stroke)));
}

/// What a follower remembers between frames.
#[derive(Clone, Debug, Default)]
struct FollowState {
    follow: Option<Follow<1>>,
    /// The pass the subject was last drawn in.
    pass: u64,
}

/// How a follower moves: its curve, and how it treats a new subject.
#[derive(Clone, Copy)]
struct Glide {
    ease: Ease,
    stale_snaps: bool,
    threshold: f32,
    from: Option<f32>,
}

/// The everyday glide: cubic out, retarget from the live value.
const GLIDE: Glide = Glide {
    ease: Ease::Out,
    stale_snaps: false,
    threshold: 1e-4,
    from: None,
};

/// A value that glides towards `target` and can be retargeted mid-flight.
///
/// The value never jumps: it continues from where it is and the curve
/// restarts towards the new place.
pub fn follow(ctx: &Context, id: Id, target: f32, secs: f32) -> f32 {
    follow_with(ctx, id, target, secs, Ease::Out)
}

/// A value that moves towards `target` at a steady rate, retargetable.
///
/// The plain linear envelope: what a bool fade wants, with no curve.
pub fn follow_linear(ctx: &Context, id: Id, target: f32, secs: f32) -> f32 {
    follow_with(ctx, id, target, secs, Ease::Linear)
}

/// A value that glides towards `target` on a chosen curve, retargetable.
///
/// The curve flips on the way back, as a closing envelope wants.
pub fn follow_with(ctx: &Context, id: Id, target: f32, secs: f32, ease: Ease) -> f32 {
    let glide = Glide { ease, ..GLIDE };
    step(ctx, id, target, secs, glide)
}

/// A bool that fades at a steady rate, as egui's `animate_bool_with_time`.
///
/// Unlike a tween it advances on the very frame the target flips, so a
/// gate that opens on `> 0` opens at once rather than a frame late.
pub fn follow_bool(ctx: &Context, id: Id, target: bool, secs: f32) -> f32 {
    follow_bool_with(ctx, id, target, secs, Ease::Linear)
}

/// A bool fade on a chosen curve, flipped on the way back as egui does.
///
/// The rate integrator feeds the curve; closing mirrors it, so the fade
/// out reads as the fade in reversed.
pub fn follow_bool_with(ctx: &Context, id: Id, target: bool, secs: f32, ease: Ease) -> f32 {
    let secs = motion::secs(ctx, secs);
    let now = ctx.input(|i| i.time);
    let dt = ctx.input(|i| i.stable_dt);
    let value = ctx.data_mut(|d| {
        d.get_temp_mut_or_insert_with(id, BoolFollow::default)
            .step(target, now, dt, secs)
    });
    if 0.0 < value && value < 1.0 {
        ctx.request_repaint();
    }
    if target {
        ease.eval(value)
    } else {
        1.0 - ease.eval(1.0 - value)
    }
}

/// A value that glides towards `target`, and snaps when the subject is new.
///
/// A subject that has not been drawn for a couple of passes is new, so it
/// never grows out of a size it left behind.
pub fn grow(ctx: &Context, id: Id, target: f32, secs: f32) -> f32 {
    grow_with(ctx, id, target, secs, Ease::Out)
}

/// A grow on a chosen curve, for moves that want a shorter tail.
pub fn grow_with(ctx: &Context, id: Id, target: f32, secs: f32, ease: Ease) -> f32 {
    let glide = Glide {
        ease,
        stale_snaps: true,
        threshold: 0.25,
        ..GLIDE
    };
    step(ctx, id, target, secs, glide)
}

/// A value that glides from `from` towards `target` the first time it is seen.
///
/// A subject that is already known continues from where it is, so a new
/// destination is reached without a jump.
pub fn enter_from(ctx: &Context, id: Id, from: f32, target: f32, secs: f32) -> f32 {
    let glide = Glide {
        from: Some(from),
        ..GLIDE
    };
    step(ctx, id, target, secs, glide)
}

/// A value that glides towards `target`, and settles there on first sight.
///
/// This is the everyday slide: a thumb, a checkbox, a segmented marker.
pub fn slide(ctx: &Context, id: Id, target: f32, secs: f32) -> f32 {
    step(ctx, id, target, secs, GLIDE)
}

/// Moves the value towards `target`, and asks for another frame while it moves.
fn step(ctx: &Context, id: Id, target: f32, secs: f32, glide: Glide) -> f32 {
    let now = ctx.input(|i| i.time);
    let pass = ctx.cumulative_pass_nr();
    let span = motion::secs(ctx, secs) as f64;
    let (value, moving) = ctx.data_mut(|d| {
        let state = d.get_temp_mut_or_insert_with(id, FollowState::default);
        state.step(target, now, span, pass, glide)
    });
    if moving {
        ctx.request_repaint();
    }
    value
}

impl FollowState {
    /// The value at `now`, and whether it is still moving.
    fn step(&mut self, target: f32, now: f64, span: f64, pass: u64, glide: Glide) -> (f32, bool) {
        let stale = glide.stale_snaps && self.pass + 2 < pass;
        self.pass = pass;
        let mode = Mode::Tween {
            secs: span,
            ease: glide.ease,
        };
        if self.follow.is_none() {
            let start = glide.from.unwrap_or(target);
            self.follow = Some(Follow::starting([start], [target], mode, now));
            if (start - target).abs() <= glide.threshold {
                return (target, false);
            }
        }
        let Some(follow) = self.follow.as_mut() else {
            return (target, false);
        };
        if stale {
            follow.snap([target], now);
            return (target, false);
        }
        let held = follow.target().first().copied().unwrap_or(0.0);
        if (held - target).abs() > glide.threshold {
            follow.retarget([target], now);
        }
        follow.set_mode(mode);
        let (value, moving) = follow.sample(now);
        (value.first().copied().unwrap_or(0.0), moving)
    }
}

/// Wakes the screen while an idle float is alive.
pub fn wake_idle(ctx: &Context, alive: bool) {
    if alive {
        ctx.request_repaint_after_secs(IDLE_STEP_SECS);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mareader_choreo::Box2;

    fn frame_at(ctx: &Context, time: f64, id: Id) -> (Frame, bool) {
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut out = (Frame::IDENTITY, false);
        let mut full = ctx.run_ui(input, |ui| {
            out = frame(ui.ctx(), id);
        });
        full.textures_delta.clear();
        out
    }

    #[test]
    fn a_subject_with_no_entrance_is_simply_there() {
        let ctx = Context::default();
        let id = Id::unique("engine-none");
        let (state, moving) = frame_at(&ctx, 0.0, id);
        assert_eq!(state, Frame::IDENTITY);
        assert!(!moving);
    }

    #[test]
    fn an_entrance_moves_and_then_settles() {
        let ctx = Context::default();
        let id = Id::unique("engine-enter");
        enter(&ctx, id, Effect::FadeIn { secs: 0.2 });
        let (state, moving) = frame_at(&ctx, 0.0, id);
        assert_eq!(state.opacity, 0.0);
        assert!(moving, "the entrance is under way");
        let (state, moving) = frame_at(&ctx, 0.3, id);
        assert_eq!(state.opacity, 1.0);
        assert!(!moving, "the entrance is done");
    }

    #[test]
    fn a_spring_entrance_rises_and_settles() {
        let ctx = Context::default();
        let id = Id::unique("engine-spring");
        enter_spring(&ctx, id, IntroSpec::SATELLITE, 0);
        let (state, moving) = frame_at(&ctx, 0.0, id);
        assert_eq!(state.opacity, 0.0, "it starts hidden");
        assert!(moving);
        let (state, moving) = frame_at(&ctx, 0.2, id);
        assert!(state.opacity > 0.0, "it is on its way: {}", state.opacity);
        assert!(moving);
        let (state, moving) = frame_at(&ctx, 0.5, id);
        assert_eq!(state.opacity, 1.0, "it settles");
        assert!(!moving);
    }

    #[test]
    fn a_spring_entrance_waits_for_its_slot() {
        let ctx = Context::default();
        let id = Id::unique("engine-spring-slot");
        enter_spring(&ctx, id, IntroSpec::SATELLITE, 2);
        let (state, moving) = frame_at(&ctx, 0.0, id);
        assert_eq!(state.opacity, 0.0, "it waits its turn");
        assert!(moving);
    }

    #[test]
    fn an_entrance_starts_when_the_subject_is_first_seen() {
        let ctx = Context::default();
        let id = Id::unique("engine-late");
        let input = egui::RawInput {
            time: Some(5.0),
            ..Default::default()
        };
        let mut full = ctx.run_ui(input, |ui| {
            enter(ui.ctx(), id, Effect::FadeIn { secs: 0.2 });
        });
        full.textures_delta.clear();
        let (state, moving) = frame_at(&ctx, 5.0, id);
        assert_eq!(state.opacity, 0.0, "the entrance begins now, not at zero");
        assert!(moving);
    }

    #[test]
    fn an_exit_runs_and_then_finishes() {
        let ctx = Context::default();
        let id = Id::unique("engine-leave");
        enter(&ctx, id, Effect::FadeIn { secs: 0.1 });
        leave(&ctx, id, Effect::FadeOut { secs: 0.2 });
        let (state, moving) = frame_at(&ctx, 0.05, id);
        assert!(state.opacity < 1.0, "the exit is fading it");
        assert!(moving);
        assert!(!finished(&ctx, id));
        let _ = frame_at(&ctx, 0.4, id);
        assert!(finished(&ctx, id), "the exit is over");
    }

    #[test]
    fn a_reversed_exit_plays_the_entrance_backwards() {
        let ctx = Context::default();
        let id = Id::unique("engine-reverse");
        enter_spring(&ctx, id, IntroSpec::MENU, 0);
        let _ = frame_at(&ctx, 0.0, id);
        let _ = frame_at(&ctx, 0.5, id);
        leave_reversed(&ctx, id, Reverse::default());
        let (start, moving) = frame_at(&ctx, 0.5, id);
        assert!(start.sweep > 0.99, "it leaves from rest: {start:?}");
        assert!(moving, "the exit is under way");
        let (end, _) = frame_at(&ctx, 0.9, id);
        assert!(end.sweep < 0.05, "it shuts to the corner: {end:?}");
        assert!(finished(&ctx, id), "the exit is over");
    }

    #[test]
    fn motion_off_leaves_the_subject_where_it_is() {
        let ctx = Context::default();
        let settings = mareader_settings::MotionSettings {
            enabled: false,
            ..Default::default()
        };
        motion::set(&ctx, &settings, false);
        let id = Id::unique("engine-off");
        enter(&ctx, id, Effect::FadeIn { secs: 0.2 });
        let (state, moving) = frame_at(&ctx, 0.0, id);
        assert_eq!(state.opacity, 1.0, "no in-between frames");
        assert!(!moving);
    }

    #[test]
    fn motion_off_ends_the_exit_at_once() {
        let ctx = Context::default();
        let settings = mareader_settings::MotionSettings {
            enabled: false,
            ..Default::default()
        };
        motion::set(&ctx, &settings, false);
        let id = Id::unique("engine-off-leave");
        leave(&ctx, id, Effect::FadeOut { secs: 0.2 });
        assert!(finished(&ctx, id), "the subject may go at once");
    }

    #[test]
    fn a_moved_rect_follows_the_offset_and_the_scale() {
        let rect = Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 40.0));
        let frame = Frame {
            offset: [10.0, 0.0],
            scale: [2.0, 2.0],
            ..Frame::IDENTITY
        };
        let moved = moved(rect, frame);
        assert_eq!(moved.size(), Vec2::new(200.0, 80.0));
        assert_eq!(moved.center().x, 60.0);
    }

    #[test]
    fn a_faded_colour_loses_its_opacity() {
        let colour = Color32::from_rgb(200, 100, 50);
        let frame = Frame {
            opacity: 0.5,
            ..Frame::IDENTITY
        };
        let faded = faded(colour, frame);
        assert_eq!(faded.a(), 128);
    }

    #[test]
    fn a_follower_glides_and_settles() {
        let ctx = Context::default();
        let id = Id::unique("engine-follow");
        assert_eq!(follow(&ctx, id, 0.0, 0.2), 0.0);
        assert_eq!(
            follow(&ctx, id, 10.0, 0.2),
            0.0,
            "it starts from where it was"
        );
    }

    /// The follower's value at `time`, with the target it is given.
    fn chase(ctx: &Context, id: Id, time: f64, target: f32) -> f32 {
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut out = 0.0;
        let mut full = ctx.run_ui(input, |ui| {
            out = follow(ui.ctx(), id, target, 0.4);
        });
        full.textures_delta.clear();
        out
    }

    #[test]
    fn a_follower_can_be_aimed_somewhere_else_mid_flight() {
        let ctx = Context::default();
        let id = Id::unique("engine-retarget");
        assert_eq!(chase(&ctx, id, 0.0, 0.0), 0.0);
        assert_eq!(chase(&ctx, id, 0.2, 10.0), 0.0, "the move begins now");
        let moving = chase(&ctx, id, 0.3, 10.0);
        assert!(moving > 0.0 && moving < 10.0, "it is on its way: {moving}");
    }

    #[test]
    fn a_new_aim_never_jumps_the_value() {
        let ctx = Context::default();
        let id = Id::unique("engine-aim");
        let _ = chase(&ctx, id, 0.0, 0.0);
        let _ = chase(&ctx, id, 0.2, 10.0);
        let before = chase(&ctx, id, 0.3, 10.0);
        let after = chase(&ctx, id, 0.3, -10.0);
        assert!(
            (after - before).abs() < 1e-3,
            "a new aim continues from where it was: {before} then {after}"
        );
    }

    /// The bool envelope at `time`, aimed at `target` over a fixed span.
    fn bool_chase(ctx: &Context, id: Id, time: f64, target: bool) -> f32 {
        let input = egui::RawInput {
            time: Some(time),
            ..Default::default()
        };
        let mut out = 0.0;
        let mut full = ctx.run_ui(input, |ui| {
            out = follow_bool(ui.ctx(), id, target, 0.4);
        });
        full.textures_delta.clear();
        out
    }

    #[test]
    fn a_bool_follower_moves_on_the_frame_it_is_toggled() {
        let ctx = Context::default();
        let id = Id::unique("engine-bool-toggle");
        assert_eq!(bool_chase(&ctx, id, 0.0, false), 0.0, "first sight settles");
        let toggled = bool_chase(&ctx, id, 0.1, true);
        assert!(toggled > 0.0, "the toggle frame already moves: {toggled}");
        let mut last = toggled;
        for step in 1..=120 {
            last = bool_chase(&ctx, id, 0.1 + f64::from(step) / 60.0, true);
        }
        assert_eq!(last, 1.0, "it reaches the target a frame at a time");
    }

    #[test]
    fn a_bool_follower_with_motion_off_lands_at_once() {
        let ctx = Context::default();
        let settings = mareader_settings::MotionSettings {
            enabled: false,
            ..Default::default()
        };
        motion::set(&ctx, &settings, false);
        let id = Id::unique("engine-bool-off");
        assert_eq!(bool_chase(&ctx, id, 0.0, true), 1.0, "no in-between frames");
    }

    #[test]
    fn a_turned_subject_is_painted_as_a_turned_shape() {
        let shape = ChoreoShape::rect(Box2::new([0.0, 0.0], [40.0, 20.0]));
        let frame = Frame {
            rotation: std::f32::consts::FRAC_PI_4,
            ..Frame::IDENTITY
        };
        let corners = ChoreoSubject::new(shape).posed(frame).corners;
        let (top, right) = (corners[0], corners[1]);
        assert!(
            (right[0] - top[0]).abs() > 1e-3 && (right[1] - top[1]).abs() > 1e-3,
            "the top edge leans: {top:?} to {right:?}"
        );
    }

    #[test]
    fn an_untouched_subject_is_painted_as_it_sits() {
        let shape = ChoreoShape::rect(Box2::new([0.0, 0.0], [40.0, 20.0]));
        let corners = ChoreoSubject::new(shape).posed(Frame::IDENTITY).corners;
        let (top, right) = (corners[0], corners[1]);
        assert!((right[1] - top[1]).abs() < 1e-4, "the top edge is flat");
    }
}
