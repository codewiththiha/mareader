//! Animated job-progress ring used by activity stacks.
//!
//! It shows progress, queued state, failure, or completion; folded stacks
//! aggregate jobs into one status ring.

use egui::{Align2, Color32, Context, Id, Painter, Pos2, Rect, Shape, Stroke, Vec2, vec2};

use crate::shared::engine;
use crate::theme::{self, Tokens};
use crate::{glow, motion};

/// The side the ring's measures are drawn for; others scale to it.
pub const SIDE: f32 = 30.0;
/// Seconds the fill eases to a new step; one breath at its head.
const EASE: f32 = 0.45;
const BREATH: f64 = 1.6;
/// Seconds a ring of unknown share takes to go round.
const TURN: f64 = 1.2;

/// What a ring shows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Look {
    Queued,
    /// At work, with the share done when it is known.
    Busy(Option<f32>),
    /// Held partway, with the share done when it is known.
    Paused(Option<f32>),
    Failed,
    Done,
}

/// How a folded stack's jobs stand, newest news first.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mood {
    /// Some still at work: the ring wears the panes' glow.
    Working,
    /// Some still at work, newest a download: the theme colour.
    Downloading,
    /// One just failed: red while its line stays.
    Failed,
    /// All done: green.
    Done,
}

/// `made`, eased from where `id` last stood, so each step glides.
pub fn eased(ctx: &Context, id: Id, made: f32) -> f32 {
    engine::follow_linear(ctx, id, made.clamp(0.0, 1.0), motion::secs(ctx, EASE))
}

/// A slow breath, 0 to 1, saying work goes on; still where motion is reduced.
pub fn pulse(ctx: &Context) -> f32 {
    if motion::reduced(ctx) || !motion::enabled(ctx) {
        return 0.6;
    }
    motion::frame_within(ctx, 1.0 / 30.0);
    let now = ctx.input(|i| i.time);
    (0.5 - 0.5 * (now * std::f64::consts::TAU / BREATH).cos()) as f32
}

/// The ring centred in `cell`, a square; `id` keeps its fill easing. An
/// AI job wears the glow's gradient as its one ring; a download, the
/// theme colour. Never both at once.
pub fn paint(
    ctx: &Context,
    painter: &Painter,
    (cell, id): (Rect, Id),
    look: Look,
    alpha: f32,
    ai: bool,
) {
    let t = Tokens::get(ctx);
    let fade = |c: egui::Color32| c.gamma_multiply(alpha);
    let k = cell.height() / SIDE;
    let (c, r) = (cell.center(), 8.0 * k);
    let line = Stroke::new(2.5 * k, fade(t.accent));
    if look == Look::Failed {
        painter.circle_filled(c, 5.0 * k, fade(t.danger));
        return;
    }
    painter.circle_stroke(c, r, Stroke::new(line.width, fade(t.track)));
    let glow = |at: Pos2, share: f32| {
        let head = match ai {
            true => glow::tint(ctx, &t, share),
            false => t.accent,
        };
        let soft = head
            .gamma_multiply(alpha)
            .gamma_multiply(0.35 + 0.65 * pulse(ctx));
        painter.circle_filled(at, line.width * 0.9, soft);
    };
    match look {
        Look::Queued => glow(c - vec2(0.0, r), 0.0),
        Look::Busy(Some(made)) => {
            let span = eased(ctx, id, made) * std::f32::consts::TAU;
            match ai {
                true => arc_grad(ctx, painter, (c, r), (0.0, span), line.width, alpha),
                false => arc(painter, (c, r), (0.0, span), line),
            }
            glow(
                c + r * Vec2::angled(span - std::f32::consts::FRAC_PI_2),
                span / std::f32::consts::TAU,
            );
        }
        Look::Busy(None) => {
            let from = turn(ctx) * std::f32::consts::TAU;
            match ai {
                true => arc_grad(
                    ctx,
                    painter,
                    (c, r),
                    (from, std::f32::consts::FRAC_PI_2),
                    line.width,
                    alpha,
                ),
                false => arc(painter, (c, r), (from, std::f32::consts::FRAC_PI_2), line),
            }
        }
        Look::Paused(made) => {
            if let Some(made) = made {
                let span = eased(ctx, id, made) * std::f32::consts::TAU;
                let dim = Stroke::new(line.width, fade(t.muted));
                arc(painter, (c, r), (0.0, span), dim);
            }
            let bar = |dx: f32| {
                let at = c + vec2(dx * k, 0.0);
                painter.line_segment(
                    [at - vec2(0.0, 3.5 * k), at + vec2(0.0, 3.5 * k)],
                    Stroke::new(2.0 * k, fade(t.muted)),
                );
            };
            bar(-2.2);
            bar(2.2);
        }
        Look::Done => match ai {
            true => {
                arc_grad(
                    ctx,
                    painter,
                    (c, r),
                    (0.0, std::f32::consts::TAU),
                    line.width,
                    alpha,
                );
                tick(painter, (c, k), fade(t.ink));
            }
            false => {
                arc(painter, (c, r), (0.0, std::f32::consts::TAU), line);
                tick(painter, (c, k), fade(t.accent));
            }
        },
        Look::Failed => {}
    }
}

/// The folded stack's ring in `cell`: `n` jobs, coloured by `mood`; a
/// single job done holds a tick.
pub fn tally(ctx: &Context, painter: &Painter, cell: Rect, (mood, n): (Mood, usize), alpha: f32) {
    let t = Tokens::get(ctx);
    let fade = |c: Color32| c.gamma_multiply(alpha);
    let k = cell.height() / SIDE;
    let (c, r, width) = (cell.center(), 9.0 * k, 1.6 * k);
    let ink = match mood {
        Mood::Working => t.ink,
        Mood::Downloading => t.accent,
        Mood::Failed => t.danger,
        Mood::Done => theme::color(t.toast.info.mark),
    };
    if mood == Mood::Working {
        rainbow(ctx, painter, (c, r, width), alpha);
    } else {
        painter.circle_stroke(c, r, Stroke::new(width, fade(ink)));
    }
    if mood == Mood::Done && n == 1 {
        tick(painter, (c, k), fade(ink));
        return;
    }
    let font = crate::toast::island_font(ctx, 11.0 * k);
    painter.text(c, Align2::CENTER_CENTER, n.to_string(), font, fade(ink));
}

/// A ring round `c` in the glow's colours, turning as a pane's does.
fn rainbow(ctx: &Context, painter: &Painter, (c, r, width): (Pos2, f32, f32), alpha: f32) {
    let t = Tokens::get(ctx);
    let steps = 48;
    let at = |i: usize| c + r * motion::unit(std::f32::consts::TAU * i as f32 / steps as f32);
    for i in 0..steps {
        let share = (i as f32 + 0.5) / steps as f32;
        let hue = glow::tint(ctx, &t, share).gamma_multiply(alpha);
        painter.line_segment([at(i), at(i + 1)], Stroke::new(width, hue));
    }
    if motion::enabled(ctx) {
        motion::frame_within(ctx, 1.0 / 30.0);
    }
}

/// An arc of the glow's gradient, each step in the hue of its place round
/// the ring, so it stands with the folded ring's colours.
fn arc_grad(
    ctx: &Context,
    painter: &Painter,
    (c, r): (Pos2, f32),
    (from, span): (f32, f32),
    width: f32,
    alpha: f32,
) {
    let t = Tokens::get(ctx);
    let steps = ((span / std::f32::consts::TAU) * 48.0).ceil().max(1.0) as usize;
    let at = |a: f32| c + r * motion::unit(a - std::f32::consts::FRAC_PI_2);
    for i in 0..steps {
        let a0 = from + span * i as f32 / steps as f32;
        let a1 = from + span * (i as f32 + 1.0) / steps as f32;
        let mid = (a0 + a1) / 2.0 - std::f32::consts::FRAC_PI_2;
        let share = mid.rem_euclid(std::f32::consts::TAU) / std::f32::consts::TAU;
        let hue = glow::tint(ctx, &t, share).gamma_multiply(alpha);
        painter.line_segment([at(a0), at(a1)], Stroke::new(width, hue));
    }
    if motion::enabled(ctx) {
        motion::frame_within(ctx, 1.0 / 30.0);
    }
}

/// The tick of a job done, centred at `c`, scaled by `k`.
fn tick(painter: &Painter, (c, k): (Pos2, f32), ink: Color32) {
    let marks = [vec2(-3.5, 0.0), vec2(-1.0, 2.5), vec2(3.5, -2.5)];
    let points = marks.map(|v| c + v * k);
    let stroke = Stroke::new(2.0 * k, ink);
    painter.line_segment([points[0], points[1]], stroke);
    painter.line_segment([points[1], points[2]], stroke);
}

/// How far round a ring of unknown share is, 0 to 1.
fn turn(ctx: &Context) -> f32 {
    if motion::reduced(ctx) || !motion::enabled(ctx) {
        return 0.0;
    }
    motion::frame_within(ctx, 1.0 / 30.0);
    let now = ctx.input(|i| i.time);
    ((now / TURN).fract()) as f32
}

/// An arc of `span` radians from `from`, starting at the top.
fn arc(painter: &Painter, (c, r): (Pos2, f32), (from, span): (f32, f32), stroke: Stroke) {
    let steps = 40;
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = from - std::f32::consts::FRAC_PI_2 + span * i as f32 / steps as f32;
        points.push(c + r * motion::unit(a));
    }
    painter.add(Shape::line(points, stroke));
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::Harness;
    use std::cell::Cell;
    use std::rc::Rc;

    fn pulsed(reduced: bool) -> (f32, std::time::Duration) {
        let value = Rc::new(Cell::new(0.0));
        let seen = value.clone();
        let mut harness = Harness::new_ui(move |ui| {
            motion::set(
                ui.ctx(),
                &mareader_settings::MotionSettings::default(),
                reduced,
            );
            seen.set(pulse(ui.ctx()));
        });
        harness.run_steps(3);
        let delay = harness
            .output()
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map_or(std::time::Duration::MAX, |view| view.repaint_delay);
        (value.get(), delay)
    }

    #[test]
    fn the_pulse_rests_when_motion_is_reduced() {
        let (value, delay) = pulsed(true);
        assert_eq!(value, 0.6);
        assert_eq!(delay, std::time::Duration::MAX, "no frame is demanded");
    }

    #[test]
    fn the_pulse_paces_its_frames_when_motion_is_on() {
        let (_, delay) = pulsed(false);
        assert!(delay >= std::time::Duration::from_millis(25), "{delay:?}");
        assert!(delay < std::time::Duration::from_secs(1), "{delay:?}");
    }
}
