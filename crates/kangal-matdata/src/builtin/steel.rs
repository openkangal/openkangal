// SPDX-License-Identifier: AGPL-3.0-or-later
//! Structural steels of the built-in library (docs/design/material-data.md).
//! What EN 1993 states was compared with its text; the strengths of EN 10025
//! with tables of producers.

use super::curves::hot_rolled;
use super::grade::grade;
use crate::curve::{AfterLast, CurveAt, SnCurves, StressMeasure};
use crate::elastic::Elasticity;
use crate::expansion::{Expansion, ExpansionKind};
use crate::material::{Family, Material};
use crate::slot::Slot;
use crate::table::{Outside, Table};
use crate::unit::{TemperatureUnit, Unit};
use crate::value::{Directional, Quality, Value};
use crate::ROOM_TEMPERATURE;

const PRODUCT: &str = "Tables of producers after EN 10025-2, beside table 3.1 of EN 1993-1-1";
const STRONGER: &str =
    "Tables of producers after EN 10025-3 and -4, beside table 3.1 of EN 1993-1-1";
const TEMPERED: &str = "Tables of producers after EN 10025-6";
const DESIGN: &str = "EN 1993-1-1:2005, 3.2.6";
const PLAIN: &str = "Outokumpu, Steel Grades, Properties and Global Standards, table 12";
const WEIGHT: &str = "EN 1993-1-2:2005, 3.2.2";
const FIRE: &str = "EN 1993-1-2:2005, table 3.1";
const HEAT: &str = "EN 1993-1-2:2005, 3.4.1";
const RADIATES: &str = "EN 1993-1-2:2005, 2.2";
const FATIGUE: &str = "EN 1993-1-9:2005, table 8.1 and figure 7.1";

/// The branch of these steels in the library's tree.
const GROUP: &str = "Structural steels";

/// Young's modulus of the design standard, MPa.
const YOUNG: f64 = 210_000.0;

/// Ohm mm²/m, and what it was measured on.
const RESISTIVITY: f64 = 0.18;
const UNALLOYED: &str = "Of the unalloyed steel 1.0345, room temperature";

pub(super) fn materials() -> Vec<Material> {
    vec![
        steel(),
        rolled(
            "Steel S235",
            "1.0038 (S235JR), formerly St 37-2",
            235.0,
            360.0,
        ),
        rolled(
            "Steel S275",
            "1.0044 (S275JR), formerly St 44-2",
            275.0,
            410.0,
        ),
        s355(),
        s355_hot(),
        structural(&S460),
        structural(&S690),
    ]
}

/// The lowest strengths of a grade, MPa, and what they hold for.
struct Strength<'a> {
    name: &'a str,
    yields: f64,
    /// The thickness of `yields`, and what thicker ones have.
    thickness: &'a str,
    tensile: f64,
    /// The thickness of `tensile`.
    pulled: &'a str,
    source: &'a str,
}

const S460: Strength = Strength {
    name: "Steel S460",
    yields: 460.0,
    thickness: "up to 16 mm; 440 up to 40, 430 up to 63, 410 up to 80 mm",
    tensile: 540.0,
    pulled: "up to 40 mm; S460M 530 up to 63, 510 up to 80 mm",
    source: STRONGER,
};
const S690: Strength = Strength {
    name: "Steel S690",
    yields: 690.0,
    thickness: "up to 50 mm; 650 up to 100, 630 up to 150 mm",
    tensile: 770.0,
    pulled: "from 3 to 50 mm; 760 up to 100, 710 up to 150 mm",
    source: TEMPERED,
};

/// What thicker plates and sections of the common grades have.
fn thicker(yields: f64) -> &'static str {
    match yields as u32 {
        235 => "up to 16 mm; 225 up to 40, 215 up to 80 mm",
        275 => "up to 16 mm; 265 up to 40, 255 up to 63, 245 up to 80 mm",
        _ => "up to 16 mm; 345 up to 40, 335 up to 63, 325 up to 80 mm",
    }
}

const COLOR: [u8; 3] = [158, 163, 170];

/// The steel a part has when nobody chose a grade: one number for each value.
fn steel() -> Material {
    grade(Family::Metal, GROUP, "Steel", COLOR)
        .about("General structural steel, strength as S235")
        .stated(WEIGHT)
        .density(7850.0)
        .stated(DESIGN)
        .young(YOUNG)
        .poisson(0.3)
        .expansion(12.0)
        .note("Stated up to 100 \u{b0}C")
        .unchecked()
        .conductivity(50.0)
        .heat_capacity(460.0)
        .from(PRODUCT)
        .least(235.0, 360.0, "thickness up to 16 mm")
        .from(PLAIN)
        .put(Slot::Resistivity, RESISTIVITY)
        .note(UNALLOYED)
        .done()
}

fn standard(v: f64, unit: Unit, source: &str) -> Value {
    Value::constant(v, unit).sourced(Quality::Standard, source)
}

/// Over °C, for a steel that is not meant for heat: the ends hold outside.
fn warm(points: &[(f64, f64)], unit: Unit) -> Value {
    let table = Table::new(TemperatureUnit::Celsius, points).outside(Outside::Hold);
    Value::table(table, unit).sourced(Quality::Standard, HEAT)
}

fn table(points: &[(f64, f64)], unit: Unit, source: &str) -> Value {
    let table = Table::new(TemperatureUnit::Celsius, points);
    Value::table(table, unit).sourced(Quality::Standard, source)
}

/// A structural steel with its lowest strengths.
fn structural(s: &Strength) -> Material {
    let least = |v, thickness: &str| {
        Value::constant(v, Unit::MPa)
            .sourced(Quality::Typical, s.source)
            .note(&format!("Smallest value: thickness {thickness}"))
    };
    Material {
        description: "Structural steel; the lowest strengths of the grade in thin sections. Thicker ones have less: see the note of the yield strength"
            .into(),
        group: GROUP.into(),
        color: COLOR,
        density: Some(standard(7850.0, Unit::KgPerM3, WEIGHT)),
        elasticity: Some(Elasticity::Isotropic {
            young: standard(YOUNG, Unit::MPa, DESIGN),
            poisson: standard(0.3, Unit::One, DESIGN),
        }),
        expansion: Some(Expansion {
            alpha: Directional::Same(
                standard(1.2e-5, Unit::PerK, DESIGN).note("Stated up to 100 °C"),
            ),
            kind: ExpansionKind::Mean {
                from: ROOM_TEMPERATURE,
            },
        }),
        yield_strength: Some(least(s.yields, s.thickness)),
        tensile_strength: Some(least(s.tensile, s.pulled)),
        conductivity: Some(Directional::Same(warm(&CONDUCTIVITY, Unit::WPerMK))),
        heat_capacity: Some(warm(&heat_capacities(), Unit::JPerKgK)),
        resistivity: Some(
            Value::constant(RESISTIVITY, Unit::OhmMm2PerM)
                .sourced(Quality::Typical, PLAIN)
                .note(UNALLOYED),
        ),
        emissivity: Some(
            standard(0.7, Unit::One, RADIATES)
                .note("In a fire; bare rolled steel that is bright radiates less"),
        ),
        ..Material::new(s.name, Family::Metal)
    }
}

/// One of the common grades, with the curve of a hot rolled steel.
fn rolled(name: &str, also: &str, yields: f64, tensile: f64) -> Material {
    let mut m = structural(&Strength {
        name,
        yields,
        thickness: thicker(yields),
        tensile,
        pulled: "from 3 to 100 mm",
        source: PRODUCT,
    });
    m.description += &format!(". Also {also}");
    m.stress_strain = Some(hot_rolled(yields, tensile, YOUNG));
    m
}

fn s355() -> Material {
    let mut m = rolled(
        "Steel S355",
        "1.0577 (S355J2), formerly St 52-3",
        355.0,
        470.0,
    );
    m.sn_curve = Some(detail_category(160.0));
    m
}

fn hundredths(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

/// The design curve for direct stress of a detail category: the category is
/// the stress range at 2 million cycles, the slope 3 up to 5 million, then 5
/// up to the cut-off at 100 million.
fn detail_category(category: f64) -> SnCurves {
    let slope3 = |n: f64| category * (2e6 / n).cbrt();
    let points = [
        [1e4, hundredths(slope3(1e4))],
        [2e6, category],
        [5e6, hundredths(slope3(5e6))],
        [1e8, hundredths(slope3(5e6) * 0.05_f64.powf(0.2))],
    ];
    SnCurves {
        stress: StressMeasure::Range,
        stress_ratio: None,
        unit: Unit::MPa,
        after_last: AfterLast::Endless,
        curves: vec![CurveAt::any(&points)],
        quality: Quality::Standard,
        source: format!("{FATIGUE}, detail category {category}"),
        note: "Design curve for rolled plates and flats without welds or notches, before partial \
               factors; a weld needs its own, lower category"
            .into(),
    }
}

/// S355 with the temperature dependence of the fire design standard.
fn s355_hot() -> Material {
    let share = |full: f64, shares: &[(f64, f64)]| -> Vec<(f64, f64)> {
        shares
            .iter()
            .map(|&(t, k)| (t, hundredths(full * k)))
            .collect()
    };
    let young = share(
        YOUNG,
        &[
            (20.0, 1.0),
            (100.0, 1.0),
            (200.0, 0.9),
            (300.0, 0.8),
            (400.0, 0.7),
            (500.0, 0.6),
            (600.0, 0.31),
        ],
    );
    let yields = share(
        355.0,
        &[(20.0, 1.0), (400.0, 1.0), (500.0, 0.78), (600.0, 0.47)],
    );
    Material {
        description: "Structural steel S355 from 20 to 600 °C, values of the fire design standard"
            .into(),
        group: GROUP.into(),
        color: COLOR,
        density: Some(standard(7850.0, Unit::KgPerM3, WEIGHT)),
        elasticity: Some(Elasticity::Isotropic {
            young: table(&young, Unit::MPa, FIRE),
            poisson: standard(0.3, Unit::One, DESIGN)
                .note("Stated without a temperature; used at every one"),
        }),
        expansion: Some(Expansion {
            // The standard's elongation 1.2e-5 T + 4e-9 T² - 2.416e-4 (T in °C)
            // is exactly (T - 20)(1.208e-5 + 4e-9 T): a mean coefficient from
            // 20 °C that is linear in T.
            alpha: Directional::Same(table(
                &[(20.0, 12.16), (600.0, 14.48)],
                Unit::MicroPerK,
                HEAT,
            )),
            kind: ExpansionKind::Mean {
                from: ROOM_TEMPERATURE,
            },
        }),
        yield_strength: Some(
            table(&yields, Unit::MPa, FIRE)
                .note("Smallest value: effective yield strength at 2 % strain"),
        ),
        conductivity: Some(Directional::Same(table(&CONDUCTIVITY, Unit::WPerMK, HEAT))),
        heat_capacity: Some(
            table(&heat_capacities(), Unit::JPerKgK, HEAT)
                .note("Points of the standard's formula, linear between"),
        ),
        ..Material::new("Steel S355, 20 to 600 °C", Family::Metal)
    }
}

/// 54 - 0.0333 T, T in °C.
const CONDUCTIVITY: [(f64, f64); 2] = [(20.0, 53.334), (600.0, 34.02)];

/// Points of the formula of [`heat_capacity`].
fn heat_capacities() -> Vec<(f64, f64)> {
    std::iter::once(20.0)
        .chain((1..=12).map(|i| 50.0 * f64::from(i)))
        .map(|t| (t, (heat_capacity(t) * 10.0).round() / 10.0))
        .collect()
}

/// The standard's formula for 20 to 600 °C, J/(kg·K).
fn heat_capacity(t: f64) -> f64 {
    425.0 + t * (0.773 + t * (-1.69e-3 + t * 2.22e-6))
}
