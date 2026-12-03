//! `egui` driver for `mareader_appearance` keyframe stages.
//!
//! Presence lives in `ctx.data` keyed by surface; this module binds motion
//! settings, frame wakes, and layer transforms to a stage's intro and outro.

use egui::emath::TSTransform;
use egui::{Context, Id, Pos2, Ui, vec2};
use mareader_appearance::{Frame, Presence, PresencePhase, Stage};

use crate::motion;

/// Idle drift wakes at 30 Hz to keep the resting frames light.
const IDLE_STEP_SECS: f32 = 1.0 / 30.0;

/// Opens (or continues) `id`'s stage and samples the pose for this frame.
///
/// `fresh` restarts the intro — a new subject arrived on the same surface.
pub fn open<T>(ctx: &Context, id: Id, stage: &Stage, now: f64, fresh: bool, value: T) -> Frame
where
    T: Clone + Send + Sync + 'static,
{
    let reduced = !motion::enabled(ctx);
    let (frame, phase) = ctx.data_mut(|d| {
        let mut p = d
            .get_temp::<Presence<T>>(id)
            .unwrap_or_else(|| Presence::new(stage.clone()));
        if fresh || !p.is_live() || p.phase() == PresencePhase::Exiting {
            p.set_stage(stage.clone());
            p.set_reduced(reduced);
            p.begin(now, value);
        } else {
            p.set_reduced(reduced);
            p.keep(value);
        }
        p.tick(now);
        let phase = p.phase();
        let frame = p.frame(now);
        d.insert_temp(id, p);
        (frame, phase)
    });
    if phase == PresencePhase::Entering {
        ctx.request_repaint();
    } else if phase == PresencePhase::Open && stage.idle.is_some() {
        ctx.request_repaint_after_secs(IDLE_STEP_SECS);
    }
    frame
}

/// Ticks `id`'s outro now that its state is gone.
///
/// Returns the pose and the held state to paint with, `None` once finished
/// — or when nothing ever opened, so callers can paint nothing at all.
pub fn ending<T>(ctx: &Context, id: Id, now: f64) -> Option<(Frame, T)>
where
    T: Clone + Send + Sync + 'static,
{
    let reduced = !motion::enabled(ctx);
    let mut out = None;
    let mut exiting = false;
    ctx.data_mut(|d| {
        let Some(mut p) = d.get_temp::<Presence<T>>(id) else {
            return;
        };
        if !p.is_live() {
            p.reset();
            d.insert_temp(id, p);
            return;
        }
        p.set_reduced(reduced);
        p.end(now);
        p.tick(now);
        if p.phase() == PresencePhase::Exiting {
            exiting = true;
            if let Some(held) = p.held() {
                out = Some((p.frame(now), held.clone()));
            }
        }
        if p.phase() == PresencePhase::Done {
            p.reset();
        }
        d.insert_temp(id, p);
    });
    if exiting {
        ctx.request_repaint();
    }
    out
}

/// Fades `ui`'s subtree and transforms its whole layer about `anchor`.
///
/// Consumers flip authored offsets before calling so motion always travels
/// toward the anchor regardless of the side the surface rests on.
pub fn apply(ui: &mut Ui, frame: &Frame, anchor: Pos2) {
    ui.multiply_opacity(frame.alpha.clamp(0.0, 1.0));
    let [ox, oy] = frame.offset;
    let [sx, sy] = frame.scale;
    let ts = TSTransform::from_translation(vec2(anchor.x + ox, anchor.y + oy))
        * TSTransform::from_scaling(vec2(sx, sy))
        * TSTransform::from_translation(vec2(-anchor.x, -anchor.y));
    ui.ctx().set_transform_layer(ui.layer_id(), ts);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mareader_appearance::Timeline;

    #[test]
    fn a_stage_fades_in_holds_and_tucks_away_once_its_state_is_gone() {
        let ctx = Context::default();
        let id = Id::new("stage-test");
        let stage = Stage::new()
            .intro(Timeline::fade_in(0.2))
            .outro(Timeline::fade_out(0.1));
        let mut t = 1.0;
        let frame = |time: f64, closing: bool| -> (f32, bool) {
            let raw = egui::RawInput {
                time: Some(time),
                ..Default::default()
            };
            let mut alpha = 1.0;
            let mut done = false;
            let mut full = ctx.run_ui(raw, |ui| {
                if closing {
                    match ending::<()>(ui.ctx(), id, time) {
                        Some((frame, ())) => alpha = frame.alpha,
                        None => done = true,
                    }
                } else {
                    alpha = open(ui.ctx(), id, &stage, time, false, ()).alpha;
                }
            });
            full.textures_delta.clear();
            (alpha, done)
        };
        let (first, _) = frame(t, false);
        assert_eq!(first, 0.0, "the intro opens invisible");
        t += 0.1;
        let (mid, _) = frame(t, false);
        assert!(mid > 0.0 && mid < 1.0, "mid-fade: {mid}");
        t += 0.2;
        let (rest, _) = frame(t, false);
        assert_eq!(rest, 1.0, "the stage holds solid");
        t += 0.1;
        let (out_first, done) = frame(t, true);
        assert_eq!(out_first, 1.0, "the outro opens where the pose stood");
        assert!(!done);
        t += 0.05;
        let (out_mid, _) = frame(t, true);
        assert!(out_mid > 0.0 && out_mid < 1.0, "fades out: {out_mid}");
        t += 0.06;
        let (_, done) = frame(t, true);
        assert!(done, "the outro finishes and drops its state");
        let (_, done_again) = frame(t + 0.1, true);
        assert!(done_again, "stays finished");
    }
}
