// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lithium that spreads in a round particle, in shells of equal thickness.

use super::three;

const SHELLS: usize = 24;

#[derive(Clone, Debug)]
pub(super) struct Particle {
    radius: f64,
    diffusion: f64,
    /// mol/m³ in each shell from the middle out.
    inside: Vec<f64>,
}

impl Particle {
    pub fn even(radius: f64, diffusion: f64, c: f64) -> Particle {
        Particle {
            radius,
            diffusion,
            inside: vec![c; SHELLS],
        }
    }

    /// `out`: mol/(m² s) that leave through the surface during `step`.
    pub fn pass(&mut self, out: f64, step: f64) {
        let h = self.radius / SHELLS as f64;
        let area = |k: usize| (k as f64 * h).powi(2);
        let volume = |k: usize| (((k + 1) as f64).powi(3) - (k as f64).powi(3)) * h.powi(3) / 3.0;
        let mut low = vec![0.0; SHELLS];
        let mut high = vec![0.0; SHELLS];
        let mut mid = vec![1.0; SHELLS];
        for k in 0..SHELLS {
            let over = step * self.diffusion / (h * volume(k));
            if k > 0 {
                low[k] = -over * area(k);
            }
            if k + 1 < SHELLS {
                high[k] = -over * area(k + 1);
            }
            mid[k] -= low[k] + high[k];
        }
        let last = SHELLS - 1;
        self.inside[last] -= step * out * area(SHELLS) / volume(last);
        three(&low, &mut mid, &high, &mut self.inside);
    }

    /// At the surface while `out` leaves through it: the parabola through
    /// the two outer shells with that slope at the end.
    pub fn surface(&self, out: f64) -> f64 {
        let h = self.radius / SHELLS as f64;
        let [a, b] = [self.inside[SHELLS - 1], self.inside[SHELLS - 2]];
        let slope = -out / self.diffusion;
        // c = s + slope y + q y², y from the surface inwards negative.
        (9.0 * a - b) / 8.0 + 3.0 / 8.0 * slope * h
    }

    pub fn mean(&self) -> f64 {
        let part = |k: usize| ((k + 1) as f64).powi(3) - (k as f64).powi(3);
        let sum: f64 = self
            .inside
            .iter()
            .enumerate()
            .map(|(k, c)| part(k) * c)
            .sum();
        sum / (SHELLS as f64).powi(3)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// After a while the surface stands `j R / 5 D` below the mean.
    #[test]
    fn a_steady_flow_out() {
        let (r, d, j) = (5e-6, 1e-14, 1e-6);
        let mut p = Particle::even(r, d, 20000.0);
        for _ in 0..4000 {
            p.pass(j, 1.0);
        }
        let gone = 3.0 * j / r * 4000.0;
        assert!((20000.0 - p.mean() - gone).abs() < 1e-6 * gone);
        let below = p.mean() - p.surface(j);
        assert!((below / (j * r / (5.0 * d)) - 1.0).abs() < 0.005, "{below}");
    }
}
