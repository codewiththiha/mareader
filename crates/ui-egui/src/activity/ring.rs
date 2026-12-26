//! Animated job-progress ring used by activity stacks.
//!
//! It shows progress, queued state, failure, or completion; folded stacks
//! aggregate jobs into one status ring.

use egui::{Align2, Color32, Context, Id, Painter, Pos2, Rect, Shape, Stroke, vec2};

use crate::shared::engine;
use crate::theme::{self, Tokens};
use crate::{glow, motion};

/// The side the ring's measures are drawn for; others scale to it.
pub const SIDE: f32 = 30.0;
/// Seconds the fill eases to a new step; one breath at its head.
const EASE: f32 = 0.45;
const BREATH: f64 = 1.6;
/// Seconds a downloading spinner takes to go round.
const TURN: f64 = 2.4;
/// Seconds an AI spinner takes: unhurried, so its colours read as calm.
const TURN_AI: f64 = 3.6;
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
    let (c, r) = (cell.center(), 9.0 * k);
    let line = Stroke::new(2.2 * k, fade(t.accent));
    if look == Look::Failed {
        painter.circle_filled(c, 5.0 * k, fade(t.danger));
        return;
    }
    let track = Stroke::new(line.width, fade(t.track).gamma_multiply(0.75));
    painter.circle_stroke(c, r, track);
    match look {
        Look::Queued => {
            let head = match ai {
                true => glow::tint(ctx, &t, 0.3),
                false => t.accent,
            };
            let soft = head
                .gamma_multiply(alpha)
                .gamma_multiply(0.35 + 0.65 * pulse(ctx));
            painter.circle_filled(c - vec2(0.0, r), line.width * 0.9, soft);
        }
        Look::Busy(Some(made)) => {
            // Measured work: solid from twelve, exact share, no fading tail.
            let span = eased(ctx, id, made) * std::f32::consts::TAU;
            match ai {
                true => {
                    let range = (span / std::f32::consts::TAU).clamp(0.5, 1.0);
                    arc_grad(
                        ctx,
                        painter,
                        (c, r),
                        (0.0, span),
                        line.width,
                        alpha,
                        range,
                        0.0,
                        false,
                    );
                }
                false => arc(painter, (c, r), (0.0, span), line),
            }
        }
        Look::Busy(None) => {
            // Unmeasured work: a short arc turning calmly, tail fading gently.
            let quarter = std::f32::consts::FRAC_PI_2;
            let from = turn(
                ctx,
                match ai {
                    true => TURN_AI,
                    false => TURN,
                },
            ) * std::f32::consts::TAU;
            match ai {
                true => arc_grad(
                    ctx,
                    painter,
                    (c, r),
                    (from, quarter),
                    line.width,
                    alpha,
                    0.75,
                    turn(ctx, 9.0),
                    true,
                ),
                false => arc_fade(painter, (c, r), (from, quarter), line),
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
                let full = std::f32::consts::TAU;
                arc_grad(
                    ctx,
                    painter,
                    (c, r),
                    (0.0, full),
                    line.width,
                    alpha,
                    1.0,
                    0.0,
                    false,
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

/// The folded count as shown: capped, so the badge never sprawls.
pub fn badge_label(n: usize) -> String {
    if n >= 100 {
        "99+".to_owned()
    } else {
        n.to_string()
    }
}

/// The folded stack's ring in `cell`: `n` jobs, coloured by `mood`; a
/// single job done holds a tick. The cell is a circle for one digit and
/// a capsule past it, the ring tracing its perimeter either way.
pub fn tally(ctx: &Context, painter: &Painter, cell: Rect, (mood, n): (Mood, usize), alpha: f32) {
    let t = Tokens::get(ctx);
    let fade = |c: Color32| c.gamma_multiply(alpha);
    let k = cell.height() / SIDE;
    let (c, r, width) = (cell.center(), 10.8 * k, 1.6 * k);
    let straight = ((cell.width() - SIDE * k) / 2.0).max(0.0);
    let ink = match mood {
        Mood::Working => t.ink,
        Mood::Downloading => t.accent,
        Mood::Failed => t.danger,
        Mood::Done => theme::color(t.toast.info.mark),
    };
    match mood {
        Mood::Working => rainbow(ctx, painter, (c, r, straight, width), alpha),
        _ => {
            let mut pts = stadium(c, r, straight);
            if let Some(first) = pts.first().copied() {
                pts.push(first);
            }
            painter.add(Shape::line(pts, Stroke::new(width, fade(ink))));
        }
    }
    if mood == Mood::Done && n == 1 {
        tick(painter, (c, k), fade(ink));
        return;
    }
    let font = crate::toast::island_font(ctx, 11.0 * k);
    painter.text(c, Align2::CENTER_CENTER, badge_label(n), font, fade(ink));
}

/// The points of a stadium traced clockwise from its top edge: two
/// straights and two semicircles, `r` the ring's radius and `s` half the
/// straight's length.
fn stadium(c: Pos2, r: f32, s: f32) -> Vec<Pos2> {
    let mut pts = Vec::with_capacity(56);
    let (edge, arc) = (6, 22);
    for i in 0..edge {
        let f = i as f32 / edge as f32;
        pts.push(egui::pos2(c.x - s + 2.0 * s * f, c.y - r));
    }
    for i in 0..arc {
        let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / arc as f32;
        pts.push(c + vec2(s, 0.0) + r * motion::unit(a));
    }
    for i in 0..edge {
        let f = i as f32 / edge as f32;
        pts.push(egui::pos2(c.x + s - 2.0 * s * f, c.y + r));
    }
    for i in 0..arc {
        let a = std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * i as f32 / arc as f32;
        pts.push(c + vec2(-s, 0.0) + r * motion::unit(a));
    }
    pts
}

/// The stadium in the glow's colours, turning as a pane's does.
fn rainbow(ctx: &Context, painter: &Painter, (c, r, s, width): (Pos2, f32, f32, f32), alpha: f32) {
    let t = Tokens::get(ctx);
    let pts = stadium(c, r, s);
    let n = pts.len();
    for i in 0..n {
        let share = (i as f32 + 0.5) / n as f32;
        let hue = glow::tint(ctx, &t, share).gamma_multiply(alpha);
        painter.line_segment([pts[i], pts[(i + 1) % n]], Stroke::new(width, hue));
    }
    if motion::enabled(ctx) {
        motion::frame_within(ctx, 1.0 / 30.0);
    }
}

/// An arc of the glow's gradient spread along the arc itself: `range`
/// of the spectrum from `phase`, so even a short arc carries many hues
/// and never settles on one. Its tail may fade, for a turning arc.
#[allow(clippy::too_many_arguments)]
fn arc_grad(
    ctx: &Context,
    painter: &Painter,
    (c, r): (Pos2, f32),
    (from, span): (f32, f32),
    width: f32,
    alpha: f32,
    range: f32,
    phase: f32,
    fade_tail: bool,
) {
    let t = Tokens::get(ctx);
    let level = |f: f32| match fade_tail {
        true => 0.15 + 0.85 * f,
        false => 1.0,
    };
    let hue = |f: f32| {
        let share = (phase + f * range).rem_euclid(1.0);
        glow::tint(ctx, &t, share).gamma_multiply(alpha * level(f))
    };
    let steps = ((span / std::f32::consts::TAU) * 72.0).ceil().max(12.0) as usize;
    let at = |a: f32| c + r * motion::unit(a - std::f32::consts::FRAC_PI_2);
    for i in 0..steps {
        let f = (i as f32 + 0.5) / steps as f32;
        let a0 = from + span * i as f32 / steps as f32;
        let a1 = from + span * (i as f32 + 1.0) / steps as f32;
        painter.line_segment([at(a0), at(a1)], Stroke::new(width, hue(f)));
    }
    painter.circle_filled(at(from), width / 2.0, hue(0.0));
    painter.circle_filled(at(from + span), width / 2.0, hue(1.0));
    if motion::enabled(ctx) {
        motion::frame_within(ctx, 1.0 / 30.0);
    }
}

/// A turning arc in one colour, its tail fading gently away.
fn arc_fade(painter: &Painter, (c, r): (Pos2, f32), (from, span): (f32, f32), stroke: Stroke) {
    let steps = ((span / std::f32::consts::TAU) * 72.0).ceil().max(12.0) as usize;
    let level = |f: f32| 0.15 + 0.85 * f;
    let at = |a: f32| c + r * motion::unit(a - std::f32::consts::FRAC_PI_2);
    for i in 0..steps {
        let f = (i as f32 + 0.5) / steps as f32;
        let a0 = from + span * i as f32 / steps as f32;
        let a1 = from + span * (i as f32 + 1.0) / steps as f32;
        let ink = Stroke::new(stroke.width, stroke.color.gamma_multiply(level(f)));
        painter.line_segment([at(a0), at(a1)], ink);
    }
    let cap = |a: f32, f: f32| {
        let ink = stroke.color.gamma_multiply(level(f));
        painter.circle_filled(at(a), stroke.width / 2.0, ink);
    };
    cap(from, 0.0);
    cap(from + span, 1.0);
}

/// The tick of a job done, centred at `c`, scaled by `k`.
fn tick(painter: &Painter, (c, k): (Pos2, f32), ink: Color32) {
    let marks = [vec2(-3.5, 0.0), vec2(-1.0, 2.5), vec2(3.5, -2.5)];
    let points = marks.map(|v| c + v * k);
    let stroke = Stroke::new(2.0 * k, ink);
    painter.line_segment([points[0], points[1]], stroke);
    painter.line_segment([points[1], points[2]], stroke);
}

/// How far round a ring of unknown share is, 0 to 1, one turn per `secs`.
fn turn(ctx: &Context, secs: f64) -> f32 {
    if motion::reduced(ctx) || !motion::enabled(ctx) {
        return 0.0;
    }
    motion::frame_within(ctx, 1.0 / 30.0);
    let now = ctx.input(|i| i.time);
    ((now / secs).fract()) as f32
}

/// An arc of `span` radians from `from`, starting at the top, its ends
/// rounded so no cut ever shows.
fn arc(painter: &Painter, (c, r): (Pos2, f32), (from, span): (f32, f32), stroke: Stroke) {
    let steps = 64;
    let mut points = Vec::with_capacity(steps + 1);
    for i in 0..=steps {
        let a = from - std::f32::consts::FRAC_PI_2 + span * i as f32 / steps as f32;
        points.push(c + r * motion::unit(a));
    }
    painter.add(Shape::line(points.clone(), stroke));
    for at in [points[0], points[steps]] {
        painter.circle_filled(at, stroke.width / 2.0, stroke.color);
    }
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
    fn the_folded_label_caps_at_99_plus() {
        assert_eq!(badge_label(1), "1");
        assert_eq!(badge_label(12), "12");
        assert_eq!(badge_label(100), "99+");
        assert_eq!(badge_label(250), "99+");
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
