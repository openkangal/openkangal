// SPDX-License-Identifier: AGPL-3.0-or-later
//! Water beside its own vapour: how heavy both are, what heat it takes to boil, and how
//! strong its surface is.
//!
//! Densities: IAPWS SR1-86(1992), "Revised Supplementary Release on Saturation Properties of
//! Ordinary Water Substance". Surface tension: IAPWS R1-76(2014). The heat of boiling follows
//! from both and the vapour pressure by the law of Clausius and Clapeyron.

use crate::vapour::water_vapour_pressure;

const CRITICAL: f64 = 647.096;
const CRITICAL_DENSITY: f64 = 322.0;
const LOWEST: f64 = 273.16;

/// Water that boils at a temperature.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoilingWater {
    /// K and Pa absolute.
    pub temperature: f64,
    pub pressure: f64,
    /// kg/m³
    pub liquid: f64,
    pub vapour: f64,
    /// J/kg
    pub latent: f64,
    /// N/m
    pub tension: f64,
}

/// Water that boils at `t` K; `None` outside 0 to 370 °C.
pub fn boiling_water(t: f64) -> Option<BoilingWater> {
    if !(LOWEST..=643.15).contains(&t) {
        return None;
    }
    let far = 1.0 - t / CRITICAL;
    let power = |n: f64, d: f64| far.powf(n / d);
    let liquid = 1.0 + 1.992_740_64 * power(1.0, 3.0) + 1.099_653_42 * power(2.0, 3.0)
        - 0.510_839_303 * power(5.0, 3.0)
        - 1.754_934_79 * power(16.0, 3.0)
        - 45.517_035_2 * power(43.0, 3.0)
        - 6.746_944_5e5 * power(110.0, 3.0);
    let vapour = -2.031_502_40 * power(2.0, 6.0)
        - 2.683_029_40 * power(4.0, 6.0)
        - 5.386_264_92 * power(8.0, 6.0)
        - 17.299_160_5 * power(18.0, 6.0)
        - 44.758_658_1 * power(37.0, 6.0)
        - 63.920_106_3 * power(71.0, 6.0);
    let (liquid, vapour) = (CRITICAL_DENSITY * liquid, CRITICAL_DENSITY * vapour.exp());
    const STEP: f64 = 0.01;
    let [low, high] = [t - STEP, t + STEP].map(water_vapour_pressure);
    let rises = (high? - low?) / (2.0 * STEP);
    Some(BoilingWater {
        temperature: t,
        pressure: water_vapour_pressure(t)?,
        liquid,
        vapour,
        latent: t * rises * (1.0 / vapour - 1.0 / liquid),
        tension: 0.2358 * far.powf(1.256) * (1.0 - 0.625 * far),
    })
}

/// Water that boils under `pressure`, Pa absolute.
pub fn water_boiling_under(pressure: f64) -> Option<BoilingWater> {
    let at = |t: f64| water_vapour_pressure(t);
    let (mut low, mut high) = (LOWEST, 643.15);
    if !(at(low)?..=at(high)?).contains(&pressure) {
        return None;
    }
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        match at(middle)? < pressure {
            true => low = middle,
            false => high = middle,
        }
    }
    boiling_water(0.5 * (low + high))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(got: f64, want: f64, within: f64) {
        assert!((got / want - 1.0).abs() < within, "{got} for {want}");
    }

    /// The usual values of steam tables at 100 and 200 °C.
    #[test]
    fn water_boils_as_the_tables_say() {
        let w = boiling_water(373.15).unwrap();
        near(w.liquid, 958.4, 1e-3);
        near(w.vapour, 0.598, 2e-3);
        near(w.latent, 2.2565e6, 2e-3);
        near(w.tension, 0.0589, 3e-3);
        let w = boiling_water(473.15).unwrap();
        near(w.liquid, 864.7, 1e-3);
        near(w.vapour, 7.861, 2e-3);
        near(w.latent, 1.9397e6, 2e-3);
        near(w.tension, 0.0377, 5e-3);
        near(
            water_boiling_under(101_325.0).unwrap().temperature,
            373.12,
            1e-4,
        );
        assert!(boiling_water(700.0).is_none() && water_boiling_under(1.0).is_none());
    }
}
