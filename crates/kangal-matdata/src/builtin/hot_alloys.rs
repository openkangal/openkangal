// SPDX-License-Identifier: AGPL-3.0-or-later
//! Alloys for hot and fast parts of the built-in library, with tables over
//! temperature from public reports (docs/design/material-data.md, "Sources").

use super::TYPICAL;
use crate::curve::{CreepRupture, CurveAt, RuptureTests};
use crate::elastic::Elasticity;
use crate::expansion::{Expansion, ExpansionKind};
use crate::material::{Family, Material};
use crate::sets::{CyclicCurve, StrainLife};
use crate::table::Table;
use crate::unit::{TemperatureUnit, Unit};
use crate::value::{Directional, Quality, Value};

const MAKER_718: &str = "Special Metals, publication SMC-045 (2007)";
const RUPTURE_718: &str = "M. K. Booker, B. L. P. Booker, ORNL/TM-7134 (1980), equation 5";
const REPORT_713C: &str = "A. M. Hall, V. F. Beuhring, NASA SP-5106 (1972)";
const RUPTURE_247: &str = "M. Kaufman, Superalloys 1984, p. 43, table III";
const REPORT_4340: &str = "JPL technical report 32-222 (1962), table 6, sheet of 3.3 mm";
const STRAIN_4340: &str =
    "T. Endo, J. Morrow, J. Materials 4 (1969), p. 159, fitted to the table of eight tests of the University of Waterloo";

/// Room temperature in the reports is 70 or 75 °F; here it is the 20 °C of
/// the library, so that a study there finds a value.
const ROOM: f64 = 68.0;

pub(super) fn materials() -> Vec<Material> {
    vec![
        alloy_718(),
        alloy_713c(),
        alloy_247(),
        steel_4340_hot(),
        steel_4340_cyclic(),
    ]
}

/// A value over degrees Fahrenheit, as these reports give it.
pub(super) fn hot(points: &[(f64, f64)], unit: Unit, source: &str) -> Value {
    let table = Table::new(TemperatureUnit::Fahrenheit, points);
    Value::table(table, unit).sourced(Quality::Typical, source)
}

pub(super) fn typical(v: f64, unit: Unit, source: &str) -> Value {
    Value::constant(v, unit).sourced(Quality::Typical, source)
}

pub(super) fn metal(name: &str, group: &str, description: &str, color: [u8; 3]) -> Material {
    Material {
        group: group.into(),
        description: description.into(),
        color,
        ..Material::new(name, Family::Metal)
    }
}

/// Tests `[hours, stress]` for each temperature.
fn rupture(curves: Vec<CurveAt>, unit: Unit, source: &str) -> RuptureTests {
    RuptureTests {
        unit,
        curves,
        constant: None,
        scatter: 0.0,
        quality: Quality::Typical,
        source: source.into(),
        note: String::new(),
    }
}

fn tests(rupture: RuptureTests) -> CreepRupture {
    CreepRupture {
        tests: Some(rupture),
        master: None,
    }
}

/// 1000 ksi of Young's modulus and Poisson's ratio over degrees Fahrenheit.
const ELASTIC_718: &[(f64, f64, f64)] = &[
    (ROOM, 29.0, 0.294),
    (200.0, 28.4, 0.288),
    (400.0, 27.6, 0.280),
    (600.0, 26.7, 0.272),
    (800.0, 25.8, 0.271),
    (1000.0, 24.8, 0.271),
    (1200.0, 23.7, 0.283),
    (1400.0, 22.3, 0.306),
    (1600.0, 20.2, 0.331),
    (1800.0, 17.4, 0.341),
];

/// Celsius, and `[hours, MPa]`: the mean of 14 lots by equation 5 of the
/// report. Below 300 MPa the strength falls faster than one curve follows.
const TESTS_718: &[(f64, &[[f64; 2]])] = &[
    (
        538.0,
        &[
            [10.0, 1277.1],
            [100.0, 1150.9],
            [1000.0, 1023.1],
            [10000.0, 892.0],
        ],
    ),
    (
        566.0,
        &[
            [10.0, 1165.0],
            [100.0, 1039.2],
            [1000.0, 910.9],
            [10000.0, 777.6],
        ],
    ),
    (
        593.0,
        &[
            [10.0, 1058.8],
            [100.0, 933.0],
            [1000.0, 803.3],
            [10000.0, 665.8],
        ],
    ),
    (
        621.0,
        &[
            [10.0, 950.4],
            [100.0, 823.7],
            [1000.0, 691.0],
            [10000.0, 545.0],
        ],
    ),
    (
        649.0,
        &[
            [10.0, 843.2],
            [100.0, 714.5],
            [1000.0, 575.9],
            [10000.0, 411.6],
        ],
    ),
    (677.0, &[[10.0, 736.8], [100.0, 604.0], [1000.0, 453.7]]),
    (704.0, &[[10.0, 633.8], [100.0, 493.7], [1000.0, 317.4]]),
];

/// The standard error of lg t within and between the lots, from the variances
/// 0.0197 and 0.1253 of the report.
const SCATTER_718: f64 = 0.3808;

fn alloy_718() -> Material {
    let elastic = |of: fn(&(f64, f64, f64)) -> f64, unit| {
        let points: Vec<(f64, f64)> = ELASTIC_718.iter().map(|p| (p.0, of(p))).collect();
        hot(&points, unit, &format!("{MAKER_718}, table 4"))
    };
    let curves = TESTS_718.iter();
    let curves = curves.map(|(c, p)| CurveAt::at(TemperatureUnit::Celsius.to_kelvin(*c), p));
    let strength = |points| {
        hot(points, Unit::Ksi, &format!("{MAKER_718}, table of AMS 5662"))
        .note("Smallest value: along bars and forgings, solution treated at 927 to 1010 \u{b0}C and aged")
    };
    let conductivity = hot(
        &[
            (ROOM, 79.0),
            (200.0, 87.0),
            (400.0, 100.0),
            (600.0, 112.0),
            (800.0, 124.0),
            (1000.0, 136.0),
            (1200.0, 148.0),
            (1400.0, 161.0),
            (1600.0, 173.0),
            (1800.0, 186.0),
        ],
        Unit::BtuInPerHFt2F,
        &format!("{MAKER_718}, table 5"),
    );
    let expansion = hot(
        &[
            (ROOM, 7.31),
            (200.0, 7.31),
            (400.0, 7.53),
            (600.0, 7.74),
            (800.0, 7.97),
            (1000.0, 8.09),
            (1200.0, 8.39),
            (1400.0, 8.91),
        ],
        Unit::MicroPerF,
        &format!("{MAKER_718}, table 5"),
    );
    let constants = format!("{MAKER_718}, table 2");
    Material {
        density: Some(typical(0.297, Unit::LbPerIn3, &constants)),
        elasticity: Some(Elasticity::Isotropic {
            young: elastic(|p| p.1 * 1e3, Unit::Ksi),
            poisson: elastic(|p| p.2, Unit::One),
        }),
        expansion: Some(Expansion {
            alpha: Directional::Same(expansion),
            kind: ExpansionKind::Mean {
                from: TemperatureUnit::Fahrenheit.to_kelvin(ROOM),
            },
        }),
        yield_strength: Some(strength(&[(ROOM, 150.0), (1200.0, 125.0)])),
        tensile_strength: Some(strength(&[(ROOM, 185.0), (1200.0, 145.0)])),
        conductivity: Some(Directional::Same(conductivity)),
        heat_capacity: Some(typical(435.0, Unit::JPerKgK, &constants)),
        melting_temperature: Some(typical(1260.0, Unit::DegreeC, &constants)),
        creep_rupture: tests(RuptureTests {
            scatter: SCATTER_718,
            note: "Mean of 14 lots of bar, plate and forgings; not below 300 MPa".into(),
            ..rupture(curves.collect(), Unit::MPa, RUPTURE_718)
        }),
        ..metal(
            "Nickel alloy 718, aged",
            "Nickel alloys",
            "Wrought alloy 2.4668 for turbine discs and fasteners up to about 650 \u{b0}C, solution treated and aged",
            [150, 148, 142],
        )
    }
}

fn alloy_713c() -> Material {
    let strength = |points| hot(points, Unit::Ksi, &format!("{REPORT_713C}, table 90"));
    let at =
        |f: f64, points: &[[f64; 2]]| CurveAt::at(TemperatureUnit::Fahrenheit.to_kelvin(f), points);
    // The values the table marks as extrapolated are left out.
    let curves = vec![
        at(1350.0, &[[1e3, 76.0], [1e4, 56.0]]),
        at(1500.0, &[[1e2, 60.0], [1e3, 44.0], [1e4, 30.0]]),
        at(1700.0, &[[1e2, 30.0], [1e3, 18.0], [1e4, 12.0]]),
        at(1800.0, &[[1e1, 29.0], [1e2, 21.0], [1e3, 13.0]]),
        at(2000.0, &[[1e1, 9.0], [1e2, 6.0]]),
    ];
    let density = Value::constant(7.91, Unit::GPerCm3)
        .sourced(Quality::Example, "Page of a steel dealer; to be checked");
    Material {
        density: Some(density),
        yield_strength: Some(strength(&[
            (ROOM, 106.0),
            (1000.0, 102.0),
            (1200.0, 104.0),
            (1400.0, 108.0),
            (1500.0, 95.0),
            (1600.0, 72.0),
            (1700.0, 55.0),
            (1800.0, 44.0),
        ])),
        tensile_strength: Some(strength(&[
            (ROOM, 123.0),
            (1000.0, 125.0),
            (1200.0, 125.0),
            (1400.0, 136.0),
            (1500.0, 120.0),
            (1600.0, 105.0),
            (1700.0, 85.0),
            (1800.0, 68.0),
        ])),
        creep_rupture: tests(rupture(
            curves,
            Unit::Ksi,
            &format!("{REPORT_713C}, table 91"),
        )),
        ..metal(
            "Nickel alloy 713C, cast",
            "Nickel alloys",
            "Cast alloy for small turbine wheels, as cast. No stiffness or expansion here: take them from the data sheet of the foundry",
            [146, 146, 138],
        )
    }
}

fn alloy_247() -> Material {
    let at =
        |f: f64, points: &[[f64; 2]]| CurveAt::at(TemperatureUnit::Fahrenheit.to_kelvin(f), points);
    let curves = vec![
        at(1600.0, &[[724.6, 45.0], [818.0, 45.0]]),
        at(1800.0, &[[126.6, 25.0], [220.8, 22.0], [412.1, 22.0]]),
    ];
    Material {
        creep_rupture: tests(RuptureTests {
            constant: Some(20.0),
            note: "Five tests, too few to fit the constant: 20 is assumed. That the tests at 45 ksi ran at 1600 \u{b0}F was read from the text around the table; to be checked".into(),
            ..rupture(curves, Unit::Ksi, RUPTURE_247)
        }),
        ..metal(
            "Nickel alloy 247, cast",
            "Nickel alloys",
            "Cast alloy with 10 % W and Hf for turbine wheels, fine grained and pressed hot. Creep rupture only: take the other values from the data sheet of the foundry",
            [142, 142, 136],
        )
    }
}

fn steel_4340_hot() -> Material {
    let values = |points, unit| {
        hot(points, unit, REPORT_4340).note(
            "Mean of the short tests at each temperature: above the 204 \u{b0}C of the tempering the steel softens further with time",
        )
    };
    // One test at 620 °F, no softer than those at 400 °F, is left out.
    let young = values(
        &[
            (ROOM, 29.15e3),
            (400.0, 28.25e3),
            (800.0, 26.2e3),
            (1000.0, 22.37e3),
            (1100.0, 15.3e3),
        ],
        Unit::Ksi,
    );
    Material {
        density: Some(typical(7850.0, Unit::KgPerM3, TYPICAL)),
        elasticity: Some(Elasticity::Isotropic {
            young,
            poisson: typical(0.3, Unit::One, TYPICAL),
        }),
        yield_strength: Some(values(
            &[
                (ROOM, 214.0),
                (400.0, 165.5),
                (620.0, 139.0),
                (800.0, 110.0),
                (1000.0, 46.7),
                (1100.0, 31.3),
            ],
            Unit::Ksi,
        )),
        tensile_strength: Some(values(
            &[
                (ROOM, 267.5),
                (400.0, 260.5),
                (620.0, 200.0),
                (800.0, 141.0),
                (1000.0, 80.7),
                (1100.0, 51.9),
            ],
            Unit::Ksi,
        )),
        ..metal(
            "Steel 4340, tempered at 204 \u{b0}C",
            "Machine steels",
            "Alloy steel 40NiCrMo7 at its highest strength, 24 to 593 \u{b0}C",
            [144, 148, 157],
        )
    }
}

fn steel_4340_cyclic() -> Material {
    let of =
        |v, unit| Some(typical(v, unit, STRAIN_4340).note("The points were read from a graph"));
    Material {
        density: Some(typical(7850.0, Unit::KgPerM3, TYPICAL)),
        elasticity: Some(Elasticity::Isotropic {
            young: typical(179_000.0, Unit::MPa, STRAIN_4340)
                .note("As the tests tell it; lower than usual for steel"),
            poisson: typical(0.3, Unit::One, TYPICAL),
        }),
        yield_strength: of(1180.0, Unit::MPa),
        tensile_strength: of(1240.0, Unit::MPa),
        strain_life: StrainLife {
            strength: of(1827.0, Unit::MPa),
            strength_exponent: of(-0.1043, Unit::One),
            ductility: of(1.053, Unit::One),
            ductility_exponent: of(-0.7029, Unit::One),
        },
        cyclic_curve: CyclicCurve {
            strength: of(1906.0, Unit::MPa),
            exponent: of(0.1633, Unit::One),
        },
        ..metal(
            "Steel 4340, 1240 MPa",
            "Machine steels",
            "Alloy steel 40NiCrMo7, quenched and tempered, with its strain life from 10 to 60 000 cycles",
            [148, 152, 160],
        )
    }
}
