//! `choreo_perf`: what a moving frame costs, and what the engine leaves behind.

use std::time::{Duration, Instant};

use egui::{Color32, Context, Id, Rect, pos2};
use mareader_choreo::{DriftSpec, Effect, Idle, Life, Recipe};
use mareader_settings::MotionSettings;
use mareader_ui_egui::shared::{engine, ghost, motion};
use mareader_ui_egui::z_order::{self, Tier};

/// How many times the engine is sampled for the timing.
const SAMPLES: u32 = 400_000;
/// How many frames the front end is asked for.
const FRAMES: u32 = 2_000;
/// What one frame may cost at 60 Hz, in nanoseconds.
const FRAME_NS: u128 = 16_666_667;
/// What sweeping one layer may cost per frame, in nanoseconds.
const GHOST_NS: u128 = 166_667;
/// Shapes a menu paints, and shapes a full floating surface paints.
const SMALL: usize = 300;
const LARGE: usize = 3_000;
/// The engine's part of a frame, in parts per million.
const SHARE_PPM: u128 = 10_000;
/// What the engine may cost for one moving subject, in nanoseconds.
const SUBJECT_NS: u128 = 5_000;
/// The heap a moving subject may leave behind, in bytes.
const HEAP_BYTES: u64 = 4 << 20;
/// The entrance the front end plays, long enough to cover every frame.
const ENTRANCE_SECS: f64 = 5.0;

/// The subject the engine moves: an entrance, an idle drift and an exit.
fn subject() -> Life {
    let mut entrance = Recipe::new();
    entrance.fade_in(0.3).pop_in(0.84, 0.3);
    let mut exit = Recipe::new();
    exit.fade_out(0.24).rise(-10.0, 0.24);
    let mut life = Life::new();
    life.with_intro(entrance.build())
        .with_idle(Idle::Drift {
            spec: DriftSpec::SATELLITE,
            seed: 7,
        })
        .with_outro(exit.build())
        .enter_at(0.0);
    life
}

/// Runs `body` twice: once to warm the pages, once for the answer.
fn twice(mut body: impl FnMut()) -> Duration {
    body();
    let start = Instant::now();
    body();
    start.elapsed()
}

/// The engine's own cost for one moving subject, in nanoseconds.
fn engine_ns(life: &Life) -> u128 {
    let mut sum = 0.0f32;
    let took = twice(|| {
        for step in 0..SAMPLES {
            let now = f64::from(step) * 0.0005;
            sum += life.sample(now).opacity;
        }
    });
    std::hint::black_box(sum);
    took.as_nanos() / u128::from(SAMPLES)
}

/// One front-end frame with a moving subject.
fn frame_once(ctx: &Context, id: Id, settings: &MotionSettings, now: f64, in_frame: &mut u128) {
    let input = egui::RawInput {
        time: Some(now),
        ..Default::default()
    };
    let mut full = ctx.run_ui(input, |ui| {
        let ctx = ui.ctx();
        motion::set(ctx, settings, false);
        engine::enter(
            ctx,
            id,
            Effect::FadeIn {
                secs: ENTRANCE_SECS,
            },
        );
        let mark = Instant::now();
        let (frame, moving) = engine::frame(ctx, id);
        *in_frame += mark.elapsed().as_nanos();
        let rect = engine::moved(Rect::from_min_max(pos2(0.0, 0.0), pos2(120.0, 40.0)), frame);
        let colour = engine::faded(Color32::from_rgb(200, 200, 200), frame);
        ui.painter().rect_filled(rect, 0.0, colour);
        std::hint::black_box(moving);
    });
    full.textures_delta.clear();
}

/// The front end's cost for a frame with a moving subject.
///
/// The first number is the whole frame; the second is the engine's part.
fn front_ns() -> (u128, u128) {
    let ctx = Context::default();
    let id = Id::unique("choreo-perf");
    let settings = MotionSettings::default();
    let mut warm = 0u128;
    for step in 0..FRAMES {
        frame_once(&ctx, id, &settings, f64::from(step) * 0.001, &mut warm);
    }
    let mut in_frame = 0u128;
    let start = Instant::now();
    for step in 0..FRAMES {
        frame_once(&ctx, id, &settings, f64::from(step) * 0.001, &mut in_frame);
    }
    let took = start.elapsed();
    (
        took.as_nanos() / u128::from(FRAMES),
        in_frame / u128::from(FRAMES),
    )
}

/// What one sweep pass costs a layer: copying it, then replaying it.
///
/// The copy is what a surface pays every frame while it is on screen; the
/// replay is what it pays while it leaves.
fn ghost_ns(shapes: usize) -> (u128, u128) {
    const ROUNDS: u128 = 200;
    let ctx = Context::default();
    let layer = z_order::layer(
        Tier::FloatingTool,
        Id::unique(("choreo-perf-ghost", shapes)),
    );
    let input = egui::RawInput {
        time: Some(1.0),
        ..Default::default()
    };
    let mut copy = 0u128;
    let mut replay = 0u128;
    let mut full = ctx.run_ui(input, |ui| {
        let ctx = ui.ctx();
        z_order::register(ctx, Tier::FloatingTool, layer);
        let painter = ctx.layer_painter(layer);
        for at in 0..shapes {
            let (row, col) = (at / 60, at % 60);
            let min = pos2(col as f32 * 8.0, row as f32 * 8.0);
            painter.rect_filled(
                Rect::from_min_size(min, egui::vec2(7.0, 7.0)),
                0.0,
                Color32::GRAY,
            );
        }
        let held = ghost::copy(ctx, layer).expect("it painted");
        let mark = Instant::now();
        for _ in 0..ROUNDS {
            std::hint::black_box(ghost::copy(ctx, layer));
        }
        copy = mark.elapsed().as_nanos() / ROUNDS;
        let mark = Instant::now();
        for _ in 0..ROUNDS {
            ghost::clear(ctx, layer);
            ghost::paint_with(ctx, layer, &held, 0.5, |_| {});
        }
        replay = mark.elapsed().as_nanos() / ROUNDS;
    });
    full.textures_delta.clear();
    (copy, replay)
}

/// The heap the engine leaves behind over many samples, in bytes.
fn heap() -> Option<(u64, u64)> {
    let life = subject();
    let before = resident()?;
    let mut sum = 0.0f32;
    for step in 0..SAMPLES {
        let now = f64::from(step) * 0.0005;
        sum += life.sample(now).opacity;
    }
    std::hint::black_box(sum);
    let after = resident()?;
    Some((before, after))
}

/// This process's resident memory, in bytes.
fn resident() -> Option<u64> {
    #[cfg(target_os = "macos")]
    {
        let pid = std::process::id().to_string();
        let out = std::process::Command::new("footprint")
            .arg(&pid)
            .output()
            .ok()?;
        let text = String::from_utf8_lossy(&out.stdout);
        let mut words = text.split_whitespace().skip_while(|w| *w != "Footprint:");
        let n: f64 = words.nth(1)?.parse().ok()?;
        let unit = words.next()?;
        Some(match unit {
            "KB" => (n * 1024.0) as u64,
            "MB" => (n * 1024.0 * 1024.0) as u64,
            "GB" => (n * 1024.0 * 1024.0 * 1024.0) as u64,
            _ => return None,
        })
    }
    #[cfg(not(target_os = "macos"))]
    {
        let text = std::fs::read_to_string("/proc/self/status").ok()?;
        let line = text.lines().find(|l| l.starts_with("VmRSS:"))?;
        let kib: f64 = line.split_whitespace().nth(1)?.parse().ok()?;
        Some((kib * 1024.0) as u64)
    }
}

/// One row of the report, and whether it held.
fn row(what: &str, measured: String, budget: String, held: bool) -> bool {
    let mark = if held { "yes" } else { "**no**" };
    println!("| {what} | {measured} | {budget} | {mark} |");
    held
}

fn main() -> Result<(), String> {
    let life = subject();
    let engine = engine_ns(&life);
    let replaced = before_ns();
    let (frame, in_frame) = front_ns();
    let heap = heap();
    println!("| Measure | Measured | Budget | Held |");
    println!("|---|---|---|---|");
    let mut held = Vec::new();
    held.push(row(
        "The engine's evaluation of a moving subject",
        format!("{engine} ns"),
        format!("{SUBJECT_NS} ns"),
        engine <= SUBJECT_NS,
    ));
    held.push(row(
        "The maths the engine replaced",
        format!("{replaced} ns"),
        "for the record".to_owned(),
        true,
    ));
    let added = engine.saturating_sub(replaced);
    held.push(row(
        "What the engine adds to a moving subject",
        format!("{added} ns"),
        format!("{} ns", FRAME_NS / 100),
        added <= FRAME_NS / 100,
    ));
    held.push(row(
        "A front-end frame with a moving subject",
        format!("{frame} ns"),
        format!("{FRAME_NS} ns"),
        frame <= FRAME_NS,
    ));
    let share = in_frame * 1_000_000 / FRAME_NS;
    held.push(row(
        "The engine's part of a 60 Hz frame",
        format!("{share} ppm"),
        format!("{SHARE_PPM} ppm"),
        share <= SHARE_PPM,
    ));
    for (what, shapes) in [("a menu", SMALL), ("a full window", LARGE)] {
        let (copy, replay) = ghost_ns(shapes);
        held.push(row(
            &format!("Copying {what}'s paint ({shapes} shapes)"),
            format!("{copy} ns"),
            format!("{GHOST_NS} ns"),
            copy <= GHOST_NS,
        ));
        held.push(row(
            &format!("Replaying {what}'s paint ({shapes} shapes)"),
            format!("{replay} ns"),
            format!("{GHOST_NS} ns"),
            replay <= GHOST_NS,
        ));
    }
    if let Some((start, end)) = heap {
        let grew = end.saturating_sub(start);
        held.push(row(
            "The heap after 400,000 samples",
            format!("{:.2} MiB", grew as f64 / (1024.0 * 1024.0)),
            format!("{:.0} MiB", HEAP_BYTES as f64 / (1024.0 * 1024.0)),
            grew <= HEAP_BYTES,
        ));
    } else {
        println!("| The heap after 400,000 samples | not measured | - | - |");
    }
    if held.iter().all(|h| *h) {
        Ok(())
    } else {
        Err("the motion engine missed a budget".into())
    }
}

/// The maths the engine replaced, kept to time what changed.
///
/// Copied from the appearance crate before the engine existed, so the two can
/// be measured side by side.
mod before {
    use std::f32::consts::{GOLDEN_RATIO, SQRT_2, TAU};

    /// One slot's entrance: seconds, stagger, distance, from-scale, damping.
    const SPEC: (f32, f32, f32, f32, f32) = (0.30, 0.042, 7.0, 0.84, 0.66);
    /// The drift's reach and rate: x, y, hertz.
    const DRIFT: (f32, f32, f32) = (1.15, 1.85, 0.27);

    /// Cubic ease-out over `0..=1`.
    pub fn ease_out(value: f32) -> f32 {
        let x = value.clamp(0.0, 1.0);
        1.0 - (1.0 - x).powi(3)
    }

    /// Unit-interval damped spring (`0..=1`), overshooting when `zeta < 1`.
    pub fn spring(zeta: f32, progress: f32) -> f32 {
        if progress <= 0.0 {
            return 0.0;
        }
        if progress >= 1.0 {
            return 1.0;
        }
        let z = zeta.clamp(0.15, 0.999);
        let w = 6.0 / z;
        let wd = w * (1.0 - z * z).sqrt();
        let sample =
            |t: f32| 1.0 - (-z * w * t).exp() * ((wd * t).cos() + (z * w / wd) * (wd * t).sin());
        sample(progress) + (1.0 - sample(1.0)) * progress
    }

    /// The entrance of `slot` at `elapsed`: offset, scale and alpha.
    pub fn intro(elapsed: f32, slot: usize) -> ([f32; 2], f32, f32) {
        let (duration, stagger, distance, from_scale, damping) = SPEC;
        let local = elapsed - slot as f32 * stagger;
        if local <= 0.0 {
            return ([0.0, -distance], from_scale, 0.0);
        }
        if local >= duration {
            return ([0.0, 0.0], 1.0, 1.0);
        }
        let u = (local / duration).clamp(0.0, 1.0);
        let s = spring(damping, u);
        let alpha = ease_out((u * 1.6).clamp(0.0, 1.0));
        (
            [0.0, -distance * (1.0 - s)],
            from_scale + (1.0 - from_scale) * s,
            alpha,
        )
    }

    /// The drift of `seed` at `time`.
    pub fn drift(time: f64, seed: u32) -> [f32; 2] {
        let (amp_x, amp_y, rate_hz) = DRIFT;
        let h0 = mix(seed ^ 0x9e37_79b9);
        let h1 = mix(h0.wrapping_add(0x85eb_ca6b));
        let h2 = mix(h1.wrapping_add(0xc2b2_ae35));
        let detune_x = 0.84 + 0.32 * unit(h0);
        let detune_y = 0.82 + 0.36 * unit(h1);
        let wx = TAU * rate_hz * detune_x;
        let wy = TAU * rate_hz * detune_y * 1.09;
        let t = (time % 3600.0) as f32;
        let p0 = TAU * unit(h0 >> 8);
        let p1 = TAU * unit(h1 >> 8);
        let p2 = TAU * unit(h2 >> 8);
        let p3 = TAU * unit(h2.rotate_left(13));
        let dx = 0.56 * (wx * t + p0).sin()
            + 0.29 * (wx * GOLDEN_RATIO * t + p1).sin()
            + 0.15 * (wx * SQRT_2 * t + p2).cos();
        let dy = 0.54 * (wy * t + p1).sin()
            + 0.31 * (wy * SQRT_2 * t + p3).sin()
            + 0.15 * (wy * GOLDEN_RATIO * t + p0).cos();
        [dx * amp_x, dy * amp_y]
    }

    fn mix(mut x: u32) -> u32 {
        x ^= x >> 16;
        x = x.wrapping_mul(0x7feb_352d);
        x ^= x >> 15;
        x = x.wrapping_mul(0x846c_a68b);
        x ^ (x >> 16)
    }

    fn unit(hash: u32) -> f32 {
        (hash & 0xffff) as f32 / 65535.0
    }
}

/// The maths the engine replaced, timed the same way.
fn before_ns() -> u128 {
    let mut sum = 0.0f32;
    let took = twice(|| {
        for step in 0..SAMPLES {
            let now = f64::from(step) * 0.0005;
            let (offset, scale, alpha) = before::intro(now as f32, 0);
            let drift = before::drift(now, 7);
            sum += alpha + scale + offset[1] + drift[0];
        }
    });
    std::hint::black_box(sum);
    took.as_nanos() / u128::from(SAMPLES)
}
