//! Video-editor keyframe timelines: channels, easings, and stages (L0).
//! [`Timeline`] keys any subset of [`Frame`]'s channels, [`Stage`] bundles
//! intro, idle, and outro, and [`Presence<T>`] holds a closed surface's
//! state while its outro plays. Pure data: no egui, no timers.

use std::f32::consts::TAU;

use crate::choreo::{DriftSpec, idle_drift, smoothstep, spring};

/// How one segment between keys progresses from its value to the next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Easing {
    /// Straight across at constant speed.
    Linear,
    /// Gentle start, quick middle, gentle stop (`3x² − 2x³`).
    #[default]
    EaseInOut,
    /// Slow, committed start (`t²`).
    EaseIn,
    /// Quick start, soft landing (`1 − (1−t)²`).
    EaseOut,
    /// Soft landing with a small overshoot past the value.
    EaseOutBack,
    /// Damped elastic settle ringing around the value.
    EaseOutElastic,
    /// Bouncing settle, as a dropped object would land.
    EaseOutBounce,
    /// Damped-spring travel; `f32` is the damping ratio (`< 1` overshoots).
    Spring(f32),
    /// A Bézier segment, solved for uniform time by bisection.
    CubicBezier(f32, f32, f32, f32),
}

impl Easing {
    /// Unit progress at unit time `t`.
    pub fn apply(self, t: f32) -> f32 {
        let x = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => x,
            Self::EaseInOut => smoothstep(x),
            Self::EaseIn => x * x,
            Self::EaseOut => 1.0 - (1.0 - x) * (1.0 - x),
            Self::EaseOutBack => {
                const C: f32 = 1.70158;
                let u = x - 1.0;
                1.0 + (C + 1.0) * u * u * u + C * u * u
            }
            Self::EaseOutElastic => {
                if x <= 0.0 {
                    0.0
                } else if x >= 1.0 {
                    1.0
                } else {
                    let c = TAU / 3.0;
                    2.0_f32.powf(-10.0 * x) * ((x * 10.0 - 0.75) * c).sin() + 1.0
                }
            }
            Self::EaseOutBounce => bounce(x),
            Self::Spring(zeta) => spring(zeta, x),
            Self::CubicBezier(x1, y1, x2, y2) => bezier(x, x1, y1, x2, y2),
        }
    }
}

/// The classic four-bounce landing, evaluated in closed form.
fn bounce(x: f32) -> f32 {
    const N: f32 = 7.5625;
    const D: f32 = 2.75;
    if x < 1.0 / D {
        N * x * x
    } else if x < 2.0 / D {
        let u = x - 1.5 / D;
        N * u * u + 0.75
    } else if x < 2.5 / D {
        let u = x - 2.25 / D;
        N * u * u + 0.9375
    } else {
        let u = x - 2.625 / D;
        N * u * u + 0.984375
    }
}

/// Solves the unit Bézier whose control points are `(x1, x2)` for `t`, then
/// samples the matching `y` curve — the standard CSS timing-curve shape.
fn bezier(t: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    let curve = |a: f32, b: f32, u: f32| {
        let w = 1.0 - u;
        3.0 * w * w * u * a + 3.0 * w * u * u * b + u * u * u
    };
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..16 {
        let mid = 0.5 * (lo + hi);
        if curve(x1, x2, mid) < t {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    curve(y1, y2, 0.5 * (lo + hi))
}

/// Straight-line blend between two scalars, `t` clamped to `0..=1`.
fn mix(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t.clamp(0.0, 1.0)
}

/// A channel value that blends between two keyframes.
pub trait Lerp: Copy {
    /// The value `t` of the way from `from` to `to`, `t` clamped to `0..=1`.
    fn lerp(from: Self, to: Self, t: f32) -> Self;
}

impl Lerp for f32 {
    fn lerp(from: Self, to: Self, t: f32) -> Self {
        mix(from, to, t)
    }
}

impl Lerp for [f32; 2] {
    fn lerp(from: Self, to: Self, t: f32) -> Self {
        [mix(from[0], to[0], t), mix(from[1], to[1], t)]
    }
}

impl Lerp for [f32; 4] {
    fn lerp(from: Self, to: Self, t: f32) -> Self {
        [
            mix(from[0], to[0], t),
            mix(from[1], to[1], t),
            mix(from[2], to[2], t),
            mix(from[3], to[3], t),
        ]
    }
}

/// One keyframe: the channel's value at `at` seconds, easing toward the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Key<V> {
    pub at: f32,
    pub value: V,
    pub ease: Easing,
}

impl<V> Key<V> {
    /// A key at `at` that eases into the next key with [`Easing::EaseInOut`].
    pub fn new(at: f32, value: V) -> Self {
        Self {
            at,
            value,
            ease: Easing::EaseInOut,
        }
    }

    /// The easing this key departs with.
    pub fn ease(mut self, ease: Easing) -> Self {
        self.ease = ease;
        self
    }
}

/// One channel's keyframes over time.
///
/// Values hold before the first key and after the last, so a track is always
/// defined across all time.
#[derive(Clone, Debug, PartialEq)]
pub struct Track<V> {
    keys: Vec<Key<V>>,
}

impl<V> Default for Track<V> {
    fn default() -> Self {
        Self { keys: Vec::new() }
    }
}

impl<V> Track<V> {
    /// An empty track; it evaluates to `V::default()` until keyed.
    pub fn new() -> Self {
        Self::default()
    }

    /// The last key's time; `0.0` when empty.
    pub fn duration(&self) -> f32 {
        self.keys.last().map_or(0.0, |k| k.at)
    }
}

impl<V: Lerp + Default> Track<V> {
    /// Adds a key at `at`, keeping the track sorted in time.
    pub fn key(mut self, at: f32, value: V) -> Self {
        self.keys.push(Key::new(at, value));
        self.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
        self
    }

    /// Adds a key with its own departure easing.
    pub fn key_ease(mut self, at: f32, value: V, ease: Easing) -> Self {
        self.keys.push(Key::new(at, value).ease(ease));
        self.keys.sort_by(|a, b| a.at.total_cmp(&b.at));
        self
    }

    /// The channel's value at `t` seconds.
    pub fn eval(&self, t: f32) -> V {
        let Some(first) = self.keys.first() else {
            return V::default();
        };
        let Some(last) = self.keys.last() else {
            return V::default();
        };
        if self.keys.len() == 1 || t <= first.at {
            return first.value;
        }
        if t >= last.at {
            return last.value;
        }
        for seg in self.keys.windows(2) {
            let (Some(a), Some(b)) = (seg.first(), seg.last()) else {
                continue;
            };
            if t < b.at {
                let span = b.at - a.at;
                if span <= f32::EPSILON {
                    return b.value;
                }
                return V::lerp(a.value, b.value, a.ease.apply((t - a.at) / span));
            }
        }
        last.value
    }
}

/// Free-form shape warps for painters that bend geometry: `skew` shears per
/// axis around the centre, `bend` bows rows by `4·(u−0.5)²·bend` toward `+v`,
/// while `round` (corner softening) and `morph` (blend toward a second
/// silhouette) are painter-interpreted hints.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Deform {
    pub skew: [f32; 2],
    pub bend: f32,
    pub round: f32,
    pub morph: f32,
}

impl Deform {
    /// The unwarped shape.
    pub const IDENTITY: Self = Self {
        skew: [0.0, 0.0],
        bend: 0.0,
        round: 0.0,
        morph: 0.0,
    };

    /// Warps a unit-space point `0..=1` by this deform.
    pub fn map_unit(self, at: [f32; 2]) -> [f32; 2] {
        let [u, v] = at;
        let shear_u = self.skew[0] * (v - 0.5);
        let shear_v = self.skew[1] * (u - 0.5);
        let bow = self.bend * 4.0 * (u - 0.5) * (u - 0.5);
        [u + shear_u, v + shear_v + bow]
    }
}

impl Lerp for Deform {
    fn lerp(from: Self, to: Self, t: f32) -> Self {
        Self {
            skew: [mix(from.skew[0], to.skew[0], t), mix(from.skew[1], to.skew[1], t)],
            bend: mix(from.bend, to.bend, t),
            round: mix(from.round, to.round, t),
            morph: mix(from.morph, to.morph, t),
        }
    }
}

impl core::ops::Add for Deform {
    type Output = Self;
    fn add(self, rhs: Self) -> Self {
        Self {
            skew: [self.skew[0] + rhs.skew[0], self.skew[1] + rhs.skew[1]],
            bend: self.bend + rhs.bend,
            round: self.round + rhs.round,
            morph: self.morph + rhs.morph,
        }
    }
}

/// Every animatable channel of one element at one moment: offsets and blur
/// in points, `rotate` in radians, `alpha` `0..=1`, `brightness` additive
/// (`0` neutral), `tint` multiplicative RGBA (`[1,1,1,1]` neutral), scales
/// as ratios.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub offset: [f32; 2],
    pub scale: [f32; 2],
    pub rotate: f32,
    pub alpha: f32,
    pub blur: f32,
    pub brightness: f32,
    pub tint: [f32; 4],
    pub deform: Deform,
}

impl Frame {
    /// The untouched pose.
    pub const IDENTITY: Self = Self {
        offset: [0.0, 0.0],
        scale: [1.0, 1.0],
        rotate: 0.0,
        alpha: 1.0,
        blur: 0.0,
        brightness: 0.0,
        tint: [1.0, 1.0, 1.0, 1.0],
        deform: Deform::IDENTITY,
    };

    /// Plays `delta` on top of this pose: offsets, rotation, blur, brightness
    /// and deform add; scales, alpha and tint multiply. An outro authored as
    /// identity-relative keys therefore lands wherever the pose stands.
    pub fn compose(self, delta: Self) -> Self {
        Self {
            offset: [
                self.offset[0] + delta.offset[0],
                self.offset[1] + delta.offset[1],
            ],
            scale: [self.scale[0] * delta.scale[0], self.scale[1] * delta.scale[1]],
            rotate: self.rotate + delta.rotate,
            alpha: self.alpha * delta.alpha,
            blur: self.blur + delta.blur,
            brightness: self.brightness + delta.brightness,
            tint: [
                self.tint[0] * delta.tint[0],
                self.tint[1] * delta.tint[1],
                self.tint[2] * delta.tint[2],
                self.tint[3] * delta.tint[3],
            ],
            deform: self.deform + delta.deform,
        }
    }

    /// Adds drift weighted by how present the pose still is.
    pub fn with_drift(self, drift: [f32; 2]) -> Self {
        let weight = self.alpha.clamp(0.0, 1.0);
        Self {
            offset: [
                self.offset[0] + drift[0] * weight,
                self.offset[1] + drift[1] * weight,
            ],
            ..self
        }
    }
}

impl Default for Frame {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Lerp for Frame {
    fn lerp(from: Self, to: Self, t: f32) -> Self {
        Self {
            offset: [mix(from.offset[0], to.offset[0], t), mix(from.offset[1], to.offset[1], t)],
            scale: [mix(from.scale[0], to.scale[0], t), mix(from.scale[1], to.scale[1], t)],
            rotate: mix(from.rotate, to.rotate, t),
            alpha: mix(from.alpha, to.alpha, t),
            blur: mix(from.blur, to.blur, t),
            brightness: mix(from.brightness, to.brightness, t),
            tint: <[f32; 4]>::lerp(from.tint, to.tint, t),
            deform: Deform::lerp(from.deform, to.deform, t),
        }
    }
}

/// The point transforms pivot about, relative to the element (`0,0` = its
/// top-left corner, `1,1` its bottom-right).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Anchor {
    pub rel: [f32; 2],
}

impl Anchor {
    /// The element's own centre.
    pub const CENTER: Self = Self { rel: [0.5, 0.5] };
    /// The top-left corner.
    pub const TOP_LEFT: Self = Self { rel: [0.0, 0.0] };
    /// The top-right corner.
    pub const TOP_RIGHT: Self = Self { rel: [1.0, 0.0] };
    /// The bottom-left corner.
    pub const BOTTOM_LEFT: Self = Self { rel: [0.0, 1.0] };
    /// The bottom-right corner.
    pub const BOTTOM_RIGHT: Self = Self { rel: [1.0, 1.0] };

    /// The absolute pivot inside a box at `min` of `size`.
    pub fn point(self, min: [f32; 2], size: [f32; 2]) -> [f32; 2] {
        [min[0] + size[0] * self.rel[0], min[1] + size[1] * self.rel[1]]
    }
}

impl Default for Anchor {
    fn default() -> Self {
        Self::CENTER
    }
}

/// One object's keyframed channels; every channel is optional.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Timeline {
    offset: Option<Track<[f32; 2]>>,
    scale: Option<Track<[f32; 2]>>,
    rotate: Option<Track<f32>>,
    alpha: Option<Track<f32>>,
    blur: Option<Track<f32>>,
    brightness: Option<Track<f32>>,
    tint: Option<Track<[f32; 4]>>,
    deform: Option<Track<Deform>>,
    anchor: Anchor,
}

impl Timeline {
    /// A timeline with no channels; identity at every time.
    pub fn new() -> Self {
        Self::default()
    }

    /// The travel channel, in points.
    pub fn with_offset(mut self, track: Track<[f32; 2]>) -> Self {
        self.offset = Some(track);
        self
    }

    /// The size channel, as ratios (`1.0` = untouched).
    pub fn with_scale(mut self, track: Track<[f32; 2]>) -> Self {
        self.scale = Some(track);
        self
    }

    /// The rotation channel, in radians.
    pub fn with_rotate(mut self, track: Track<f32>) -> Self {
        self.rotate = Some(track);
        self
    }

    /// The opacity channel, `0..=1`.
    pub fn with_alpha(mut self, track: Track<f32>) -> Self {
        self.alpha = Some(track);
        self
    }

    /// The blur channel, in points.
    pub fn with_blur(mut self, track: Track<f32>) -> Self {
        self.blur = Some(track);
        self
    }

    /// The brightness channel, additive around a neutral `0.0`.
    pub fn with_brightness(mut self, track: Track<f32>) -> Self {
        self.brightness = Some(track);
        self
    }

    /// The colour-tint channel, multiplicative RGBA.
    pub fn with_tint(mut self, track: Track<[f32; 4]>) -> Self {
        self.tint = Some(track);
        self
    }

    /// The shape-warp channel.
    pub fn with_deform(mut self, track: Track<Deform>) -> Self {
        self.deform = Some(track);
        self
    }

    /// The pivot any consumer should transform about.
    pub fn anchor(mut self, anchor: Anchor) -> Self {
        self.anchor = anchor;
        self
    }

    /// The pivot recorded on this timeline.
    pub fn pivot(&self) -> Anchor {
        self.anchor
    }

    /// The last key across all channels; the time the timeline rests.
    pub fn duration(&self) -> f32 {
        let spans = [
            self.offset.as_ref().map(|t| t.duration()),
            self.scale.as_ref().map(|t| t.duration()),
            self.rotate.as_ref().map(|t| t.duration()),
            self.alpha.as_ref().map(|t| t.duration()),
            self.blur.as_ref().map(|t| t.duration()),
            self.brightness.as_ref().map(|t| t.duration()),
            self.tint.as_ref().map(|t| t.duration()),
            self.deform.as_ref().map(|t| t.duration()),
        ];
        let mut span = 0.0_f32;
        for s in spans {
            span = span.max(s.unwrap_or(0.0));
        }
        span
    }

    /// The pose at `t` seconds; unkeyed channels stay at identity.
    pub fn sample(&self, t: f32) -> Frame {
        let mut frame = Frame::IDENTITY;
        if let Some(track) = &self.offset {
            frame.offset = track.eval(t);
        }
        if let Some(track) = &self.scale {
            frame.scale = track.eval(t);
        }
        if let Some(track) = &self.rotate {
            frame.rotate = track.eval(t);
        }
        if let Some(track) = &self.alpha {
            frame.alpha = track.eval(t);
        }
        if let Some(track) = &self.blur {
            frame.blur = track.eval(t);
        }
        if let Some(track) = &self.brightness {
            frame.brightness = track.eval(t);
        }
        if let Some(track) = &self.tint {
            frame.tint = track.eval(t);
        }
        if let Some(track) = &self.deform {
            frame.deform = track.eval(t);
        }
        frame
    }

    /// Fades from transparent to solid over `dur` seconds.
    pub fn fade_in(dur: f32) -> Self {
        Self::new().with_alpha(
            Track::new()
                .key_ease(0.0, 0.0, Easing::EaseOut)
                .key(dur, 1.0),
        )
    }

    /// Fades from solid to transparent over `dur` seconds.
    pub fn fade_out(dur: f32) -> Self {
        Self::new().with_alpha(
            Track::new()
                .key_ease(0.0, 1.0, Easing::EaseInOut)
                .key(dur, 0.0),
        )
    }

    /// Rises `rise` points into place while fading in.
    pub fn rise_in(dur: f32, rise: f32) -> Self {
        Self::fade_in(dur).with_offset(
            Track::new()
                .key_ease(0.0, [0.0, rise], Easing::EaseOut)
                .key(dur, [0.0, 0.0]),
        )
    }

    /// Drifts `fall` points away while fading out (outro, from identity).
    pub fn sink_out(dur: f32, fall: f32) -> Self {
        Self::fade_out(dur).with_offset(
            Track::new()
                .key_ease(0.0, [0.0, 0.0], Easing::EaseIn)
                .key(dur, [0.0, fall]),
        )
    }

    /// Pops from `from_scale` with a back-eased overshoot, fading in.
    pub fn pop_in(dur: f32, from_scale: f32) -> Self {
        Self::fade_in(dur).with_scale(
            Track::new()
                .key_ease(0.0, [from_scale, from_scale], Easing::EaseOutBack)
                .key(dur, [1.0, 1.0]),
        )
    }

    /// Blooms from a small, low, transparent pose into rest — an intro.
    pub fn bloom_in(dur: f32, from_scale: f32, rise: f32) -> Self {
        Self::pop_in(dur, from_scale).with_offset(
            Track::new()
                .key_ease(0.0, [0.0, rise], Easing::EaseOut)
                .key(dur, [0.0, 0.0]),
        )
    }

    /// Shrinks toward `to_scale` and `drift` points while fading — an
    /// outro authored from identity to play over any resting pose.
    pub fn tuck_out(dur: f32, to_scale: f32, drift: f32) -> Self {
        Self::fade_out(dur)
            .with_scale(
                Track::new()
                    .key_ease(0.0, [1.0, 1.0], Easing::EaseIn)
                    .key(dur, [to_scale, to_scale]),
            )
            .with_offset(
                Track::new()
                    .key_ease(0.0, [0.0, 0.0], Easing::EaseIn)
                    .key(dur, [0.0, drift]),
            )
    }

    /// Grows from a small distant frame — a zoom-through intro.
    pub fn zoom_in(dur: f32, from_scale: f32) -> Self {
        Self::pop_in(dur, from_scale)
    }

    /// Pushes past the viewer while fading — a fly-past outro.
    pub fn zoom_out(dur: f32, to_scale: f32) -> Self {
        Self::fade_out(dur).with_scale(
            Track::new()
                .key_ease(0.0, [1.0, 1.0], Easing::EaseIn)
                .key(dur, [to_scale, to_scale]),
        )
    }

    /// Unwinds a quarter turn while popping in.
    pub fn spin_in(dur: f32, from_scale: f32) -> Self {
        Self::pop_in(dur, from_scale).with_rotate(
            Track::new()
                .key_ease(0.0, -TAU / 4.0, Easing::EaseOut)
                .key(dur, 0.0),
        )
    }

    /// Blends the colour tint toward `tint` over `dur` seconds.
    pub fn tint_to(dur: f32, tint: [f32; 4]) -> Self {
        Self::new().with_tint(
            Track::new()
                .key_ease(0.0, [1.0, 1.0, 1.0, 1.0], Easing::EaseInOut)
                .key(dur, tint),
        )
    }

    /// Adds `amount` brightness over `dur` seconds.
    pub fn brighten_to(dur: f32, amount: f32) -> Self {
        Self::new().with_brightness(
            Track::new()
                .key_ease(0.0, 0.0, Easing::EaseInOut)
                .key(dur, amount),
        )
    }

    /// Blurs to `points` over `dur` seconds.
    pub fn blur_to(dur: f32, points: f32) -> Self {
        Self::new().with_blur(
            Track::new()
                .key_ease(0.0, 0.0, Easing::EaseInOut)
                .key(dur, points),
        )
    }

    /// Warps to `deform` over `dur` seconds.
    pub fn morph_to(dur: f32, deform: Deform) -> Self {
        Self::new().with_deform(
            Track::new()
                .key_ease(0.0, Deform::IDENTITY, Easing::EaseInOut)
                .key(dur, deform),
        )
    }
}

/// An object's full lifecycle: each piece optional, so a surface can ship
/// an intro alone, an outro alone, or none at all.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Stage {
    pub intro: Option<Timeline>,
    pub idle: Option<DriftSpec>,
    pub outro: Option<Timeline>,
}

impl Stage {
    /// A stage with nothing to play.
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets the entrance timeline.
    pub fn intro(mut self, timeline: Timeline) -> Self {
        self.intro = Some(timeline);
        self
    }

    /// Sets the resting drift.
    pub fn idle(mut self, drift: DriftSpec) -> Self {
        self.idle = Some(drift);
        self
    }

    /// Sets the exit timeline, authored relative to identity.
    pub fn outro(mut self, timeline: Timeline) -> Self {
        self.outro = Some(timeline);
        self
    }

    /// Drops the entrance, should a surface need only the rest.
    pub fn without_intro(mut self) -> Self {
        self.intro = None;
        self
    }

    /// Drops the resting drift.
    pub fn without_idle(mut self) -> Self {
        self.idle = None;
        self
    }

    /// Drops the exit timeline.
    pub fn without_outro(mut self) -> Self {
        self.outro = None;
        self
    }

    /// The ready-made popup kit: a small bloom in, a tuck away.
    pub fn popup() -> Self {
        Self::new()
            .intro(Timeline::bloom_in(0.24, 0.96, 6.0))
            .outro(Timeline::tuck_out(0.18, 0.94, 9.0))
    }

    /// The quiet kit: fades only.
    pub fn fade() -> Self {
        Self::new()
            .intro(Timeline::fade_in(0.20))
            .outro(Timeline::fade_out(0.16))
    }
}

/// Where a presence stands in its intro, rest, or outro.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PresencePhase {
    /// Nothing has begun.
    Hidden,
    /// The intro is playing.
    Entering,
    /// At rest, any idle drift running.
    Open,
    /// The outro is playing from the pose it was left at.
    Exiting,
    /// Finished; the held state is ready to be dropped.
    Done,
}

/// Plays a [`Stage`] while holding the state its closed surface cannot
/// paint — the close-retention piece of the engine. Owners refresh the held
/// value each live frame with [`keep`](Self::keep), so the snapshot at
/// [`end`](Self::end) is current.
#[derive(Clone, Debug)]
pub struct Presence<T> {
    stage: Stage,
    phase: PresencePhase,
    opened: f64,
    closed: f64,
    from: Frame,
    held: Option<T>,
    reduced: bool,
}

impl<T> Presence<T> {
    /// A presence at rest in [`PresencePhase::Hidden`], ready to begin.
    pub fn new(stage: Stage) -> Self {
        Self {
            stage,
            phase: PresencePhase::Hidden,
            opened: 0.0,
            closed: 0.0,
            from: Frame::IDENTITY,
            held: None,
            reduced: false,
        }
    }

    /// The phase it currently stands in.
    pub fn phase(&self) -> PresencePhase {
        self.phase
    }

    /// The state to paint with once the surface itself is gone.
    pub fn held(&self) -> Option<&T> {
        self.held.as_ref()
    }

    /// Whether a stage piece is still playing or resting.
    pub fn is_live(&self) -> bool {
        matches!(
            self.phase,
            PresencePhase::Entering | PresencePhase::Open | PresencePhase::Exiting
        )
    }

    /// When the intro began.
    pub fn opened_at(&self) -> f64 {
        self.opened
    }

    /// The stage being played.
    pub fn stage(&self) -> &Stage {
        &self.stage
    }

    /// Swaps in the stage to play from here on.
    pub fn set_stage(&mut self, stage: Stage) {
        self.stage = stage;
    }

    /// With motion off, phases snap instead of playing.
    pub fn set_reduced(&mut self, reduced: bool) {
        self.reduced = reduced;
    }

    /// Restarts the intro at `now` with the state to hold.
    pub fn begin(&mut self, now: f64, value: T) {
        self.phase = PresencePhase::Entering;
        self.opened = now;
        self.from = Frame::IDENTITY;
        self.held = Some(value);
    }

    /// Refreshes the held state while the surface is still live.
    pub fn keep(&mut self, value: T) {
        self.held = Some(value);
    }

    /// Leaves for the outro, snapshotting the pose as it stands now.
    pub fn end(&mut self, now: f64) {
        if matches!(self.phase, PresencePhase::Entering | PresencePhase::Open) {
            self.from = self.frame(now);
            self.closed = now;
            self.phase = PresencePhase::Exiting;
        }
    }

    /// Advances the phases across time; reduced motion snaps them.
    pub fn tick(&mut self, now: f64) {
        match self.phase {
            PresencePhase::Entering => {
                let span = self.stage.intro.as_ref().map_or(0.0, |t| t.duration());
                if self.reduced || (now - self.opened).max(0.0) >= f64::from(span) {
                    self.phase = PresencePhase::Open;
                }
            }
            PresencePhase::Exiting => {
                let span = self.stage.outro.as_ref().map_or(0.0, |t| t.duration());
                if self.reduced || (now - self.closed).max(0.0) >= f64::from(span) {
                    self.phase = PresencePhase::Done;
                }
            }
            _ => {}
        }
    }

    /// Drops the held state and returns to hidden.
    pub fn reset(&mut self) {
        self.phase = PresencePhase::Hidden;
        self.held = None;
        self.from = Frame::IDENTITY;
    }

    /// The pose to paint at `now`, for whatever phase is playing.
    pub fn frame(&self, now: f64) -> Frame {
        match self.phase {
            PresencePhase::Entering => match &self.stage.intro {
                Some(timeline) => timeline.sample((now - self.opened).max(0.0) as f32),
                None => Frame::IDENTITY,
            },
            PresencePhase::Open => match self.stage.idle {
                Some(spec) => Frame::IDENTITY.with_drift(idle_drift(now, self.seed(), spec)),
                None => Frame::IDENTITY,
            },
            PresencePhase::Exiting => match &self.stage.outro {
                Some(timeline) => {
                    let elapsed = (now - self.closed).max(0.0) as f32;
                    self.from.compose(timeline.sample(elapsed))
                }
                None => self.from,
            },
            _ => Frame::IDENTITY,
        }
    }

    /// A stable per-presence seed so idles never sync across neighbours.
    fn seed(&self) -> u32 {
        self.opened.to_bits() as u32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_easing_touches_both_endpoints() {
        for ease in [
            Easing::Linear,
            Easing::EaseInOut,
            Easing::EaseIn,
            Easing::EaseOut,
            Easing::EaseOutBack,
            Easing::EaseOutElastic,
            Easing::EaseOutBounce,
            Easing::Spring(0.6),
            Easing::CubicBezier(0.42, 0.0, 0.58, 1.0),
        ] {
            assert!(ease.apply(0.0).abs() < 1e-5, "{ease:?} starts at 0");
            assert!((ease.apply(1.0) - 1.0).abs() < 1e-5, "{ease:?} ends at 1");
        }
        let eased = Easing::CubicBezier(0.42, 0.0, 0.58, 1.0).apply(0.5);
        assert!((eased - 0.5).abs() < 0.05, "symmetric curve: {eased}");
        let back = Easing::EaseOutBack.apply(0.7);
        assert!(back > 1.0, "overshoots past its value: {back}");
    }

    #[test]
    fn a_track_holds_outside_its_keys_and_eases_between() {
        let track = Track::new()
            .key_ease(0.0, 0.0, Easing::Linear)
            .key(1.0, 10.0)
            .key(2.0, 20.0);
        assert_eq!(track.eval(-1.0), 0.0, "holds the first key");
        assert_eq!(track.eval(3.0), 20.0, "holds the last key");
        assert_eq!(track.eval(0.5), 5.0, "linear halfway");
        assert_eq!(track.duration(), 2.0);
        let single = Track::new().key(0.5, 7.0);
        assert_eq!(single.eval(0.0), 7.0);
        assert_eq!(single.eval(9.0), 7.0);
        let empty: Track<f32> = Track::new();
        assert_eq!(empty.eval(1.0), 0.0, "empty tracks fall back to default");
        let eased = Track::new()
            .key_ease(0.0, 0.0, Easing::EaseIn)
            .key(1.0, 1.0);
        assert!(eased.eval(0.5) < 0.3, "slow committed start");
    }

    #[test]
    fn compose_lands_on_identity_and_intercepts_mid_intro() {
        assert_eq!(Frame::IDENTITY.compose(Frame::IDENTITY), Frame::IDENTITY);
        let pose = Frame {
            offset: [3.0, -2.0],
            scale: [1.1, 1.1],
            rotate: 0.4,
            alpha: 0.5,
            blur: 2.0,
            brightness: 0.2,
            tint: [0.9, 0.9, 1.0, 1.0],
            deform: Deform {
                skew: [0.1, 0.0],
                bend: 0.2,
                round: 0.3,
                morph: 0.4,
            },
        };
        assert_eq!(pose.compose(Frame::IDENTITY), pose, "the identity law");
        let delta = Frame {
            offset: [1.0, 2.0],
            scale: [0.5, 0.5],
            alpha: 0.5,
            ..Frame::IDENTITY
        };
        let played = pose.compose(delta);
        assert_eq!(played.offset, [4.0, 0.0], "offsets add");
        assert_eq!(played.scale, [0.55, 0.55], "scales multiply");
        assert_eq!(played.alpha, 0.25, "alphas multiply");
        let drift = pose.with_drift([4.0, 4.0]);
        assert_eq!(drift.offset, [5.0, 0.0], "drift weights by presence");
    }

    #[test]
    fn the_intro_kits_key_every_channel_they_promise() {
        let rise = Timeline::rise_in(0.26, 9.0);
        assert!((rise.duration() - 0.26).abs() < 1e-6);
        let start = rise.sample(0.0);
        assert_eq!(start.alpha, 0.0);
        assert_eq!(start.offset, [0.0, 9.0]);
        let rest = rise.sample(0.3);
        assert_eq!(rest, Frame::IDENTITY, "rests at identity");
        let tuck = Timeline::tuck_out(0.18, 0.94, 9.0);
        let first = tuck.sample(0.0);
        assert_eq!(first, Frame::IDENTITY, "outros open from identity");
        let gone = tuck.sample(0.19);
        assert_eq!(gone.alpha, 0.0);
        assert_eq!(gone.scale, [0.94, 0.94]);
        assert_eq!(gone.offset, [0.0, 9.0]);
        let spin = Timeline::spin_in(0.3, 0.8).sample(0.3);
        assert_eq!(spin.rotate, 0.0);
        let tint = Timeline::tint_to(0.4, [2.0, 1.0, 1.0, 1.0]).sample(0.5);
        assert_eq!(tint.tint, [2.0, 1.0, 1.0, 1.0]);
        let blur = Timeline::blur_to(0.3, 6.0).sample(0.4);
        assert_eq!(blur.blur, 6.0);
        let morph = Timeline::morph_to(0.3, Deform { bend: 1.0, ..Deform::IDENTITY }).sample(0.4);
        assert_eq!(morph.deform.bend, 1.0);
        assert_eq!(Anchor::TOP_LEFT.point([10.0, 20.0], [4.0, 6.0]), [10.0, 20.0]);
        assert_eq!(Anchor::CENTER.point([0.0, 0.0], [8.0, 4.0]), [4.0, 2.0]);
    }

    #[test]
    fn presence_plays_then_holds_then_tucks_away_from_where_it_stood() {
        let stage = Stage::new()
            .intro(Timeline::fade_in(0.2))
            .outro(Timeline::tuck_out(0.1, 0.9, 5.0));
        let mut presence = Presence::new(stage);
        assert_eq!(presence.phase(), PresencePhase::Hidden);
        assert!(!presence.is_live());
        presence.begin(10.0, 42);
        assert_eq!(presence.phase(), PresencePhase::Entering);
        assert_eq!(presence.held(), Some(&42));
        assert_eq!(presence.frame(10.0).alpha, 0.0, "intro opens invisible");
        presence.tick(10.1);
        assert_eq!(presence.phase(), PresencePhase::Entering);
        let mid = presence.frame(10.1);
        assert!(mid.alpha > 0.0 && mid.alpha < 1.0, "mid-fade: {}", mid.alpha);
        presence.tick(10.25);
        assert_eq!(presence.phase(), PresencePhase::Open);
        assert_eq!(presence.frame(10.9), Frame::IDENTITY, "at rest");
        presence.keep(7);
        presence.end(11.0);
        assert_eq!(presence.phase(), PresencePhase::Exiting);
        assert_eq!(presence.held(), Some(&7), "the latest state is what tucks");
        let first = presence.frame(11.0);
        assert_eq!(first.alpha, 1.0, "the outro opens where the pose stood");
        assert_eq!(first.scale, [1.0, 1.0]);
        presence.tick(11.05);
        let half = presence.frame(11.05);
        assert!(half.alpha > 0.0 && half.alpha < 1.0);
        assert!(half.scale[0] < 1.0 && half.offset[1] > 0.0, "shrinks and drifts");
        presence.tick(11.2);
        assert_eq!(presence.phase(), PresencePhase::Done);
        presence.reset();
        assert_eq!(presence.phase(), PresencePhase::Hidden);
        assert_eq!(presence.held(), None, "state drops with its surface");
    }

    #[test]
    fn presence_interrupts_seamlessly_and_reduced_motion_snaps() {
        let stage = Stage::new()
            .intro(Timeline::bloom_in(0.24, 0.9, 8.0))
            .outro(Timeline::tuck_out(0.18, 0.94, 9.0));
        let mut live = Presence::new(stage.clone());
        live.begin(1.0, ());
        live.tick(1.09);
        let mid = live.frame(1.09);
        assert!(mid.alpha > 0.0 && mid.alpha < 1.0);
        live.end(1.09);
        let resumed = live.frame(1.09);
        assert!((resumed.alpha - mid.alpha).abs() < 1e-6, "no pop at close");
        assert!((resumed.scale[0] - mid.scale[0]).abs() < 1e-6);
        assert!((resumed.offset[1] - mid.offset[1]).abs() < 1e-6);
        assert_eq!(live.frame(1.09 - 1.09), resumed, "from holds still");

        let mut snapped = Presence::new(stage);
        snapped.set_reduced(true);
        snapped.begin(5.0, ());
        snapped.tick(5.0);
        assert_eq!(snapped.phase(), PresencePhase::Open, "intro snaps to rest");
        assert_eq!(snapped.frame(5.0), Frame::IDENTITY);
        snapped.end(5.0);
        snapped.tick(5.0);
        assert_eq!(snapped.phase(), PresencePhase::Done, "outro snaps shut");
    }

    #[test]
    fn stages_ship_optional_pieces_independently() {
        let kit = Stage::popup();
        assert!(kit.intro.is_some() && kit.outro.is_some() && kit.idle.is_none());
        let quiet = Stage::new().intro(Timeline::fade_in(0.2));
        let dropped = quiet.clone().without_intro();
        assert_eq!(dropped, Stage::new());
        assert_eq!(quiet.intro.as_ref().map(Timeline::duration), Some(0.2));
        let exit = Stage::fade().outro.as_ref().map(Timeline::duration);
        assert_eq!(exit, Some(0.16));
    }
}
