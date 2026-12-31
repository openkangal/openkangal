// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a fluid or a solid is at each temperature.

use crate::Fluid;

/// Density, viscosity, conductivity and heat capacity at evenly spaced temperatures,
/// with straight lines between: of the volume of a kilogram, so that an ideal gas is
/// met exactly, and of the others themselves. Beyond the ends they stay what they are
/// there.
#[derive(Clone, Debug, PartialEq)]
pub struct OverTemperature {
    low: f64,
    step: f64,
    /// m³/kg, Pa s, W/(m K), J/(kg K).
    rows: Vec<[f64; 4]>,
    /// J/kg at each row, counted so that a matter with one capacity has none at the zero
    /// of the scale.
    holds: Vec<f64>,
}

const VOLUME: usize = 0;
const VISCOSITY: usize = 1;
const CONDUCTIVITY: usize = 2;
const CAPACITY: usize = 3;

impl OverTemperature {
    /// Asks `of` at `steps + 1` temperatures from `low` to `high`, in the scale of the
    /// case. `None` where a value is not above zero or the range is none.
    pub fn new(
        [low, high]: [f64; 2],
        steps: usize,
        of: impl Fn(f64) -> Fluid,
    ) -> Option<OverTemperature> {
        let step = (high - low) / steps.max(1) as f64;
        if !(step > 0.0 && step.is_finite() && low.is_finite()) {
            return None;
        }
        let rows: Vec<[f64; 4]> = (0..=steps.max(1))
            .map(|i| of(low + step * i as f64))
            .map(|f| {
                [
                    1.0 / f.density,
                    f.viscosity,
                    f.conductivity,
                    f.heat_capacity,
                ]
            })
            .collect();
        if !rows.iter().flatten().all(|v| *v > 0.0 && v.is_finite()) {
            return None;
        }
        let mut holds = vec![rows[0][CAPACITY] * low];
        for pair in rows.windows(2) {
            let mean = 0.5 * (pair[0][CAPACITY] + pair[1][CAPACITY]);
            holds.push(holds[holds.len() - 1] + step * mean);
        }
        Some(OverTemperature {
            low,
            step,
            rows,
            holds,
        })
    }

    /// The temperatures it knows.
    pub fn range(&self) -> [f64; 2] {
        [
            self.low,
            self.low + self.step * (self.rows.len() - 1) as f64,
        ]
    }

    /// The row below `t` and how far on the way to the next it is.
    fn place(&self, t: f64) -> (usize, f64) {
        let last = (self.rows.len() - 1) as f64;
        let x = ((t - self.low) / self.step).clamp(0.0, last);
        let row = (x as usize).min(self.rows.len() - 2);
        (row, x - row as f64)
    }

    fn at(&self, which: usize, t: f64) -> f64 {
        let (row, on) = self.place(t);
        let [a, b] = [self.rows[row][which], self.rows[row + 1][which]];
        a + (b - a) * on
    }

    /// kg/m³.
    pub fn density(&self, t: f64) -> f64 {
        1.0 / self.at(VOLUME, t)
    }

    /// Pa s.
    pub fn viscosity(&self, t: f64) -> f64 {
        self.at(VISCOSITY, t)
    }

    /// W/(m K).
    pub fn conductivity(&self, t: f64) -> f64 {
        self.at(CONDUCTIVITY, t)
    }

    /// J/(kg K).
    pub fn heat_capacity(&self, t: f64) -> f64 {
        self.at(CAPACITY, t)
    }

    /// J/kg.
    pub fn enthalpy(&self, t: f64) -> f64 {
        let [low, high] = self.range();
        if t < low {
            return self.holds[0] + self.rows[0][CAPACITY] * (t - low);
        }
        let last = self.rows.len() - 1;
        if t > high {
            return self.holds[last] + self.rows[last][CAPACITY] * (t - high);
        }
        let (row, on) = self.place(t);
        let [a, b] = [self.rows[row][CAPACITY], self.rows[row + 1][CAPACITY]];
        self.holds[row] + self.step * on * (a + 0.5 * (b - a) * on)
    }

    /// The heat between two temperatures over their difference, J/(kg K).
    pub fn mean_capacity(&self, a: f64, b: f64) -> f64 {
        // Nearer than this the difference of two large numbers says little.
        const NEAR: f64 = 1e-3;
        if (a - b).abs() < NEAR * self.step {
            return self.heat_capacity(0.5 * (a + b));
        }
        (self.enthalpy(a) - self.enthalpy(b)) / (a - b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Its capacity grows by 1 J/(kg K) with each degree.
    fn growing() -> OverTemperature {
        let of = |t: f64| Fluid {
            density: 100_000.0 / (287.0 * (t + 273.15)),
            heat_capacity: 1000.0 + t,
            ..Fluid::AIR
        };
        OverTemperature::new([0.0, 1000.0], 100, of).unwrap()
    }

    #[test]
    fn heat_is_the_sum_of_the_capacities() {
        let m = growing();
        let exact = |t: f64| 1000.0 * t + 0.5 * t * t;
        for t in [0.0, 3.0, 10.0, 455.5, 1000.0] {
            assert!((m.enthalpy(t) - exact(t)).abs() < 1e-6, "{t}");
        }
        let mean = m.mean_capacity(100.0, 300.0);
        assert!((mean - 1200.0).abs() < 1e-9);
        assert!((m.mean_capacity(200.0, 200.0) - 1200.0).abs() < 1e-9);
        // Beyond the ends the capacity stays.
        assert!((m.enthalpy(1100.0) - m.enthalpy(1000.0) - 2000.0 * 100.0).abs() < 1e-6);
        assert!((m.enthalpy(-10.0) + 10_000.0).abs() < 1e-9);
    }

    #[test]
    fn an_ideal_gas_is_met_between_the_rows() {
        let m = growing();
        for t in [1.0, 333.3, 999.0] {
            let exact = 100_000.0 / (287.0 * (t + 273.15));
            assert!((m.density(t) / exact - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn values_that_cannot_be_are_refused() {
        let bad = |t: f64| Fluid {
            viscosity: 1.0 - t,
            ..Fluid::WATER
        };
        assert!(OverTemperature::new([0.0, 2.0], 4, bad).is_none());
        assert!(OverTemperature::new([5.0, 5.0], 4, |_| Fluid::WATER).is_none());
    }
}
