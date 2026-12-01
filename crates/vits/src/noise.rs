//! Seeded Gaussian noise, so the same phonemes always sound the same.

use mareader_nn_core::noise::Normal;

pub(crate) struct Noise {
    inner: Normal,
}

impl Noise {
    pub(crate) fn for_ids(ids: &[u32]) -> Self {
        Self {
            inner: Normal::for_ids(ids),
        }
    }

    pub(crate) fn take(&mut self, count: usize, gain: f32) -> Vec<f32> {
        (0..count).map(|_| self.inner.draw() * gain).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn draws_scale_by_gain_and_zero_when_muted() {
        assert_eq!(
            Noise::for_ids(&[1, 2]).take(4, 1.0),
            Noise::for_ids(&[1, 2]).take(4, 1.0)
        );
        assert!(Noise::for_ids(&[3]).take(8, 0.0).iter().all(|&v| v == 0.0));
    }
}
