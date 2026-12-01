//! Seeded Gaussian noise for the flow head.

use mareader_nn_core::noise::Normal;

#[derive(Clone, Debug)]
pub struct Noise {
    inner: Normal,
    std: f32,
}

impl Noise {
    pub fn new(temperature: f32, seed: u64) -> Self {
        Self {
            inner: Normal::new(seed ^ 0x9E37_79B9_7F4A_7C15),
            std: temperature.max(0.0).sqrt(),
        }
    }

    pub fn fill(&mut self, out: &mut [f32]) {
        for x in out {
            *x = match self.std > 0.0 {
                true => self.inner.draw() * self.std,
                false => 0.0,
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn noise_is_seeded_and_silent_when_cold() {
        let (mut a, mut b) = (Noise::new(0.3, 7), Noise::new(0.3, 7));
        let (mut x, mut y) = (vec![0.0; 64], vec![0.0; 64]);
        a.fill(&mut x);
        b.fill(&mut y);
        assert_eq!(x, y);
        let var = x.iter().map(|v| v * v).sum::<f32>() / 64.0;
        assert!(var > 0.1 && var < 0.6, "{var}");
        let mut cold = Noise::new(0.0, 7);
        cold.fill(&mut x);
        assert!(x.iter().all(|&v| v == 0.0));
    }
}
