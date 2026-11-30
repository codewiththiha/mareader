//! Seed derivation and SplitMix64 stepping shared by voice noise.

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
    fn unit_draws_stay_in_the_open_closed_unit_interval() {
        let mut state = 0;
        for _ in 0..10_000 {
            let value = unit(&mut state);
            assert!(value > 0.0 && value <= 1.0);
        }
    }
}
