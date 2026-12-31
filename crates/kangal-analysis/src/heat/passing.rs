// SPDX-License-Identifier: AGPL-3.0-or-later
//! A fluid that is moved past a wall, for the formulas of turning surfaces and
//! of cooling holes (docs/design/heat.md, "Turning surfaces"): its values at a
//! temperature and a pressure, and the film in a round passage.

use kangal_flow::hand::{pipe_nusselt, Held};
use kangal_flow::Fluid;
use std::f64::consts::PI;

/// J/(kg·K), of dry air.
const GAS: f64 = 287.05;
/// Pa: that of the table of air.
const SEA: f64 = 101_325.0;
/// Where the flow in a pipe is no longer laminar, and where it is turbulent all
/// through (Gnielinski); the film changes evenly between them.
const CHANGING: [f64; 2] = [2300.0, 4000.0];

/// Dry air at `kelvin` and `pressure` (MPa) as an ideal gas. Its conductivity,
/// viscosity and heat capacity do not follow the pressure.
pub fn pressed_air(kelvin: f64, pressure: f64) -> Fluid {
    let air = kangal_heat::Fluid::air();
    let conductivity = air.conductivity.at(kelvin);
    let at_sea = SEA / (GAS * kelvin);
    // mm²/s in the table.
    let [viscosity, spread] = [&air.viscosity, &air.diffusivity].map(|c| 1e-6 * c.at(kelvin));
    Fluid {
        density: 1e6 * pressure / (GAS * kelvin),
        viscosity: viscosity * at_sea,
        conductivity,
        heat_capacity: conductivity / (at_sea * spread),
        expansion: 1.0 / kelvin,
    }
}

pub(super) fn prandtl(fluid: &Fluid) -> f64 {
    fluid.viscosity * fluid.heat_capacity / fluid.conductivity
}

/// The mean film on the wall of a round passage, W/(m²·K), with `flow` kg/s
/// through `bore` mm; `length` mm from its mouth, 0: far inside. The second
/// value says whether the formula was measured for such a flow.
///
/// Laminar 3.66 and more near the mouth (Hausen 1943), turbulent Gnielinski
/// (1975).
pub fn pipe_film(fluid: &Fluid, flow: f64, bore: f64, length: f64) -> (f64, bool) {
    let (bore, length) = (1e-3 * bore, 1e-3 * length);
    let re = 4.0 * flow.abs() / (PI * bore * fluid.viscosity);
    let pr = prandtl(fluid);
    let laminar = |re: f64| {
        let mouth = if length > 0.0 { bore / length } else { 0.0 };
        let gz = mouth * re * pr;
        3.66 + 0.0668 * gz / (1.0 + 0.04 * gz.powf(2.0 / 3.0))
    };
    let [first, last] = CHANGING;
    let (limited, thick) = (re.clamp(last, 5e6), pr.clamp(0.5, 2000.0));
    let turbulent = pipe_nusselt(limited, thick, Held::Temperature).unwrap_or(3.66);
    let nusselt = if re <= first {
        laminar(re)
    } else if re >= last {
        turbulent
    } else {
        let part = (re - first) / (last - first);
        (1.0 - part) * laminar(first) + part * turbulent
    };
    let known = re <= first || (re <= 5e6 && pr == thick);
    (nusselt * fluid.conductivity / bore, known)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn air_is_that_of_a_table() {
        let air = pressed_air(300.0, 0.101_325);
        assert!((air.density - 1.177).abs() < 0.002, "{}", air.density);
        assert!((air.heat_capacity - 1006.0).abs() < 4.0);
        assert!((prandtl(&air) - 0.7125).abs() < 0.002);
        // Ten times the pressure: only the density.
        let dense = pressed_air(300.0, 1.013_25);
        assert!((dense.density / air.density - 10.0).abs() < 1e-9);
        assert_eq!(dense.viscosity, air.viscosity);
    }

    #[test]
    fn a_passage_has_the_film_of_its_flow() {
        let air = pressed_air(300.0, 0.101_325);
        let at = |re: f64, length: f64| {
            let flow = 0.25 * re * PI * 0.01 * air.viscosity;
            pipe_film(&air, flow, 10.0, length).0 * 0.01 / air.conductivity
        };
        assert!((at(1000.0, 0.0) - 3.66).abs() < 1e-9);
        assert!(at(1000.0, 20.0) > 2.0 * at(1000.0, 0.0));
        // 0.023 Re^0.8 Pr^0.4 (Dittus and Boelter) is as good as 15 %.
        let usual = 0.023 * 5e4f64.powf(0.8) * prandtl(&air).powf(0.4);
        assert!((at(5e4, 0.0) / usual - 1.0).abs() < 0.15);
        // No jump on the way from one to the other.
        for re in CHANGING {
            let (before, after) = (at(0.9999 * re, 0.0), at(1.0001 * re, 0.0));
            assert!((after / before - 1.0).abs() < 2e-3, "{before} {after}");
        }
    }
}
