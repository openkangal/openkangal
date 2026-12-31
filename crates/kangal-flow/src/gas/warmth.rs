// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the warmth of a gas costs: its heat capacity, the same at all temperatures or
//! growing with them as in burnt gas, and what follows from it at one temperature.

use super::Gas;
use kangal_burn::{Mixture, HOTTEST};

/// Rounds that look for a temperature, and how near is near enough, over it.
const LOOKED: usize = 20;
const NEAR: f64 = 1e-13;
/// Where the one heat capacity of a gas with a curve is told, K.
const USUAL: f64 = 298.15;

/// A heat capacity at constant pressure over the temperature: two polynomials of the
/// fourth degree, one below and one above a temperature, as tables of gases give them.
/// Beyond its ends it stays what it is there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeatCurve {
    /// The lowest temperature, that of the change, the highest, K.
    between: [f64; 3],
    /// J/(kg K), by the power of the temperature.
    parts: [[f64; 5]; 2],
    /// Heat capacities at the ends.
    ends: [f64; 2],
    /// What makes the pieces of the enthalpy and of the entropy one line: below the
    /// lowest temperature, in both parts, above the highest.
    enthalpy: [f64; 4],
    entropy: [f64; 4],
}

fn power(a: &[f64; 5], t: f64) -> f64 {
    a.iter().rev().fold(0.0, |sum, a| sum * t + a)
}

/// The integral of the polynomial from zero.
fn summed(a: &[f64; 5], t: f64) -> f64 {
    let own = |sum: f64, (i, a): (usize, &f64)| sum * t + a / (i as f64 + 1.0);
    a.iter().enumerate().rev().fold(0.0, own) * t
}

/// The integral of the polynomial over the temperature.
fn over(a: &[f64; 5], t: f64) -> f64 {
    let own = |sum: f64, (i, a): (usize, &f64)| sum * t + a / (i as f64 + 1.0);
    a[0] * t.ln() + a[1..].iter().enumerate().rev().fold(0.0, own) * t
}

impl HeatCurve {
    /// `between`: the lowest temperature, that of the change and the highest, K;
    /// `parts`: J/(kg K) by the power of the temperature, below the change and above.
    /// `None` where the temperatures do not rise or a heat capacity is not positive.
    pub fn new(between: [f64; 3], parts: [[f64; 5]; 2]) -> Option<HeatCurve> {
        let [low, change, high] = between;
        let ends = [power(&parts[0], low), power(&parts[1], high)];
        let rises = low > 0.0 && low < change && change < high && high.is_finite();
        let good = |k: usize, t: f64| power(&parts[k], t) > 0.0;
        let step =
            |k: usize, i: i32| between[k] + (between[k + 1] - between[k]) * f64::from(i) / 32.0;
        let whole = [0, 1]
            .into_iter()
            .all(|k| (0..=32).all(|i| good(k, step(k, i))));
        if !rises || !whole {
            return None;
        }
        let line = |of: fn(&[f64; 5], f64) -> f64, begins: f64, goes: fn(f64) -> f64| {
            let first = begins - of(&parts[0], low);
            let second = first + of(&parts[0], change) - of(&parts[1], change);
            let third = second + of(&parts[1], high) - ends[1] * goes(high);
            [first, second, third]
        };
        let [a, b, c] = line(summed, ends[0] * low, |t| t);
        let [d, e, f] = line(over, ends[0] * low.ln(), f64::ln);
        Some(HeatCurve {
            between,
            parts,
            ends,
            enthalpy: [0.0, a, b, c],
            entropy: [0.0, d, e, f],
        })
    }

    /// Which piece holds at a temperature.
    fn piece(&self, t: f64) -> usize {
        self.between.iter().filter(|b| t > **b).count()
    }

    fn capacity(&self, t: f64) -> f64 {
        match self.piece(t) {
            0 => self.ends[0],
            3 => self.ends[1],
            k => power(&self.parts[k - 1], t),
        }
    }

    /// J/kg, from absolute zero as if the curve went on evenly there.
    fn enthalpy(&self, t: f64) -> f64 {
        let k = self.piece(t);
        self.enthalpy[k]
            + match k {
                0 => self.ends[0] * t,
                3 => self.ends[1] * t,
                k => summed(&self.parts[k - 1], t),
            }
    }

    /// J/(kg K), at the same pressure, but for a constant.
    pub(super) fn entropy(&self, t: f64) -> f64 {
        let k = self.piece(t);
        self.entropy[k]
            + match k {
                0 => self.ends[0] * t.ln(),
                3 => self.ends[1] * t.ln(),
                k => over(&self.parts[k - 1], t),
            }
    }
}

impl Gas {
    /// A mixture that does not change any more, such as burnt gas: its own weight, and
    /// its heat capacity over the temperature. It rubs and conducts as air does, of which
    /// burnt gas is mostly made. `None` for a mixture of nothing.
    pub fn of_mixture(mixture: &Mixture) -> Option<Gas> {
        let mass = mixture.mass();
        if mass <= 0.0 {
            return None;
        }
        let parts = mixture
            .heat_numbers()
            .map(|[a, b, c, d, e, _]| [a, b, c, d, e]);
        let curve = HeatCurve::new([mixture.lowest(), kangal_burn::MEET, HOTTEST], parts)?;
        Some(Gas {
            gas_constant: kangal_burn::R * mixture.amount() / mass,
            heat_capacity: curve.capacity(USUAL),
            warms: Some(curve),
            ..Gas::AIR
        })
    }

    /// At constant pressure, J/(kg K).
    pub fn heat_capacity_at(&self, temperature: f64) -> f64 {
        match &self.warms {
            None => self.heat_capacity,
            Some(c) => c.capacity(temperature),
        }
    }

    /// Heat capacity at constant pressure over that at constant volume.
    pub fn heat_ratio_at(&self, temperature: f64) -> f64 {
        let cp = self.heat_capacity_at(temperature);
        cp / (cp - self.gas_constant)
    }

    /// J/kg, counted so that a gas with one heat capacity has none at absolute zero.
    pub fn enthalpy(&self, temperature: f64) -> f64 {
        match &self.warms {
            None => self.heat_capacity * temperature,
            Some(c) => c.enthalpy(temperature),
        }
    }

    /// The temperature with this enthalpy, K.
    pub fn at_enthalpy(&self, enthalpy: f64) -> f64 {
        match &self.warms {
            None => enthalpy / self.heat_capacity,
            Some(_) => self.found(enthalpy, 0.0),
        }
    }

    /// The temperature with this inner energy, J/kg, K.
    pub(super) fn at_energy(&self, energy: f64) -> f64 {
        match &self.warms {
            None => energy / (self.heat_capacity - self.gas_constant),
            Some(_) => self.found(energy, self.gas_constant),
        }
    }

    /// Where the enthalpy less `less` J/(kg K) times the temperature is `goal`. Both rise
    /// with the temperature, so that Newton's way is sure enough.
    fn found(&self, goal: f64, less: f64) -> f64 {
        let slope = |t: f64| self.heat_capacity_at(t) - less;
        let mut t = goal / slope(0.0);
        for _ in 0..LOOKED {
            let step = (goal - self.enthalpy(t) + less * t) / slope(t);
            t += step;
            if step.abs() <= NEAR * t.abs() {
                break;
            }
        }
        t
    }

    /// What the pressure is multiplied by when the gas goes from one temperature to
    /// another without losses and without heat.
    pub fn pressed_by(&self, from: f64, to: f64) -> f64 {
        match &self.warms {
            None => (to / from).powf(self.heat_capacity / self.gas_constant),
            Some(c) => ((c.entropy(to) - c.entropy(from)) / self.gas_constant).exp(),
        }
    }

    /// The temperature a change of the pressure by `ratio` without losses and without
    /// heat leads to, K.
    pub fn after_pressing(&self, from: f64, ratio: f64) -> f64 {
        let first = |cp: f64| from * ratio.powf(self.gas_constant / cp);
        match &self.warms {
            None => first(self.heat_capacity),
            Some(c) => {
                let goal = c.entropy(from) + self.gas_constant * ratio.ln();
                let mut t = first(c.capacity(from));
                for _ in 0..LOOKED {
                    // Along the logarithm of the temperature the entropy is nearly straight.
                    let step = (goal - c.entropy(t)) / c.capacity(t);
                    t *= step.exp();
                    if step.abs() <= NEAR {
                        break;
                    }
                }
                t
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_burn::Mixture;

    fn nitrogen() -> Gas {
        Gas::of_mixture(&Mixture::of(&[(kangal_burn::Gas::Nitrogen, 1.0)])).unwrap()
    }

    #[test]
    fn a_curve_is_one_line() {
        let gas = nitrogen();
        assert!(gas.warms.is_some());
        for t in [200.0, 1000.0, HOTTEST] {
            let (a, b) = (
                gas.enthalpy(t * (1.0 - 1e-9)),
                gas.enthalpy(t * (1.0 + 1e-9)),
            );
            assert!((b - a) / a < 1e-8 && b > a, "{t}: {a} {b}");
        }
        // 1.041 kJ/(kg K) at 300 K and 1.167 at 1000 K (F. P. Incropera and D. P. DeWitt,
        // Fundamentals of Heat and Mass Transfer, table A.4).
        assert!((gas.heat_capacity_at(300.0) / 1041.0 - 1.0).abs() < 3e-3);
        assert!((gas.heat_capacity_at(1000.0) / 1167.0 - 1.0).abs() < 3e-3);
    }

    #[test]
    fn temperatures_are_found_again() {
        for gas in [nitrogen(), Gas::AIR] {
            for t in [150.0, 299.0, 700.0, 1000.5, 2400.0, 6000.0] {
                let r = gas.gas_constant;
                assert!((gas.at_enthalpy(gas.enthalpy(t)) / t - 1.0).abs() < 1e-11);
                assert!((gas.at_energy(gas.enthalpy(t) - r * t) / t - 1.0).abs() < 1e-11);
                let ratio = gas.pressed_by(t, 0.7 * t);
                assert!((gas.after_pressing(t, ratio) / (0.7 * t) - 1.0).abs() < 1e-11);
            }
        }
    }

    /// The change of the entropy is that of the enthalpy over the temperature.
    #[test]
    fn a_small_change_without_losses_costs_its_volume() {
        let gas = nitrogen();
        for t in [250.0, 800.0, 1500.0] {
            let ratio = 1.0 + 1e-6;
            let warmer = gas.after_pressing(t, ratio) - t;
            let work = gas.heat_capacity_at(t) * warmer;
            assert!((work / (gas.gas_constant * t * 1e-6) - 1.0).abs() < 1e-5);
        }
    }

    #[test]
    fn a_curve_that_falls_below_nothing_is_none() {
        let [fine, bad] = [[1000.0, 0.0, 0.0, 0.0, 0.0], [1000.0, -2.0, 0.0, 0.0, 0.0]];
        assert!(HeatCurve::new([300.0, 1000.0, 2000.0], [fine, bad]).is_none());
        assert!(HeatCurve::new([300.0, 200.0, 2000.0], [fine, fine]).is_none());
        let even = HeatCurve::new([300.0, 1000.0, 2000.0], [fine, fine]).unwrap();
        assert!((even.enthalpy(1700.0) - 1.7e6).abs() < 1e-6);
    }
}
