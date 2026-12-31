// SPDX-License-Identifier: AGPL-3.0-or-later
//! Alloy 800H of the built-in library, for tubes, furnaces and exhausts: the
//! one with both rupture and creep rate from tests
//! (docs/design/material-data.md, "Sources").

use super::hot_alloys::{hot, metal, typical};
use crate::curve::{CreepRupture, MasterCurve};
use crate::elastic::Elasticity;
use crate::expansion::{Expansion, ExpansionKind};
use crate::material::Material;
use crate::sets::CreepRate;
use crate::table::Table;
use crate::unit::{TemperatureUnit, Unit};
use crate::value::{Directional, Quality, Value};

const MAKER: &str = "Special Metals, publication on alloys 800H and 800HT";
const RUPTURE: &str = "M. K. Booker, An analytical representation of the creep and creep-rupture behavior of alloy 800H (Oak Ridge National Laboratory, OSTI 6936472), figure 4";
const RATE: &str = "M. K. Booker, An analytical representation of the creep and creep-rupture behavior of alloy 800H (Oak Ridge National Laboratory, OSTI 6936472), figure 16";

/// `lg t = -18.452 + 34025.8 / T - 6431.06 / T lg s`, h, K and MPa, over the
/// stresses of the 55 tests.
const CONSTANT: f64 = 18.452;
const MASTER: [[f64; 2]; 2] = [[40.0, 23_722.9], [340.0, 17_745.7]];
/// The coldest and the hottest tests, °C.
const TESTED: [f64; 2] = [538.0, 760.0];

/// `lg rate = 28.8437 - 45998.4 / T + 7569.45 / T lg s` in % an hour: ln A
/// for a strain, Q in kJ/mol, and n times the temperature.
const LOG_FACTOR: f64 = 61.809_9;
const ACTIVATION: f64 = 880.628;
const EXPONENT_KELVIN: f64 = 7569.45;

pub(super) fn material() -> Material {
    let elastic = |points, unit| hot(points, unit, &format!("{MAKER}, table 3"));
    let strength = |points| {
        hot(points, Unit::Ksi, &format!("{MAKER}, table 5")).note("Annealed plate of 20.7 mm")
    };
    let conductivity = hot(
        &[
            (68.0, 80.0),
            (200.0, 89.0),
            (400.0, 103.0),
            (600.0, 115.0),
            (800.0, 127.0),
            (1000.0, 139.0),
            (1200.0, 152.0),
            (1400.0, 166.0),
            (1600.0, 181.0),
        ],
        Unit::BtuInPerHFt2F,
        &format!("{MAKER}, table 4"),
    );
    let expansion = hot(
        &[
            (68.0, 7.9),
            (200.0, 7.9),
            (400.0, 8.8),
            (600.0, 9.0),
            (800.0, 9.2),
            (1000.0, 9.4),
            (1200.0, 9.6),
            (1400.0, 9.9),
            (1600.0, 10.2),
        ],
        Unit::MicroPerF,
        &format!("{MAKER}, table 4"),
    );
    let constants = format!("{MAKER}, table 2");
    Material {
        density: Some(typical(7.94, Unit::GPerCm3, &constants)),
        elasticity: Some(Elasticity::Isotropic {
            young: elastic(
                &[
                    (68.0, 28.5e3),
                    (200.0, 27.82e3),
                    (400.0, 26.81e3),
                    (600.0, 25.71e3),
                    (800.0, 24.64e3),
                    (1000.0, 23.52e3),
                    (1200.0, 22.37e3),
                    (1400.0, 21.06e3),
                    (1600.0, 19.2e3),
                ],
                Unit::Ksi,
            ),
            poisson: elastic(
                &[
                    (68.0, 0.339),
                    (200.0, 0.341),
                    (400.0, 0.353),
                    (600.0, 0.357),
                    (800.0, 0.363),
                    (1000.0, 0.367),
                    (1200.0, 0.377),
                    (1400.0, 0.389),
                    (1600.0, 0.408),
                ],
                Unit::One,
            ),
        }),
        expansion: Some(Expansion {
            alpha: Directional::Same(expansion),
            kind: ExpansionKind::Mean {
                from: TemperatureUnit::Fahrenheit.to_kelvin(70.0),
            },
        }),
        yield_strength: Some(strength(&[
            (68.0, 21.7),
            (800.0, 18.8),
            (1000.0, 13.0),
            (1200.0, 13.5),
            (1300.0, 15.8),
            (1400.0, 13.1),
        ])),
        tensile_strength: Some(strength(&[
            (68.0, 77.8),
            (800.0, 67.5),
            (1000.0, 62.7),
            (1200.0, 54.8),
            (1300.0, 47.7),
            (1400.0, 34.2),
        ])),
        conductivity: Some(Directional::Same(conductivity)),
        heat_capacity: Some(typical(460.0, Unit::JPerKgK, &constants)),
        melting_temperature: Some(typical(1357.0, Unit::DegreeC, &constants)),
        creep_rupture: CreepRupture {
            tests: None,
            master: Some(MasterCurve {
                constant: CONSTANT,
                unit: Unit::MPa,
                points: MASTER.into(),
                temperatures: TESTED.map(|c| TemperatureUnit::Celsius.to_kelvin(c)),
                scatter: 0.272,
                quality: Quality::Typical,
                source: RUPTURE.into(),
                note: "Mean of 55 tests; the report found bars of another maker weaker below 650 \u{b0}C".into(),
            }),
        },
        creep_rate: rate(),
        ..metal(
            "Alloy 800H",
            "Nickel alloys",
            "Nickel iron chromium alloy UNS N08810 for furnace tubes, superheaters and exhausts, solution annealed",
            [152, 152, 146],
        )
    }
}

/// The exponent of the stress falls with the temperature.
fn rate() -> CreepRate {
    let own = |v: Value| {
        Some(
            v.sourced(Quality::Typical, RATE)
                .note("The smallest rate of each test: the faster start of creep is not in it"),
        )
    };
    let steps = 10;
    let point = |i: i32| {
        let celsius = TESTED[0] + (TESTED[1] - TESTED[0]) * f64::from(i) / f64::from(steps);
        let kelvin = TemperatureUnit::Celsius.to_kelvin(celsius);
        (celsius, EXPONENT_KELVIN / kelvin)
    };
    let exponents: Vec<(f64, f64)> = (0..=steps).map(point).collect();
    let exponents = Table::new(TemperatureUnit::Celsius, &exponents);
    CreepRate {
        log_factor: own(Value::constant(LOG_FACTOR, Unit::One)),
        stress_exponent: own(Value::table(exponents, Unit::One)),
        activation: own(Value::constant(ACTIVATION, Unit::KJPerMol)),
        time_exponent: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 50 MPa at 760 °C by both equations of the report.
    #[test]
    fn it_follows_the_equations_of_its_report() {
        let m = material();
        let kelvin = 1033.15;
        let c = m.creep_rate_at(kelvin).unwrap();
        let ln =
            c.log_factor + c.stress_exponent * 50f64.ln() - c.activation / (8.314_462_618 * kelvin);
        let lg = 28.8437 + (7569.45 * 50f64.log10() - 45_998.4) / kelvin;
        assert!((ln - (lg - 2.0) * 10f64.ln()).abs() < 1e-3);
        // Table 4: 164 MPa break it after 1000 h at 649 °C.
        let p = |s: f64| 34_025.8 - 6431.06 * s.log10();
        for [s, own] in MASTER {
            assert!((p(s) - own).abs() < 0.1, "{own}");
        }
        assert!((p(164.0) / 922.15 - CONSTANT - 3.0).abs() < 0.01);
    }
}
