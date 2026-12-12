//! Idle motion: what a settled subject keeps doing while it waits.
//!
//! The drift is quasi-periodic on purpose: neighbours never move in lockstep.

use std::f32::consts::{GOLDEN_RATIO, SQRT_2, TAU};

use crate::curves::Wave;
use crate::frame::Frame;

/// The reach and rate of an idle drift.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DriftSpec {
    /// Peak horizontal excursion in points.
    pub amp_x: f32,
    /// Peak vertical excursion in points.
    pub amp_y: f32,
    /// Base cycle rate in Hz before per-seed detuning.
    pub rate_hz: f32,
}

impl DriftSpec {
    /// Gentle organic float for satellite pills.
    pub const SATELLITE: Self = Self {
        amp_x: 1.15,
        amp_y: 1.85,
        rate_hz: 0.27,
    };

    /// No float at all: the frame rests where its intro left it.
    pub const STILL: Self = Self {
        amp_x: 0.0,
        amp_y: 0.0,
        rate_hz: 0.0,
    };

    /// Slightly livelier, independent float for attempt hearts.
    pub const HEART: Self = Self {
        amp_x: 1.05,
        amp_y: 2.15,
        rate_hz: 0.33,
    };
}

/// Unbalanced 2D drift from three incommensurate harmonics (`1`, `√2`, `φ`).
///
/// Each `seed` detunes base frequencies and phases so neighbours never move
/// in mechanical balance or synchronous lockstep.
pub fn drift(time: f64, seed: u32, spec: DriftSpec) -> [f32; 2] {
    if spec.amp_x <= 0.0 && spec.amp_y <= 0.0 {
        return [0.0, 0.0];
    }
    let h0 = mix(seed ^ 0x9e37_79b9);
    let h1 = mix(h0.wrapping_add(0x85eb_ca6b));
    let h2 = mix(h1.wrapping_add(0xc2b2_ae35));
    let detune_x = 0.84 + 0.32 * unit(h0);
    let detune_y = 0.82 + 0.36 * unit(h1);
    let wx = TAU * spec.rate_hz * detune_x;
    let wy = TAU * spec.rate_hz * detune_y * 1.09;
    // Wrap time gently so f32 precision stays crisp across multi-hour sessions.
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
    [dx * spec.amp_x, dy * spec.amp_y]
}

/// What a settled subject does while it waits.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Idle {
    /// Nothing at all.
    #[default]
    None,
    /// The quasi-periodic float.
    Drift {
        /// The reach and rate of the drift.
        spec: DriftSpec,
        /// The seed that detunes this one subject.
        seed: u32,
    },
    /// A slow in-and-out breath.
    Breath {
        /// How much the breath changes the size, as a fraction.
        amp: f32,
        /// How long one breath takes, in seconds.
        secs: f64,
    },
    /// A slow fade between a floor and full, leaving the size alone.
    Pulse {
        /// The lowest opacity, at rest.
        floor: f32,
        /// How long one pulse takes, in seconds.
        secs: f64,
    },
}

impl Idle {
    /// The idle's own motion at `now`.
    ///
    /// The drift rides on top of whatever else is happening; the breath
    /// scales whatever else is happening.
    pub fn at(self, now: f64) -> Frame {
        match self {
            Idle::None => Frame::IDENTITY,
            Idle::Drift { spec, seed } => {
                let [x, y] = drift(now, seed, spec);
                Frame {
                    offset: [x, y],
                    ..Frame::IDENTITY
                }
            }
            Idle::Breath { amp, secs } => {
                let period = if secs > 0.0 { secs } else { 1.0 };
                let scale = Wave {
                    amp,
                    rate_hz: 1.0 / period,
                    phase: 0.0,
                    bias: 1.0,
                    cosine: false,
                }
                .at(now);
                Frame {
                    scale: [scale, scale],
                    ..Frame::IDENTITY
                }
            }
            Idle::Pulse { floor, secs } => {
                let period = if secs > 0.0 { secs } else { 1.0 };
                let opacity = Wave {
                    amp: -(1.0 - floor) / 2.0,
                    rate_hz: 1.0 / period,
                    phase: 0.0,
                    bias: (floor + 1.0) / 2.0,
                    cosine: true,
                }
                .at(now);
                Frame {
                    opacity,
                    ..Frame::IDENTITY
                }
            }
        }
    }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_drift_stays_bounded() {
        let spec = DriftSpec::HEART;
        for step in 0..120 {
            let t = f64::from(step) * 0.17;
            let [x, y] = drift(t, 1, spec);
            assert!(x.abs() <= spec.amp_x + 1e-4 && y.abs() <= spec.amp_y + 1e-4);
        }
    }

    #[test]
    fn two_seeds_do_not_move_together() {
        let spec = DriftSpec::HEART;
        let a = drift(1.3, 10, spec);
        let b = drift(1.3, 11, spec);
        assert!((a[0] - b[0]).abs() + (a[1] - b[1]).abs() > 0.25);
    }

    #[test]
    fn the_drift_is_not_a_balanced_sine_mirror() {
        let spec = DriftSpec::HEART;
        let a = drift(1.3, 10, spec);
        let half = 0.5 / f64::from(spec.rate_hz);
        let later = drift(1.3 + half, 10, spec);
        assert!((a[1] + later[1]).abs() > 0.08);
    }

    #[test]
    fn no_idle_moves_nothing() {
        let frame = Idle::None.at(3.0);
        assert_eq!(frame, Frame::IDENTITY);
    }

    #[test]
    fn a_drift_moves_the_offset() {
        let frame = Idle::Drift {
            spec: DriftSpec::SATELLITE,
            seed: 4,
        }
        .at(1.3);
        assert!(frame.offset[0].abs() > 0.0 || frame.offset[1].abs() > 0.0);
        assert_eq!(frame.scale, [1.0, 1.0], "a drift does not scale");
    }

    #[test]
    fn a_breath_scales_but_does_not_move() {
        let frame = Idle::Breath {
            amp: 0.05,
            secs: 2.0,
        }
        .at(0.5);
        assert!(frame.scale[0] > 1.0, "the breath is at its widest");
        assert_eq!(frame.offset, [0.0, 0.0]);
    }

    #[test]
    fn a_breath_comes_back_round() {
        let start = Idle::Breath {
            amp: 0.05,
            secs: 2.0,
        }
        .at(0.0);
        let later = Idle::Breath {
            amp: 0.05,
            secs: 2.0,
        }
        .at(2.0);
        assert!((start.scale[0] - later.scale[0]).abs() < 1e-5);
    }

    #[test]
    fn a_pulse_fades_between_floor_and_full_without_scaling() {
        let pulse = Idle::Pulse {
            floor: 0.3,
            secs: 1.6,
        };
        assert!((pulse.at(0.0).opacity - 0.3).abs() < 1e-4);
        assert!((pulse.at(0.8).opacity - 1.0).abs() < 1e-4);
        assert!((pulse.at(1.6).opacity - 0.3).abs() < 1e-3);
        assert_eq!(pulse.at(0.4).scale, [1.0, 1.0]);
        assert_eq!(pulse.at(0.4).offset, [0.0, 0.0]);
    }
}
