//! Seeded Gaussian noise, so the same phonemes always sound the same.

use mareader_nn_core::noise::Normal;

pub(crate) struct Noise {
    inner: Normal,
    gain: f32,
}

impl Noise {
    pub(crate) fn new(seed: u64) -> Self {
        Self {
            inner: Normal::new(seed),
            gain: 1.0,
        }
    }

    pub(crate) fn with_gain(self, gain: f32) -> Self {
        Self { gain, ..self }
    }

    pub(crate) fn fill_normal(&mut self, out: &mut [f32]) {
        let gain = self.gain;
        let mut rest = out;
        if let Some(v) = self.inner.take_spare() {
            let Some((first, tail)) = rest.split_first_mut() else {
                self.inner.put_spare(v);
                return;
            };
            *first = v * gain;
            rest = tail;
        }
        let paired = rest.len() / 2 * 2;
        let units: Vec<f64> = (0..paired).map(|_| self.inner.next_unit()).collect();
        let (pairs, odd) = rest.split_at_mut(paired);
        crate::fast::by_rows(pairs, 2, |i, pair| {
            let (Some(&u), Some(&w), [cos, sin]) = (units.get(2 * i), units.get(2 * i + 1), pair)
            else {
                return;
            };
            let (c, s) = Normal::pair(u, w);
            *cos = c * gain;
            *sin = s * gain;
        });
        if let Some(last) = odd.first_mut() {
            *last = self.normal();
        }
    }

    pub(crate) fn normal(&mut self) -> f32 {
        self.inner.draw() * self.gain
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filling_draws_what_single_draws_would() {
        for (skip, count) in [(0, 70_001), (1, 70_000), (3, 1), (1, 0)] {
            let mut one = Noise::new(9).with_gain(0.5);
            let mut many = Noise::new(9).with_gain(0.5);
            for _ in 0..skip {
                assert_eq!(one.normal(), many.normal());
            }
            let singles: Vec<f32> = (0..count).map(|_| one.normal()).collect();
            let mut filled = vec![0f32; count];
            many.fill_normal(&mut filled);
            assert_eq!(singles, filled);
            assert_eq!(one.normal(), many.normal());
        }
    }
}
