// SPDX-License-Identifier: AGPL-3.0-or-later
//! Gases and liquids of the built-in library, with tables from public sources
//! (docs/design/material-data.md, "Sources").

use crate::material::{Family, Material};
use crate::table::{Outside, Table};
use crate::unit::{TemperatureUnit, Unit};
use crate::value::{Directional, Quality, Value};

const AIR: &str = "Y. A. Cengel, J. M. Cimbala, Fluid Mechanics, 3rd ed. (2014), table A-9";
const WATER: &str = "Y. A. Cengel, J. M. Cimbala, Fluid Mechanics, 3rd ed. (2014), table A-3";
const BURNED: &str =
    "D. J. Poferl, R. A. Svehla, K. Lewandowski, NASA TN D-5452 (1969), table VI, fuel to air 0.02";
const JET_A: &str = "T. J. Bruno and others, NISTIR 6659 (2010), sample Jet-A-4658";
const OIL: &str = "NISTIR 8263 (2019), oil after MIL-PRF-23699";

pub(super) fn materials() -> Vec<Material> {
    vec![air(), combustion_gas(), water(), turbine_oil(), kerosene()]
}

fn fluid(name: &str, group: &str, description: &str, color: [u8; 3]) -> Material {
    Material {
        group: group.into(),
        description: description.into(),
        color,
        ..Material::new(name, Family::Fluid)
    }
}

/// One table of a fluid.
fn value(scale: TemperatureUnit, points: &[(f64, f64)], unit: Unit, source: &str) -> Value {
    Value::table(Table::new(scale, points), unit).sourced(Quality::Typical, source)
}

/// Columns of a table whose rows start with the temperature.
fn columns<const N: usize>(
    rows: &[[f64; N]],
    scale: TemperatureUnit,
    source: &str,
) -> impl Fn(usize, Unit) -> Value {
    let rows = rows.to_vec();
    let source = source.to_owned();
    move |at, unit| {
        let points: Vec<(f64, f64)> = rows.iter().map(|r| (r[0], r[at])).collect();
        value(scale, &points, unit, &source)
    }
}

/// Celsius, J/(kg K), W/(m K), 1e-5 Pa s.
const AIR_ROWS: &[[f64; 4]] = &[
    [-20.0, 1005.0, 0.02211, 1.630],
    [0.0, 1006.0, 0.02364, 1.729],
    [20.0, 1007.0, 0.02514, 1.825],
    [40.0, 1007.0, 0.02662, 1.918],
    [60.0, 1007.0, 0.02808, 2.008],
    [80.0, 1008.0, 0.02953, 2.096],
    [100.0, 1009.0, 0.03095, 2.181],
    [140.0, 1013.0, 0.03374, 2.345],
    [200.0, 1023.0, 0.03779, 2.577],
    [250.0, 1033.0, 0.04104, 2.760],
    [300.0, 1044.0, 0.04418, 2.934],
    [350.0, 1056.0, 0.04721, 3.101],
    [400.0, 1069.0, 0.05015, 3.261],
    [500.0, 1093.0, 0.05572, 3.563],
    [600.0, 1115.0, 0.06093, 3.846],
    [700.0, 1135.0, 0.06581, 4.111],
    [800.0, 1153.0, 0.07037, 4.362],
    [900.0, 1169.0, 0.07465, 4.600],
    [1000.0, 1184.0, 0.07868, 4.826],
    [1500.0, 1234.0, 0.09599, 5.817],
];

/// 1e-5 Pa s.
fn hundred_thousandth(v: Value) -> Value {
    match v.data {
        crate::value::Data::Table(mut t) => {
            for x in &mut t.values {
                // Rounded: 1.63 times ten is 16.3, without further digits.
                *x = (*x * 1e4).round() / 1e3;
            }
            Value {
                data: crate::value::Data::Table(t),
                unit: Unit::MicroPaS,
                ..v
            }
        }
        _ => v,
    }
}

fn air() -> Material {
    let of = columns(AIR_ROWS, TemperatureUnit::Celsius, AIR);
    let gas = Value::constant(287.05, Unit::JPerKgK)
        .sourced(Quality::Typical, AIR)
        .note("From the densities of the table at 1 atm");
    Material {
        gas_constant: Some(gas),
        heat_capacity: Some(of(1, Unit::JPerKgK)),
        conductivity: Some(Directional::Same(of(2, Unit::WPerMK))),
        viscosity: Some(hundred_thousandth(of(3, Unit::MicroPaS))),
        ..fluid(
            "Air",
            "Gases",
            "Dry air as an ideal gas, -20 to 1500 \u{b0}C",
            [205, 225, 240],
        )
    }
}

/// Kelvin, J/(g K), 1e-2 W/(m K), 1e-5 Pa s. The row at 300 K is left out:
/// water condenses there.
const BURNED_ROWS: &[[f64; 4]] = &[
    [400.0, 1.035, 3.2, 2.20],
    [500.0, 1.055, 3.8, 2.60],
    [600.0, 1.079, 4.48, 2.96],
    [700.0, 1.105, 5.10, 3.28],
    [800.0, 1.131, 5.73, 3.58],
    [900.0, 1.156, 6.32, 3.87],
    [1000.0, 1.179, 6.90, 4.14],
    [1100.0, 1.199, 7.45, 4.40],
    [1200.0, 1.218, 7.99, 4.65],
    [1300.0, 1.236, 8.58, 4.89],
    [1400.0, 1.254, 9.12, 5.13],
    [1500.0, 1.273, 9.71, 5.36],
    [1600.0, 1.293, 10.3, 5.59],
    [1700.0, 1.314, 10.9, 5.82],
    [1800.0, 1.338, 11.5, 6.04],
    [1900.0, 1.365, 12.3, 6.26],
    [2000.0, 1.399, 13.1, 6.47],
];

fn combustion_gas() -> Material {
    let of = columns(BURNED_ROWS, TemperatureUnit::Kelvin, BURNED);
    let conductivity: Vec<(f64, f64)> = (BURNED_ROWS.iter())
        .map(|r| (r[0], (r[2] * 1e4).round() / 1e6))
        .collect();
    let conductivity = value(TemperatureUnit::Kelvin, &conductivity, Unit::WPerMK, BURNED);
    let gas = Value::constant(287.0, Unit::JPerKgK)
        .sourced(Quality::Typical, BURNED)
        .note("From the molar mass 28.97 of the table");
    Material {
        gas_constant: Some(gas),
        heat_capacity: Some(of(1, Unit::KJPerKgK)),
        conductivity: Some(Directional::Same(conductivity)),
        viscosity: Some(hundred_thousandth(of(3, Unit::MicroPaS))),
        ..fluid(
            "Combustion gas, kerosene 1:50",
            "Gases",
            "Kerosene burned in fifty times its mass of air, as in a small gas turbine; 127 to 1727 \u{b0}C at 3 bar",
            [235, 200, 170],
        )
    }
}

/// Celsius, kg/m3, J/(kg K), W/(m K), mPa s.
const WATER_ROWS: &[[f64; 5]] = &[
    [0.01, 999.8, 4217.0, 0.561, 1.792],
    [5.0, 999.9, 4205.0, 0.571, 1.519],
    [10.0, 999.7, 4194.0, 0.580, 1.307],
    [15.0, 999.1, 4186.0, 0.589, 1.138],
    [20.0, 998.0, 4182.0, 0.598, 1.002],
    [25.0, 997.0, 4180.0, 0.607, 0.891],
    [30.0, 996.0, 4178.0, 0.615, 0.798],
    [40.0, 992.1, 4179.0, 0.631, 0.653],
    [50.0, 988.1, 4181.0, 0.644, 0.547],
    [60.0, 983.3, 4185.0, 0.654, 0.467],
    [70.0, 977.5, 4190.0, 0.663, 0.404],
    [80.0, 971.8, 4197.0, 0.670, 0.355],
    [90.0, 965.3, 4206.0, 0.675, 0.315],
    [100.0, 957.9, 4217.0, 0.679, 0.282],
];

fn freezing(v: f64, unit: Unit) -> Value {
    Value::constant(v, unit).sourced(Quality::Typical, super::minerals::ICE)
}

fn water() -> Material {
    let of = columns(WATER_ROWS, TemperatureUnit::Celsius, WATER);
    Material {
        density: Some(of(1, Unit::KgPerM3)),
        heat_capacity: Some(of(2, Unit::JPerKgK)),
        conductivity: Some(Directional::Same(of(3, Unit::WPerMK))),
        viscosity: Some(of(4, Unit::MilliPaS)),
        melting_temperature: Some(freezing(0.0, Unit::DegreeC)),
        melting_end: Some(freezing(0.0, Unit::DegreeC)),
        latent_heat: Some(freezing(super::minerals::ICE_LATENT, Unit::JPerKg)),
        ..fluid(
            "Water",
            "Liquids",
            "Liquid water, 0 to 100 \u{b0}C; the pressure hardly matters",
            [120, 170, 220],
        )
    }
}

/// A value nearly straight over the temperature: it goes on past the tests.
fn straight(points: &[(f64, f64)], unit: Unit, source: &str) -> Value {
    let table = Table::new(TemperatureUnit::Kelvin, points).outside(Outside::Extrapolate);
    Value::table(table, unit).sourced(Quality::Typical, source)
}

fn turbine_oil() -> Material {
    let viscosity = [
        (290.04, 71.13),
        (300.01, 44.20),
        (310.09, 28.13),
        (320.09, 19.48),
        (330.06, 13.92),
        (339.96, 9.846),
        (350.01, 7.893),
        (380.06, 4.372),
        (400.0, 2.709),
    ];
    let viscosity = value(
        TemperatureUnit::Kelvin,
        &viscosity,
        Unit::MilliPaS,
        &format!("{OIL}, table B4"),
    );
    let density = [
        (278.15, 1003.53),
        (293.15, 992.09),
        (313.15, 976.97),
        (343.15, 954.42),
    ];
    let heat = [
        (273.15, 1.737),
        (293.15, 1.785),
        (323.15, 1.868),
        (353.15, 1.953),
        (393.15, 2.067),
        (433.15, 2.181),
        (473.15, 2.291),
    ];
    // Only the part near room temperature was read.
    let conductivity = Value::constant(0.145, Unit::WPerMK)
        .sourced(Quality::Typical, &format!("{OIL}, table A4"))
        .note("At 300 K and the pressure of the atmosphere; hardly falls with heat");
    Material {
        density: Some(straight(
            &density,
            Unit::KgPerM3,
            &format!("{OIL}, table 23"),
        )),
        heat_capacity: Some(straight(&heat, Unit::KJPerKgK, &format!("{OIL}, table 14"))),
        conductivity: Some(Directional::Same(conductivity)),
        viscosity: Some(viscosity),
        ..fluid(
            "Turbine oil, MIL-PRF-23699",
            "Liquids",
            "Synthetic oil for the bearings of gas turbines, 17 to 127 \u{b0}C",
            [215, 175, 80],
        )
    }
}

fn kerosene() -> Material {
    let viscosity = [
        (263.15, 3.1011),
        (273.15, 2.3878),
        (283.15, 1.9043),
        (293.15, 1.5608),
        (303.15, 1.3070),
        (313.15, 1.1136),
        (323.15, 0.96220),
        (333.15, 0.84115),
        (343.15, 0.74245),
        (353.15, 0.66055),
        (363.15, 0.59165),
        (373.15, 0.53287),
    ];
    let density = [
        (263.15, 825.08),
        (293.15, 803.06),
        (323.15, 780.88),
        (343.15, 765.98),
        (373.15, 743.38),
    ];
    let conductivity = [
        (302.4, 0.1120),
        (321.1, 0.1095),
        (340.0, 0.1069),
        (360.9, 0.1039),
        (380.1, 0.1012),
        (400.3, 0.0983),
    ];
    let measured = |points: &[(f64, f64)], unit| {
        let source = format!("{JET_A}, table 26");
        value(TemperatureUnit::Kelvin, points, unit, &source)
    };
    let heat = [(263.15, 1.7934), (373.15, 2.2330)];
    let heat = straight(
        &heat,
        Unit::KJPerKgK,
        "T. J. Bruno and others, NISTIR 6659 (2010), equation for the heat capacity of JP-8",
    )
    .note("Of the nearly equal fuel JP-8");
    let conductivity = straight(&conductivity, Unit::WPerMK, &format!("{JET_A}, table A3"));
    Material {
        density: Some(measured(&density, Unit::KgPerM3)),
        heat_capacity: Some(heat),
        conductivity: Some(Directional::Same(conductivity)),
        viscosity: Some(measured(&viscosity, Unit::MilliPaS)),
        ..fluid(
            "Kerosene, Jet A",
            "Liquids",
            "Fuel for gas turbines, -10 to 100 \u{b0}C",
            [230, 210, 140],
        )
    }
}
