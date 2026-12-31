// SPDX-License-Identifier: AGPL-3.0-or-later
//! A gas by its pressure and its temperature: what a kilogram of it holds, how fast sound
//! runs, and changes without losses. Where it is so dense that it no longer follows
//! p = ρ R T, a cubic law adds its part (`kangal_burn::Cubic`).

use super::point::Point;
use super::Gas;
use kangal_burn::Cubic;

/// Rounds that look for a state, and how near is near enough, over it.
const LOOKED: usize = 40;
const NEAR: f64 = 1e-12;
/// Beside the critical point a gas hardly resists; waves are not told by less than this.
const SOFTEST: f64 = 1.05;

/// What the slopes of the pressure say, for a dense gas.
struct Dense {
    density: f64,
    /// J/(kg K), at constant volume and at constant pressure.
    capacities: [f64; 2],
    sound: f64,
}

impl Gas {
    /// kg/m³, at Pa and K.
    pub fn density_at(&self, pressure: f64, temperature: f64) -> f64 {
        match &self.dense {
            None => pressure / (self.gas_constant * temperature),
            Some(law) => law.density(pressure, temperature),
        }
    }

    /// m/s, at Pa and K.
    pub fn sound_at(&self, pressure: f64, temperature: f64) -> f64 {
        match &self.dense {
            None => self.sound(temperature),
            Some(law) => self.state(law, pressure, temperature).sound,
        }
    }

    /// At constant pressure, J/(kg K).
    pub fn capacity_at(&self, pressure: f64, temperature: f64) -> f64 {
        match &self.dense {
            None => self.heat_capacity_at(temperature),
            Some(law) => self.state(law, pressure, temperature).capacities[1],
        }
    }

    /// Would it rather be a liquid there? What is computed is a gas that stays one.
    pub fn condenses(&self, pressure: f64, temperature: f64) -> bool {
        (self.dense.as_ref()).is_some_and(|law| law.condenses(pressure, temperature))
    }

    fn state(&self, law: &Cubic, p: f64, t: f64) -> Dense {
        let density = law.density(p, t);
        let [by_density, by_warmth] = law.slopes(t, density);
        let at_volume = self.heat_capacity_at(t) - self.gas_constant + law.capacity(t, density);
        let more = t * (by_warmth / density).powi(2);
        Dense {
            density,
            capacities: [at_volume, at_volume + more / by_density],
            sound: (by_density + more / at_volume).sqrt(),
        }
    }

    /// J/kg.
    pub(super) fn enthalpy_at(&self, p: f64, t: f64) -> f64 {
        let thin = self.enthalpy(t);
        match &self.dense {
            None => thin,
            Some(law) => {
                let density = law.density(p, t);
                thin + law.energy(t, density) + p / density - self.gas_constant * t
            }
        }
    }

    /// The pressure, Pa, and the temperature, K, of gas that holds this energy, J/kg, in this
    /// density.
    pub(super) fn holding(&self, energy: f64, density: f64) -> (f64, f64) {
        let mut t = self.at_energy(energy);
        let Some(law) = &self.dense else {
            return (density * self.gas_constant * t, t);
        };
        for _ in 0..LOOKED {
            let own = self.enthalpy(t) - self.gas_constant * t + law.energy(t, density);
            let capacity = self.heat_capacity_at(t) - self.gas_constant + law.capacity(t, density);
            // Never to nothing at once.
            let step = ((energy - own) / capacity).max(-0.5 * t);
            t += step;
            if !(step.abs() > NEAR * t) {
                break;
            }
        }
        (law.pressure(t, density), t)
    }

    /// J/(kg K), but for a constant.
    fn entropy_at(&self, law: &Cubic, p: f64, t: f64) -> f64 {
        let thin = match &self.warms {
            None => self.heat_capacity * t.ln(),
            Some(c) => c.entropy(t),
        };
        thin - self.gas_constant * p.ln() + law.entropy(t, law.density(p, t))
    }

    /// The temperature gas of `p` and `t` takes at the pressure `to`, without losses and
    /// without heat.
    pub(super) fn going_to(&self, (p, t): (f64, f64), to: f64) -> f64 {
        let mut now = self.after_pressing(t, to / p);
        let Some(law) = &self.dense else {
            return now;
        };
        let goal = self.entropy_at(law, p, t);
        for _ in 0..LOOKED {
            let capacity = self.state(law, to, now).capacities[1];
            let step = (goal - self.entropy_at(law, to, now)) / capacity;
            now *= step.clamp(-0.5, 0.5).exp();
            if !(step.abs() > NEAR) {
                break;
            }
        }
        now
    }

    /// The pressure and the temperature of `q` brought to rest without losses.
    pub(super) fn at_rest(&self, q: &Point) -> (f64, f64) {
        let goal = q.total_enthalpy(self);
        let thin = self.at_enthalpy(match self.dense {
            None => goal,
            Some(_) => self.enthalpy(q.temperature) + 0.5 * q.velocity.length_squared(),
        });
        let mut p = q.pressure * self.pressed_by(q.temperature, thin);
        if self.dense.is_none() {
            return (p, thin);
        }
        let mut t = thin;
        for _ in 0..LOOKED {
            t = self.going_to((q.pressure, q.temperature), p);
            // Without losses the enthalpy grows with the pressure as the volume says.
            let step = (goal - self.enthalpy_at(p, t)) * self.density_at(p, t);
            p += step.max(-0.5 * p);
            if !(step.abs() > NEAR * p) {
                break;
            }
        }
        (p, t)
    }

    /// The power of the density the pressure follows in waves: the ratio of the heat
    /// capacities of a thin gas.
    pub(super) fn stiffness(&self, p: f64, t: f64) -> f64 {
        match &self.dense {
            None => self.heat_ratio_at(t),
            Some(law) => {
                let own = self.state(law, p, t);
                (own.density * own.sound * own.sound / p).max(SOFTEST)
            }
        }
    }

    /// Heat capacity at constant pressure over that at constant volume.
    pub(super) fn ratio_at(&self, p: f64, t: f64) -> f64 {
        match &self.dense {
            None => self.heat_ratio_at(t),
            Some(law) => {
                let [volume, pressure] = self.state(law, p, t).capacities;
                pressure / volume
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use kangal_burn::CARBON_DIOXIDE;

    fn carbon() -> Gas {
        let [t, p, w, r] = CARBON_DIOXIDE;
        Gas {
            gas_constant: r,
            heat_capacity: 850.0,
            dense: Cubic::new(r, t, p, w),
            ..Gas::AIR
        }
    }

    #[test]
    fn a_dense_state_is_found_again() {
        let gas = carbon();
        for (p, t) in [(1e5, 300.0), (5e6, 300.0), (1e7, 350.0), (2e7, 500.0)] {
            let density = gas.density_at(p, t);
            let energy = gas.enthalpy_at(p, t) - p / density;
            let (p2, t2) = gas.holding(energy, density);
            assert!((p2 / p - 1.0).abs() < 1e-9 && (t2 / t - 1.0).abs() < 1e-10);
            let there = gas.going_to((p, t), 0.7 * p);
            assert!((gas.going_to((0.7 * p, there), p) / t - 1.0).abs() < 1e-10);
            let (sound, capacity) = (gas.sound_at(p, t), gas.capacity_at(p, t));
            // Without losses the density follows the pressure as sound does.
            let warmer = gas.going_to((p, t), 1.0001 * p);
            let more = gas.density_at(1.0001 * p, warmer) - density;
            assert!((1e-4 * p / more / (sound * sound) - 1.0).abs() < 1e-3);
            assert!(capacity > 850.0);
        }
        // Written apart: 226.6 m/s and 1602 J/(kg K), against 266 and 850 in the thin gas.
        assert!((gas.sound_at(5e6, 300.0) - 226.588).abs() < 0.01);
        assert!((gas.capacity_at(5e6, 300.0) - 1601.64).abs() < 0.1);
    }

    /// From 10 MPa and 350 K without losses down to the speed of sound.
    #[test]
    fn a_dense_gas_comes_to_rest() {
        let gas = carbon();
        let (p, t) = (5.34e6, gas.going_to((1e7, 350.0), 5.34e6));
        assert!((t - 297.433).abs() < 0.01, "{t}");
        let fell = gas.enthalpy_at(1e7, 350.0) - gas.enthalpy_at(p, t);
        let q = Point {
            velocity: DVec3::X * (2.0 * fell).sqrt(),
            pressure: p,
            temperature: t,
        };
        assert!((q.velocity.x - 220.18).abs() < 0.05, "{}", q.velocity.x);
        let (p, t) = gas.at_rest(&q);
        assert!((p / 1e7 - 1.0).abs() < 1e-8 && (t / 350.0 - 1.0).abs() < 1e-8);
    }
}
