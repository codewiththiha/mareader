//! The AI glow: rainbow light flaring round any outline while the AI works.

// One small mesh per outline; frames come only as fast as colours move.

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

use egui::{Color32, Context, Id, Painter, Pos2, Rect, Shape, Vec2, pos2};

use mareader_appearance::GlowPalette;
use mareader_choreo::Wave;

use crate::motion;
use crate::shared::engine;
use crate::theme::Tokens;

mod mesh;
pub(crate) mod outline;

/// How the glow shows this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glow {
    /// 0 hidden to 1 full, as it fades in and out.
    pub strength: f32,
    /// 0 a travelling arc to 1 the whole ring lit, as the work finishes.
    pub whole: f32,
}

/// The most the light reaches past its outline, in points.
const REACH: f32 = 18.0;
/// Rings of light outward, as shares of the reach, and how bright each is.
const FALLOFF: [(f32, f32); 6] = [
    (0.0, 1.0),
    (0.15, 0.86),
    (0.35, 0.56),
    (0.6, 0.26),
    (0.82, 0.08),
    (1.0, 0.0),
];
/// Seconds a finished glow fades over, and its arc opens into a ring.
const FADE: f32 = 0.7;
const OPEN: f32 = 0.3;
/// Points a second the arc travels, its laps kept between these seconds.
const PACE: f32 = 140.0;
const LAP: (f32, f32) = (2.2, 4.0);
/// How much the arc speeds up and slows down within a lap.
const EASE: f32 = 0.3;
/// The most a frame may move the arc, in points.
const STEP: f32 = 1.5;
/// Seconds a breath takes with reduced motion, which holds the colours still.
const BREATH: f64 = 2.0;

/// How far the glow reaches outside `rect`.
pub fn spill(rect: Rect) -> f32 {
    reach(rect)
}

fn reach(rect: Rect) -> f32 {
    (rect.width().min(rect.height()) * 0.55).clamp(4.0, REACH)
}

/// The glow of something working, kept by `id`: it flares into a ring and fades
/// once the work ends. None while nothing shows.
pub fn state(ctx: &Context, id: Id, working: bool) -> Option<Glow> {
    let strength = engine::follow_bool(ctx, id, working, FADE);
    let whole = engine::follow_bool(ctx, id.with("whole"), !working, OPEN);
    (strength > 0.0).then_some(Glow { strength, whole })
}

/// The travel clock pauses in focus and resumes without a jump on retry.
#[derive(Clone, Copy)]
pub(crate) struct Clock {
    pub(crate) travel: f64,
    last: f64,
    working: bool,
}

impl Clock {
    pub(crate) fn new(now: f64, working: bool) -> Self {
        Self {
            travel: now,
            last: now,
            working,
        }
    }

    pub(crate) fn advance(&mut self, now: f64, working: bool) {
        if self.working {
            self.travel += (now - self.last).max(0.0);
        }
        self.last = now;
        self.working = working;
    }
}

/// A retained glow opens into focus, then uses the usual exit on close.
pub(crate) fn retained_state(ctx: &Context, id: Id, working: bool, focused: bool) -> Option<Glow> {
    let active = working || focused;
    let mut glow = state(ctx, id, active)?;
    let key = id.with("focus-whole");
    let whole = engine::follow_bool(ctx, key, focused || !active, OPEN);
    glow.whole = glow.whole.max(whole);
    Some(glow)
}

/// An outline to be lit by the shared flare renderer.
pub struct Outline<'a>(OutlineKind<'a>);

enum OutlineKind<'a> {
    Rect {
        rect: Rect,
        reach: Option<f32>,
    },
    Path {
        points: &'a [Pos2],
        reference: Rect,
        caches: &'a mut Vec<outline::Cache>,
        key: (usize, usize),
        travel: f64,
        reach_scale: f32,
    },
}

impl From<Rect> for Outline<'_> {
    fn from(rect: Rect) -> Self {
        Self(OutlineKind::Rect { rect, reach: None })
    }
}

impl<'a> Outline<'a> {
    pub(crate) fn path(
        points: &'a [Pos2],
        reference: Rect,
        caches: &'a mut Vec<outline::Cache>,
        key: (usize, usize),
        travel: f64,
        reach_scale: f32,
    ) -> Self {
        Self(OutlineKind::Path {
            points,
            reference,
            caches,
            key,
            travel,
            reach_scale,
        })
    }
}

/// Paints the same flare around a rectangle or an irregular closed outline.
/// The radius applies to rectangles; a path supplies its own corners.
pub fn paint<'a>(
    ctx: &Context,
    painter: &Painter,
    tokens: &Tokens,
    outline: impl Into<Outline<'a>>,
    radius: f32,
    glow: Glow,
) -> bool {
    paint_inner(ctx, painter, tokens, outline.into(), radius, glow, None)
}

/// How a recall's word ring is lit this frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RingLook {
    /// 0 dark to 1 full.
    pub strength: f32,
    /// Seconds of turning: held still, the colours keep where they stopped.
    pub travel: f64,
    /// 0 the AI's rainbow, 1 `colour` alone, and each share between.
    pub mix: f32,
    /// The colour `mix` moves towards.
    pub colour: Color32,
}

/// The lit share and floor a recall's ring keeps: a bold half-lit band, so a
/// word's ring reads at a glance where a card's flare reads as light.
const RING_SPAN: f32 = 0.5;
const RING_FLOOR: f32 = 0.42;

/// Paints the ring a reactive recall leaves on its word.
///
/// The AI glow's own mesh and palette, taken to `colour` by `mix`, so a
/// finished check stops where it turned and a verdict blends into red.
pub(crate) fn paint_ring(
    ctx: &Context,
    painter: &Painter,
    tokens: &Tokens,
    rect: Rect,
    radius: f32,
    ring: RingLook,
) -> bool {
    let strength = ring.strength.clamp(0.0, 1.0);
    if strength <= 0.005 {
        return false;
    }
    let outline = ring_for(ctx, rect, radius, None);
    let mesh = &*outline;
    let lap = (mesh.length / PACE).clamp(LAP.0, LAP.1);
    let phase = (ring.travel / f64::from(lap)).rem_euclid(1.0) as f32;
    let (head, drift) = match motion::enabled(ctx) {
        true => (head(phase), drift(ring.travel)),
        false => (0.0, 0.0),
    };
    let light = Light::new(&tokens.glow).mixed(ring.colour, ring.mix);
    let look = Look {
        head,
        drift,
        strength: strength * light.strength,
        whole: 0.0,
        light,
        span: RING_SPAN,
        floor: RING_FLOOR,
    };
    painter.add(Shape::mesh(mesh.mesh(&look)));
    true
}

/// A moving single-colour flare for a reader destination, not an AI job.
pub(crate) fn paint_accent<'a>(
    ctx: &Context,
    painter: &Painter,
    tokens: &Tokens,
    outline: impl Into<Outline<'a>>,
    radius: f32,
    glow: Glow,
) -> bool {
    paint_accent_in(ctx, painter, tokens, outline, radius, glow, tokens.accent)
}

/// The same flare in `tint`'s colour: a right answer's green, in focus.
pub(crate) fn paint_accent_in<'a>(
    ctx: &Context,
    painter: &Painter,
    tokens: &Tokens,
    outline: impl Into<Outline<'a>>,
    radius: f32,
    glow: Glow,
    tint: Color32,
) -> bool {
    paint_inner(
        ctx,
        painter,
        tokens,
        outline.into(),
        radius,
        glow,
        Some(tint),
    )
}

fn paint_inner(
    ctx: &Context,
    painter: &Painter,
    tokens: &Tokens,
    outline: Outline<'_>,
    radius: f32,
    glow: Glow,
    accent: Option<Color32>,
) -> bool {
    let make_look = |length, time| {
        let mut look = look_at(ctx, tokens, glow, length, time);
        if let Some(c) = accent {
            let rgb = [c.r(), c.g(), c.b()].map(|v| f32::from(v) / 255.0);
            look.light = Light {
                hues: [rgb; 4],
                add: 0.0,
                strength: 1.0,
            };
            look.strength = glow.strength;
            (look.span, look.floor) = Look::span_of(length, true);
            if !motion::enabled(ctx) {
                look.head = 0.125;
                look.drift = 0.0;
            }
        }
        look
    };
    let (mesh, length) = match outline.0 {
        OutlineKind::Rect { rect, reach } => {
            let ring = ring_for(ctx, rect, radius, reach);
            let look = make_look(ring.length, ctx.input(|i| i.time));
            (ring.mesh(&look), ring.length)
        }
        OutlineKind::Path {
            points,
            reference,
            caches,
            key,
            travel,
            reach_scale,
        } => {
            let reach = reach(reference) * reach_scale;
            let visible = points
                .iter()
                .zip(points.iter().cycle().skip(1))
                .any(|(a, b)| {
                    Rect::from_two_pos(*a, *b)
                        .expand(reach)
                        .intersects(painter.clip_rect())
                });
            if !visible {
                return false;
            }
            let Some((origin, geometry)) = outline::cached(points, reach, caches, key) else {
                return false;
            };
            let look = make_look(geometry.length, travel);
            (mesh::path(geometry, origin, reach, &look), geometry.length)
        }
    };
    painter.add(Shape::mesh(mesh));
    if accent.is_none() {
        wake(ctx, length);
    } else if motion::enabled(ctx) && glow.whole < 1.0 {
        motion::frame_after(ctx);
    }
    true
}

fn look_at(ctx: &Context, tokens: &Tokens, glow: Glow, length: f32, travel_time: f64) -> Look {
    let lap = (length / PACE).clamp(LAP.0, LAP.1);
    let t = ctx.input(|i| i.time);
    let phase = (travel_time / f64::from(lap)).rem_euclid(1.0) as f32;
    let breath = Wave {
        amp: 0.25,
        rate_hz: 1.0 / BREATH,
        phase: 0.0,
        bias: 0.75,
        cosine: true,
    }
    .at(t);
    let light = Light::new(&tokens.glow);
    let span = Look::span_of(length, false);
    if motion::reduced(ctx) {
        return Look {
            head: 0.125,
            drift: 0.0,
            strength: glow.strength * breath,
            ..Look::new(light, glow, span)
        };
    }
    if !motion::enabled(ctx) {
        return Look {
            head: 0.125,
            drift: 0.0,
            strength: glow.strength,
            ..Look::new(light, glow, span)
        };
    }
    Look {
        head: head(phase),
        drift: drift(t),
        ..Look::new(light, glow, span)
    }
}

fn wake(ctx: &Context, length: f32) {
    count(ctx);
    if !motion::enabled(ctx) && !motion::reduced(ctx) {
        return;
    }
    if motion::reduced(ctx) {
        ctx.request_repaint_after_secs(1.0 / 15.0);
        return;
    }
    let lap = (length / PACE).clamp(LAP.0, LAP.1);
    let speed = length / lap * (1.0 + EASE);
    let wait = (STEP / speed).clamp(1.0 / 60.0, 1.0 / 24.0);
    ctx.request_repaint_after_secs(wait);
}

/// The arc's middle at `phase` of its lap, quick then slow.
fn head(phase: f32) -> f32 {
    let sway = Wave {
        amp: 1.0,
        rate_hz: 1.0,
        phase: 0.0,
        bias: 0.0,
        cosine: false,
    }
    .at(f64::from(phase));
    phase + EASE * sway / TAU
}

/// How far the colours have wandered by `t`, in turns of the palette.
fn drift(t: f64) -> f32 {
    let turn = (t * 0.04).rem_euclid(1.0) as f32;
    let wobble = Wave {
        amp: 0.05,
        rate_hz: 0.6 / f64::from(TAU),
        phase: 0.0,
        bias: 0.0,
        cosine: false,
    }
    .at(t);
    turn + wobble
}

/// The colour `share` of the way round a short glow now, as a pane's
/// glow wears it: the AI stack's folded ring matches the panes so.
pub fn tint(ctx: &Context, tokens: &Tokens, share: f32) -> Color32 {
    let light = Light::new(&tokens.glow);
    let t = ctx.input(|i| i.time);
    let phase = (t / f64::from(LAP.0)).rem_euclid(1.0) as f32;
    let (at, wander) = match motion::reduced(ctx) || !motion::enabled(ctx) {
        true => (0.0, 0.0),
        false => (head(phase), drift(t)),
    };
    let rgb = light.hue(wander + share - at);
    let [r, g, b] = rgb.map(|v| (v.clamp(0.0, 1.0) * 255.0).round() as u8);
    Color32::from_rgb(r, g, b)
}

/// Glows painted in the last whole pass, for tests.
pub fn shown(ctx: &Context) -> usize {
    let n: Option<Count> = ctx.data(|d| d.get_temp(count_id()));
    let last = ctx.cumulative_pass_nr().saturating_sub(1);
    n.filter(|c| c.pass >= last).map_or(0, |c| c.n)
}

#[derive(Clone, Copy, Default)]
struct Count {
    pass: u64,
    n: usize,
}

fn count_id() -> Id {
    Id::unique("ai-glow-count")
}

fn count(ctx: &Context) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|d| {
        let c: &mut Count = d.get_temp_mut_or_default(count_id());
        c.n = if c.pass == pass { c.n + 1 } else { 1 };
        c.pass = pass;
    });
}

/// Where the arc is this frame and how it is coloured.
struct Look {
    /// The arc's middle, as a share of the way round.
    head: f32,
    /// The colours' slow wander, in turns of the palette.
    drift: f32,
    strength: f32,
    whole: f32,
    light: Light,
    /// Share of the ring lit around the arc.
    span: f32,
    /// Least light the ring keeps away from the arc.
    floor: f32,
}

impl Look {
    fn new(light: Light, glow: Glow, (span, floor): (f32, f32)) -> Self {
        Self {
            head: 0.0,
            drift: 0.0,
            strength: glow.strength * light.strength,
            whole: glow.whole,
            light,
            span,
            floor,
        }
    }

    /// The lit share and floor a ring of `length` takes: short rings light
    /// all round, long ones carry a travelling arc, and an accent neither.
    fn span_of(length: f32, accent: bool) -> (f32, f32) {
        match accent {
            true => (0.22, 0.0),
            false => (
                (110.0 / length).clamp(0.25, 0.5),
                (1.0 - length / 220.0).clamp(0.12, 0.7),
            ),
        }
    }

    /// The colour and brightness `share` of the way round the ring.
    fn at(&self, share: f32) -> ([f32; 3], f32) {
        let (half, floor) = (self.span, self.floor);
        let laps = if half > 0.34 { 1.0 } else { 2.0 };
        let off = share - self.head;
        let d = ((off + 0.5).rem_euclid(1.0) - 0.5).abs();
        let lit = match d < half {
            true => (FRAC_PI_2 * d / half).cos().powi(2),
            false => 0.0,
        };
        let level = floor + (1.0 - floor) * lit;
        let level = level + (0.85 - level) * self.whole;
        (self.light.hue(self.drift + laps * off), level)
    }

    /// `rgb` at `alpha`, partly added as light where the look asks.
    fn color(&self, rgb: [f32; 3], alpha: f32) -> Color32 {
        let a = alpha.clamp(0.0, 1.0);
        let [r, g, b] = rgb.map(|v| (v * a * 255.0).round() as u8);
        let cover = a * (1.0 - self.light.add);
        Color32::from_rgba_premultiplied(r, g, b, (cover * 255.0).round() as u8)
    }
}

/// The look's glow colours, ready to blend.
#[derive(Clone, Copy)]
struct Light {
    hues: [[f32; 3]; 4],
    add: f32,
    strength: f32,
}

impl Light {
    fn new(p: &GlowPalette) -> Self {
        Self {
            hues: p.hues.map(|c| c.to_unit()),
            add: p.add.clamp(0.0, 1.0),
            strength: p.strength,
        }
    }

    /// The palette taken `mix` of the way to one colour, as a verdict does.
    fn mixed(self, colour: Color32, mix: f32) -> Self {
        let mix = mix.clamp(0.0, 1.0);
        let to = [colour.r(), colour.g(), colour.b()].map(|v| f32::from(v) / 255.0);
        Self {
            hues: self
                .hues
                .map(|h| [0, 1, 2].map(|c| h[c] + (to[c] - h[c]) * mix)),
            add: self.add * (1.0 - mix),
            strength: self.strength + (1.0 - self.strength) * mix,
        }
    }

    /// The palette at `u` turns, eased between its colours.
    fn hue(&self, u: f32) -> [f32; 3] {
        let n = self.hues.len();
        let x = u.rem_euclid(1.0) * n as f32;
        let i = (x.floor() as usize).min(n - 1);
        let f = x - i as f32;
        let f = f * f * (3.0 - 2.0 * f);
        let (a, b) = (self.hues[i], self.hues[(i + 1) % n]);
        [0, 1, 2].map(|c| a[c] + (b[c] - a[c]) * f)
    }
}

/// The cached ring geometry for an outline, shared across frames.
///
/// Colours still rebuild each frame; only the outline's points are kept.
fn ring_for(ctx: &Context, rect: Rect, radius: f32, reach: Option<f32>) -> Arc<Ring> {
    type Key = (u32, u32, u32, u32, u32, u32);
    let key: Key = (
        rect.min.x.to_bits(),
        rect.min.y.to_bits(),
        rect.max.x.to_bits(),
        rect.max.y.to_bits(),
        radius.to_bits(),
        reach.map_or(0, f32::to_bits),
    );
    ctx.data_mut(|data| {
        let cache = data
            .get_temp_mut_or_default::<HashMap<Key, Arc<Ring>>>(Id::unique("ai-glow-ring-cache"));
        if !cache.contains_key(&key) && cache.len() >= 64 {
            cache.clear();
        }
        cache
            .entry(key)
            .or_insert_with(|| Arc::new(Ring::new(rect, radius, reach)))
            .clone()
    })
}

/// An outline's points with their outward normals and shares of the way round.
struct Ring {
    points: Vec<(Pos2, Vec2)>,
    shares: Vec<f32>,
    /// Points round the ring's middle.
    length: f32,
    reach: f32,
}

impl Ring {
    fn new(rect: Rect, radius: f32, reach_override: Option<f32>) -> Self {
        let reach = reach_override.unwrap_or_else(|| reach(rect));
        let r = radius.clamp(0.0, rect.width().min(rect.height()) / 2.0);
        let step = ((rect.width() + rect.height()) / 60.0).clamp(2.0, 6.0);
        // Square corners bend too: the glow rounds them.
        let bend = (((r + reach) * FRAC_PI_2 / 3.0).ceil() as usize).clamp(3, 12);
        let (a, b) = (rect.min + Vec2::splat(r), rect.max - Vec2::splat(r));
        let corners = [
            (pos2(b.x, a.y), -FRAC_PI_2),
            (b, 0.0),
            (pos2(a.x, b.y), FRAC_PI_2),
            (a, PI),
        ];
        let mut points = Vec::new();
        let mut from = pos2(a.x, rect.top());
        for (centre, start) in corners {
            let normal = Vec2::angled(start);
            let to = centre + normal * r;
            // A side used up by its corners adds no point.
            let cuts = ((to - from).length() / step).ceil() as usize;
            for i in 0..cuts {
                points.push((from + (to - from) * (i as f32 / cuts as f32), normal));
            }
            for i in 0..bend {
                let n = Vec2::angled(start + FRAC_PI_2 * i as f32 / bend as f32);
                points.push((centre + n * r, n));
            }
            from = centre + Vec2::angled(start + FRAC_PI_2) * r;
        }
        Self::from_points(points, reach)
    }

    fn from_points(points: Vec<(Pos2, Vec2)>, reach: f32) -> Self {
        let mid = reach * 0.25;
        let at = |(p, n): (Pos2, Vec2)| p + n * mid;
        let next = points.iter().cycle().skip(1);
        let mut shares = Vec::with_capacity(points.len());
        let mut run = 0.0;
        for (p, q) in points.iter().zip(next) {
            shares.push(run);
            run += (at(*q) - at(*p)).length();
        }
        let length = run.max(1.0);
        shares.iter_mut().for_each(|s| *s /= length);
        Self {
            points,
            shares,
            length,
            reach,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::vec2;
    use mareader_appearance::Appearance;

    fn light() -> Light {
        Light::new(&Appearance::default().glow_palette())
    }

    fn look(head: f32) -> Look {
        Look {
            head,
            drift: 0.0,
            strength: 1.0,
            whole: 0.0,
            light: light(),
            span: 0.5,
            floor: 0.12,
        }
    }

    #[test]
    fn the_palette_turns_without_a_seam() {
        let close = |a: [f32; 3], b: [f32; 3]| a.iter().zip(b).all(|(x, y)| (x - y).abs() < 0.02);
        let l = light();
        assert!(close(l.hue(0.0), l.hue(1.0)));
        assert!(close(l.hue(0.999), l.hue(0.0)));
        assert!(close(l.hue(-0.25), l.hue(0.75)));
    }

    #[test]
    fn a_ring_closes_and_its_shares_climb_once() {
        let sizes = [
            (vec2(8.0, 14.0), 0.0),
            (vec2(60.0, 18.0), 3.0),
            (vec2(300.0, 40.0), 20.0),
        ];
        for (size, radius) in sizes {
            let ring = Ring::new(Rect::from_min_size(Pos2::ZERO, size), radius, None);
            assert!(ring.shares.windows(2).all(|w| w[0] < w[1]), "{size:?}");
            assert!(ring.shares.last().is_some_and(|s| *s < 1.0));
            let first = ring.points.first().map(|p| p.0);
            assert_eq!(first, Some(pos2(radius, 0.0)), "{size:?}");
        }
    }

    #[test]
    fn a_small_ring_lights_all_round_and_a_long_one_an_arc() {
        let (span, floor) = Look::span_of(60.0, false);
        let small = Look {
            span,
            floor,
            ..look(0.0)
        };
        let all = (0..20).map(|i| small.at(i as f32 / 20.0).1);
        assert!(all.fold(1.0_f32, f32::min) > 0.5);
        let (span, floor) = Look::span_of(800.0, false);
        let long = Look {
            span,
            floor,
            ..look(0.0)
        };
        let far = long.at(0.5).1;
        let near = long.at(0.0).1;
        assert!(far < 0.15 && near > 0.99, "{far} {near}");
    }

    #[test]
    fn a_finish_lights_the_whole_ring() {
        let done = Look {
            whole: 1.0,
            ..look(0.0)
        };
        for i in 0..40 {
            let share = i as f32 / 40.0;
            assert!((done.at(share).1 - 0.85).abs() < 1e-4);
        }
        let later = Look {
            drift: 0.04,
            ..done
        };
        assert_ne!(done.at(0.5).0, later.at(0.5).0);
        assert_eq!(done.at(0.5).1, later.at(0.5).1);
    }

    #[test]
    fn reduced_motion_holds_the_flare_and_snaps_focus_and_close() {
        let ctx = Context::default();
        crate::motion::set(&ctx, &mareader_settings::MotionSettings::default(), true);
        let tokens = Tokens::new(&Appearance::default());
        let id = Id::unique("reduced-glow-test");
        let mut looks = Vec::new();
        for time in [0.0, 0.5] {
            let mut out = ctx.run_ui(
                egui::RawInput {
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    let ctx = ui.ctx();
                    let playing = retained_state(ctx, id, true, false).unwrap();
                    assert_eq!(
                        playing,
                        Glow {
                            strength: 1.0,
                            whole: 0.0
                        }
                    );
                    let look = look_at(ctx, &tokens, playing, 500.0, time);
                    looks.push((look.head, look.drift, look.strength));
                },
            );
            out.textures_delta.clear();
        }
        assert_eq!(looks[0].0, looks[1].0);
        assert_eq!(looks[0].1, 0.0);
        assert_eq!(looks[1].1, 0.0);
        assert_ne!(looks[0].2, looks[1].2, "reduced motion breathes");
        let mut out = ctx.run_ui(
            egui::RawInput {
                time: Some(1.0),
                ..Default::default()
            },
            |ui| {
                let ctx = ui.ctx();
                let focused = retained_state(ctx, id, false, true).unwrap();
                assert_eq!(
                    focused,
                    Glow {
                        strength: 1.0,
                        whole: 1.0
                    }
                );
                assert!(retained_state(ctx, id, false, false).is_none());
            },
        );
        out.textures_delta.clear();
    }

    #[test]
    fn rings_are_cached_by_their_outline() {
        let ctx = Context::default();
        let rect = Rect::from_min_size(Pos2::ZERO, egui::vec2(40.0, 20.0));
        let first = ring_for(&ctx, rect, 4.0, None);
        let again = ring_for(&ctx, rect, 4.0, None);
        assert!(
            Arc::ptr_eq(&first, &again),
            "the same outline reuses its ring"
        );
        let rounder = ring_for(&ctx, rect, 8.0, None);
        assert!(
            !Arc::ptr_eq(&first, &rounder),
            "a new radius builds its own"
        );
    }

    #[test]
    fn accent_arc_moves_even_around_short_words_and_has_no_solid_ring() {
        let (span, floor) = Look::span_of(60.0, true);
        let look = Look {
            span,
            floor,
            ..look(0.0)
        };
        assert!(look.at(0.0).1 > 0.99);
        assert_eq!(look.at(0.5).1, 0.0);
        let moved = Look { head: 0.5, ..look };
        assert!(moved.at(0.5).1 > 0.99);
        assert_eq!(moved.at(0.0).1, 0.0);
    }
}
