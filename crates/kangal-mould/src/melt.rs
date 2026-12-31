// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a melt flows (docs/design/moulding.md, "The melt"): the shear rate it
//! takes under a shear stress, by the law of Cross or a power law, with the
//! temperature after Williams, Landel and Ferry.

use crate::MouldError;

/// How the viscosity falls when the melt is sheared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shear {
    /// `stress = consistency rate^exponent`, MPa·s^n, at every temperature.
    Power { exponent: f64, consistency: f64 },
    /// `viscosity = still / (1 + (still rate / limit)^(1 - exponent))`, the
    /// limit in MPa.
    Cross { exponent: f64, limit: f64 },
}

/// The viscosity of the melt at rest, MPa·s.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Thickness {
    /// The same at every temperature.
    Even(f64),
    /// `viscosity exp(-fall (T - R) / (span + T - reference))` with
    /// `R = reference + by_pressure p`.
    Wlf {
        viscosity: f64,
        /// K.
        reference: f64,
        /// K/MPa.
        by_pressure: f64,
        fall: f64,
        /// K.
        span: f64,
    },
}

/// What is known of a melt.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Melt {
    pub shear: Shear,
    pub still: Thickness,
    /// W/(m·K), the same number as mW/(mm·K).
    pub conductivity: f64,
    /// Heat taken up by a volume, MPa/K: a million J/(m³·K).
    pub capacity: f64,
    /// Below it nothing flows, K.
    pub freezes: f64,
}

/// The step of the table in the logarithm of the stress, and its ends.
const STEP: f64 = 0.01;
const FIRST: f64 = -14.0;
const LAST: f64 = 28.0;
/// The largest logarithm of a rate in the table: a melt whose exponent is 0
/// takes any rate at the limit.
const MOST: f64 = 34.0;
/// Over how many kelvins around the temperature of freezing the flow goes out,
/// so that a layer does not stop at once.
const SOFT: f64 = 1.5;

/// A melt made ready: the rate over the stress without its scales.
pub(crate) struct Flowing<'a> {
    pub melt: &'a Melt,
    /// `ln x` over `ln s` in steps; empty for a power law.
    rates: Vec<f64>,
}

impl Melt {
    pub(crate) fn check(&self) -> Result<(), MouldError> {
        let positive = |v: f64, what| match v > 0.0 && v.is_finite() {
            true => Ok(()),
            false => Err(MouldError::Value(what)),
        };
        positive(self.conductivity, "the thermal conductivity of the melt")?;
        positive(self.capacity, "the heat capacity of the melt")?;
        let exponent = match self.shear {
            Shear::Power {
                exponent,
                consistency,
            } => {
                positive(consistency, "the consistency of the melt")?;
                positive(exponent, "the exponent of the viscosity")?;
                exponent
            }
            Shear::Cross { exponent, limit } => {
                positive(limit, "the stress at which the melt starts to thin")?;
                exponent
            }
        };
        if !(0.0..=1.0).contains(&exponent) {
            return Err(MouldError::Value("the exponent of the viscosity"));
        }
        match self.still {
            Thickness::Even(v) => positive(v, "the viscosity"),
            Thickness::Wlf {
                viscosity,
                fall,
                span,
                ..
            } => {
                positive(viscosity, "the viscosity")?;
                positive(fall, "the fall of the viscosity with temperature")?;
                positive(span, "the span of the viscosity over temperature")
            }
        }
    }

    /// Of the melt at rest at `kelvin` and `pressure`, MPa·s; infinite where
    /// the law ends.
    pub fn viscosity_at_rest(&self, kelvin: f64, pressure: f64) -> f64 {
        match self.still {
            Thickness::Even(v) => v,
            Thickness::Wlf {
                viscosity,
                reference,
                by_pressure,
                fall,
                span,
            } => {
                let above = kelvin - reference - by_pressure * pressure;
                let below = span + kelvin - reference;
                match above > 0.0 && below > 0.0 {
                    true => viscosity * (-fall * above / below).exp(),
                    false => f64::INFINITY,
                }
            }
        }
    }

    /// At a shear rate (1/s), MPa·s.
    pub fn viscosity(&self, rate: f64, kelvin: f64, pressure: f64) -> f64 {
        match self.shear {
            Shear::Power {
                exponent,
                consistency,
            } => consistency * rate.powf(exponent - 1.0),
            Shear::Cross { exponent, limit } => {
                let still = self.viscosity_at_rest(kelvin, pressure);
                still / (1.0 + (still * rate / limit).powf(1.0 - exponent))
            }
        }
    }

    pub(crate) fn flowing(&self) -> Flowing<'_> {
        let rates = match self.shear {
            Shear::Power { .. } => Vec::new(),
            Shear::Cross { exponent, .. } => {
                let count = ((LAST - FIRST) / STEP).round() as usize;
                let at = |i: usize| rate_under(FIRST + STEP * i as f64, 1.0 - exponent);
                (0..=count).map(at).collect()
            }
        };
        Flowing { melt: self, rates }
    }
}

/// `ln x` with `x / (1 + x^m) = s`.
fn rate_under(ln_s: f64, m: f64) -> f64 {
    // The left side rises with x, so halving finds it.
    let (mut lo, mut hi) = (ln_s, MOST);
    if hi - softened(hi, m) <= ln_s {
        return MOST;
    }
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        match mid - softened(mid, m) < ln_s {
            true => lo = mid,
            false => hi = mid,
        }
    }
    0.5 * (lo + hi)
}

/// `ln(1 + x^m)` of `ln x`.
fn softened(ln_x: f64, m: f64) -> f64 {
    let y = m * ln_x;
    match y > 30.0 {
        true => y,
        false => y.exp().ln_1p(),
    }
}

impl Flowing<'_> {
    /// How much faster than the stress the rate can grow, by powers.
    pub fn steepest(&self) -> f64 {
        match self.melt.shear {
            Shear::Power { exponent, .. } | Shear::Cross { exponent, .. } => {
                1.0 / exponent.max(0.1)
            }
        }
    }

    /// The scales of a place: the rate is `scale x(stress / limit)`.
    pub fn limit(&self) -> f64 {
        match self.melt.shear {
            Shear::Power { .. } => 1.0,
            Shear::Cross { limit, .. } => limit,
        }
    }

    /// 1/s; 0 where it is frozen.
    pub fn scale(&self, kelvin: f64, pressure: f64) -> f64 {
        let m = self.melt;
        let left = (0.5 + 0.5 * (kelvin - m.freezes) / SOFT).clamp(0.0, 1.0);
        if left == 0.0 {
            return 0.0;
        }
        let flows = left * left * (3.0 - 2.0 * left);
        flows
            * match m.shear {
                Shear::Power {
                    exponent,
                    consistency,
                } => consistency.powf(-1.0 / exponent),
                Shear::Cross { limit, .. } => limit / m.viscosity_at_rest(kelvin, pressure),
            }
    }

    /// `x` of the logarithm of `stress / limit`.
    pub fn rate(&self, ln_s: f64) -> f64 {
        if let Shear::Power { exponent, .. } = self.melt.shear {
            return (ln_s / exponent).min(MOST).exp();
        }
        let at = (ln_s - FIRST) / STEP;
        if at <= 0.0 {
            return ln_s.exp();
        }
        let i = (at as usize).min(self.rates.len() - 2);
        let part = (at - i as f64).min(1.0);
        let ln_x = self.rates[i] + part * (self.rates[i + 1] - self.rates[i]);
        ln_x.exp()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cross() -> Melt {
        Melt {
            shear: Shear::Cross {
                exponent: 0.26,
                limit: 0.0242,
            },
            still: Thickness::Wlf {
                viscosity: 1.94e7,
                reference: 363.15,
                by_pressure: 0.0,
                fall: 31.29,
                span: 51.57,
            },
            conductivity: 0.259,
            capacity: 2.08,
            freezes: 363.15,
        }
    }

    /// The stress of the rate found from a stress is that stress.
    #[test]
    fn the_rate_under_a_stress_fits_the_viscosity() {
        let m = cross();
        let f = m.flowing();
        for kelvin in [420.0, 480.0, 520.0] {
            for stress in [1e-6, 1e-3, 0.02, 0.1, 0.3] {
                let rate = f.scale(kelvin, 0.0) * f.rate((stress / f.limit()).ln());
                let back = rate * m.viscosity(rate, kelvin, 0.0);
                assert!((back / stress - 1.0).abs() < 1e-3, "{stress}: {back}");
            }
        }
    }

    /// A melt that is warm enough to be `a` times as thick at rest has the stress it had cold
    /// at a rate `1 / a` times as fast: warmth shifts the law of Cross and does not flatten it.
    #[test]
    fn warmth_shifts_the_rate_at_which_a_melt_thins() {
        let m = cross();
        let [cold, warm] = [480.0, 510.0];
        let a = m.viscosity_at_rest(warm, 0.0) / m.viscosity_at_rest(cold, 0.0);
        assert!(a < 0.5, "{a}");
        for rate in [1e-2, 10.0, 1e4] {
            let before = m.viscosity(rate, cold, 0.0) * rate;
            let after = m.viscosity(rate / a, warm, 0.0) * rate / a;
            assert!(
                (after / before - 1.0).abs() < 1e-9,
                "{rate}: {after} {before}"
            );
        }
    }

    #[test]
    fn what_is_frozen_does_not_flow() {
        let m = cross();
        assert_eq!(m.flowing().scale(m.freezes - 2.0, 0.0), 0.0);
        assert!(m.viscosity_at_rest(360.0, 0.0).is_infinite());
        // Pressure makes it thicker.
        let mut pressed = m;
        if let Thickness::Wlf { by_pressure, .. } = &mut pressed.still {
            *by_pressure = 0.2;
        }
        assert!(pressed.viscosity_at_rest(500.0, 50.0) > 1.5 * m.viscosity_at_rest(500.0, 50.0));
    }
}
