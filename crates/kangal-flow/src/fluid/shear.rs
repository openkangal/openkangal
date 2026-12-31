// SPDX-License-Identifier: AGPL-3.0-or-later
//! Liquids whose viscosity changes with how fast they are sheared: melts, pastes, slurries,
//! grease, blood.

use glam::{DMat3, DVec3};

/// How the viscosity follows the rate of shear.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shear {
    /// The stress is `yields` plus `factor` times the rate to the power `exponent`
    /// (Herschel and Bulkley). With `yields` 0 the power law of Ostwald and de Waele,
    /// with the exponent 1 the plastic body of Bingham.
    Power {
        /// Pa: below this stress it does not flow.
        yields: f64,
        /// Pa sⁿ.
        factor: f64,
        exponent: f64,
        /// Pa s: it never resists more. This stands for what does not flow at all.
        most: f64,
    },
    /// From one viscosity at rest to a lower one when sheared fast (Carreau).
    Between {
        /// Pa s.
        rest: f64,
        fast: f64,
        /// s: it begins to thin at one over this.
        time: f64,
        exponent: f64,
    },
    /// From the viscosity at rest down, all the way (Cross): at the stress `limit` it is
    /// half of it. Melts of plastics are told so.
    Melt {
        /// Pa s.
        rest: f64,
        /// Pa.
        limit: f64,
        exponent: f64,
    },
}

/// A law of powers with an exponent above 1 has no viscosity at rest: it keeps this part of
/// the largest.
const LEAST: f64 = 1e-6;

impl Shear {
    /// Pa s, at so many 1/s.
    pub fn viscosity(&self, rate: f64) -> f64 {
        let rate = rate.max(1e-12);
        match *self {
            Shear::Power {
                yields,
                factor,
                exponent,
                most,
            } => {
                // The yield stress comes on smoothly (Papanastasiou), as fast as `most` says.
                let stands = if yields > 0.0 {
                    -yields * (-rate * most / yields).exp_m1() / rate
                } else {
                    0.0
                };
                let least = match exponent > 1.0 && most.is_finite() {
                    true => LEAST * most,
                    false => 0.0,
                };
                (stands + factor * rate.powf(exponent - 1.0)).clamp(least, most)
            }
            Shear::Between {
                rest,
                fast,
                time,
                exponent,
            } => {
                let thins = (1.0 + (time * rate).powi(2)).powf(0.5 * (exponent - 1.0));
                fast + (rest - fast) * thins
            }
            Shear::Melt {
                rest,
                limit,
                exponent,
            } => rest / (1.0 + (rest * rate / limit).powf(1.0 - exponent)),
        }
    }

    /// The viscosity a plain liquid would need for the same loss in a round bore, whose
    /// shear at the wall it has at `rate` = 8 speed / bore. With it a laminar loss is 64
    /// over the Reynolds number for every law (Metzner and Reed).
    pub fn as_plain(&self, rate: f64) -> f64 {
        const APART: f64 = 1.01;
        let here = self.viscosity(rate);
        let ratio = self.viscosity(rate * APART) / self.viscosity(rate / APART);
        // How the stress at the wall grows with the rate, as a power.
        let n = (1.0 + ratio.ln() / (2.0 * APART.ln())).max(1e-6);
        here * ((3.0 * n + 1.0) / (4.0 * n)).powf(n)
    }

    /// The rate at which it is under this stress, 1/s: the stress of every law rises with
    /// the rate. Below a yield stress next to none.
    pub fn rate_under(&self, stress: f64) -> f64 {
        let (mut low, mut high) = (-40.0_f64, 50.0_f64);
        for _ in 0..90 {
            let middle = 0.5 * (low + high);
            match self.viscosity(middle.exp()) * middle.exp() < stress {
                true => low = middle,
                false => high = middle,
            }
        }
        (0.5 * (low + high)).exp()
    }

    pub(crate) fn is_usable(&self) -> bool {
        let good = |v: f64| v.is_finite() && v > 0.0;
        match *self {
            Shear::Power {
                yields,
                factor,
                exponent,
                most,
            } => {
                [factor, exponent, most].into_iter().all(good)
                    && yields >= 0.0
                    && yields.is_finite()
            }
            Shear::Between {
                rest,
                fast,
                time,
                exponent,
            } => [rest, time, exponent].into_iter().all(good) && fast >= 0.0 && fast.is_finite(),
            Shear::Melt {
                rest,
                limit,
                exponent,
            } => [rest, limit].into_iter().all(good) && (0.0..=1.0).contains(&exponent),
        }
    }
}

/// How fast the fluid is sheared, 1/s, from the gradient of its velocity.
pub(crate) fn rate(turn: &DMat3) -> f64 {
    let s = (*turn + turn.transpose()) * 0.5;
    let sum = |v: DVec3| v.length_squared();
    (2.0 * (sum(s.x_axis) + sum(s.y_axis) + sum(s.z_axis))).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_law_gives_the_stress_of_its_name() {
        let bingham = Shear::Power {
            yields: 5.0,
            factor: 0.1,
            exponent: 1.0,
            most: 1e4,
        };
        for rate in [1.0, 40.0] {
            let stress = bingham.viscosity(rate) * rate;
            assert!((stress - (5.0 + 0.1 * rate)).abs() < 1e-9, "{stress}");
        }
        // At rest it is as stiff as it may be, and no stiffer.
        assert!((bingham.viscosity(1e-9) / 1e4 - 1.0).abs() < 1e-3);
        let melt = Shear::Between {
            rest: 1000.0,
            fast: 0.0,
            time: 1.0,
            exponent: 0.5,
        };
        assert!((melt.viscosity(0.0) - 1000.0).abs() < 1e-6);
        assert!((melt.viscosity(1e4) / 10.0 - 1.0).abs() < 1e-6);
    }

    #[test]
    fn a_melt_is_half_as_thick_at_its_limit() {
        let melt = Shear::Melt {
            rest: 1000.0,
            limit: 2e4,
            exponent: 0.3,
        };
        assert!((melt.viscosity(20.0) - 500.0).abs() < 1e-9);
        assert!((melt.viscosity(0.0) / 1000.0 - 1.0).abs() < 1e-6);
    }

    /// The loss of a bore by the law of powers is that of a plain liquid of this viscosity.
    #[test]
    fn a_bore_takes_the_loss_of_a_plain_liquid() {
        let (factor, exponent) = (3.0_f64, 0.4);
        let law = Shear::Power {
            yields: 0.0,
            factor,
            exponent,
            most: 1e9,
        };
        let rate = 50.0;
        let at_wall = (3.0 * exponent + 1.0) / (4.0 * exponent) * rate;
        let stress = factor * at_wall.powf(exponent);
        assert!((law.as_plain(rate) * rate / stress - 1.0).abs() < 1e-9);
        let plain = Shear::Power {
            yields: 0.0,
            factor,
            exponent: 1.0,
            most: 1e9,
        };
        assert!((plain.as_plain(rate) - factor).abs() < 1e-9);
    }

    #[test]
    fn a_stress_tells_its_rate() {
        let paste = Shear::Power {
            yields: 5.0,
            factor: 2.0,
            exponent: 0.5,
            most: f64::INFINITY,
        };
        assert!((paste.rate_under(25.0) / 100.0 - 1.0).abs() < 1e-9);
        assert!(paste.rate_under(4.0) < 1e-12);
    }

    #[test]
    fn a_plain_shear_has_its_own_rate() {
        // u = 3 y along x; a turning body is not sheared.
        let shear = DMat3::from_cols(DVec3::ZERO, DVec3::X * 3.0, DVec3::ZERO);
        assert!((rate(&shear) - 3.0).abs() < 1e-12);
        let turns = DMat3::from_cols(DVec3::Y * 2.0, DVec3::X * -2.0, DVec3::ZERO);
        assert!(rate(&turns) < 1e-12);
    }
}
