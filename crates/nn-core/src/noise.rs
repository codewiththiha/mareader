//! Seed derivation, SplitMix64 stepping and Box–Muller Gaussian noise.

/// Hash ordered token ids into a reproducible SplitMix64 seed.
pub fn seed(ids: &[u32]) -> u64 {
    ids.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, &id| {
        (h ^ u64::from(id)).wrapping_mul(0x0100_0000_01B3)
    })
}

/// Advance a SplitMix64 state and return its scrambled value.
pub fn next(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}

/// Draw in `(0, 1]`, so Box-Muller never takes the logarithm of zero.
pub fn unit(state: &mut u64) -> f64 {
    ((next(state) >> 11) as f64 + 1.0) / (1u64 << 53) as f64
}

/// Seeded standard-normal generator using paired Box–Muller draws.
#[derive(Clone, Debug)]
pub struct Normal {
    state: u64,
    spare: Option<f32>,
}

impl Normal {
    pub fn new(seed: u64) -> Self {
        Self {
            state: seed,
            spare: None,
        }
    }

    pub fn for_ids(ids: &[u32]) -> Self {
        Self::new(seed(ids))
    }

    pub fn pair(u: f64, w: f64) -> (f32, f32) {
        let radius = (-2.0 * u.ln()).sqrt();
        let angle = std::f64::consts::TAU * w;
        ((radius * angle.cos()) as f32, (radius * angle.sin()) as f32)
    }

    pub fn take_spare(&mut self) -> Option<f32> {
        self.spare.take()
    }

    pub fn put_spare(&mut self, value: f32) {
        self.spare = Some(value);
    }

    pub fn next_unit(&mut self) -> f64 {
        unit(&mut self.state)
    }

    pub fn draw(&mut self) -> f32 {
        if let Some(v) = self.spare.take() {
            return v;
        }
        let u = unit(&mut self.state);
        let w = unit(&mut self.state);
        let (cos, sin) = Self::pair(u, w);
        self.spare = Some(sin);
        cos
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seeds_are_stable_and_ordered() {
        assert_eq!(seed(&[]), 0xCBF2_9CE4_8422_2325);
        assert_eq!(seed(&[1, 2]), seed(&[1, 2]));
        assert_ne!(seed(&[1, 2]), seed(&[2, 1]));
    }

    #[test]
    fn unit_and_normal_draws_follow_expected_bounds_and_moments() {
        let mut state = 0;
        for _ in 0..10_000 {
            let value = unit(&mut state);
            assert!(value > 0.0 && value <= 1.0);
        }
        let mut a = Normal::for_ids(&[1, 2, 3]);
        let mut b = Normal::for_ids(&[1, 2, 3]);
        let sample_a: Vec<f32> = (0..8).map(|_| a.draw()).collect();
        let sample_b: Vec<f32> = (0..8).map(|_| b.draw()).collect();
        assert_eq!(sample_a, sample_b);
        let mut rng = Normal::for_ids(&[7]);
        let draws: Vec<f64> = (0..20_000).map(|_| f64::from(rng.draw())).collect();
        let mean = draws.iter().sum::<f64>() / draws.len() as f64;
        let var = draws.iter().map(|v| (v - mean).powi(2)).sum::<f64>() / draws.len() as f64;
        assert!(mean.abs() < 0.03, "mean {mean}");
        assert!((var - 1.0).abs() < 0.05, "variance {var}");
    }
}
