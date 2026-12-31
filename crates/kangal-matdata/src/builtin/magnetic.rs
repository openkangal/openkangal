// SPDX-License-Identifier: AGPL-3.0-or-later
//! Electrical steels of the built-in library, and how other materials answer
//! a magnetic field (docs/design/material-data.md, "Sources").

use super::grade::grade;
use crate::curve::{CurveAt, FluxPart, Magnetization};
use crate::material::{Family, Material};
use crate::slot::Slot;
use crate::unit::Unit;
use crate::value::{Quality, Value};

const FIELDS: &str =
    "Surahammars Bruks, catalogue of non-oriented electrical steel, table of typical peak field strength at 50 Hz";
const BODY: &str =
    "Surahammars Bruks, catalogue of non-oriented electrical steel, table of typical physical properties";
const AT_50_HZ: &str =
    "Peaks at 50 Hz: a steady field needs a little less. Along and across the rolling direction together";
const PLATE: &str =
    "TEAM workshop problem 13, table of the steel of its plates, equation beyond 1.8 T";
const PLATE_NOTE: &str =
    "Measured on a plate of mild steel, not on this grade: carbon, cold work and heat treatment change the first part much";
const NEARLY_EMPTY: &str = "Public table of magnetic susceptibilities, rounded; to be checked";

/// The field (A/m) at a polarization of 0.1 to 1.8 T in steps of 0.1.
const M270: [f64; 18] = [
    30.0, 39.6, 46.0, 52.0, 58.2, 65.2, 73.3, 83.1, 95.5, 112.0, 136.0, 178.0, 272.0, 596.0,
    1700.0, 3880.0, 7160.0, 11_600.0,
];
const M530: [f64; 18] = [
    51.5, 68.1, 77.6, 85.6, 93.3, 101.0, 110.0, 120.0, 132.0, 147.0, 170.0, 208.0, 282.0, 470.0,
    1080.0, 2790.0, 5890.0, 10_400.0,
];

/// `[A/m, T]`, all of the flux density.
const MILD: &[[f64; 2]] = &[
    [45.0, 0.025],
    [75.0, 0.05],
    [120.0, 0.1],
    [173.0, 0.2],
    [201.0, 0.3],
    [222.0, 0.4],
    [240.0, 0.5],
    [250.0, 0.6],
    [265.0, 0.7],
    [280.0, 0.8],
    [300.0, 0.9],
    [330.0, 1.0],
    [365.0, 1.1],
    [415.0, 1.2],
    [500.0, 1.3],
    [640.0, 1.4],
    [890.0, 1.5],
    [1150.0, 1.55],
    [1940.0, 1.6],
    [3100.0, 1.65],
    [4370.0, 1.7],
    [6347.0, 1.75],
    [8655.0, 1.8],
    // From here by the equation.
    [15_000.0, 1.926],
    [25_000.0, 2.078],
    [35_000.0, 2.174],
    [44_000.0, 2.213],
];

/// Density (g/cm³), resistivity (µΩ·cm), yield and tensile strength (MPa),
/// Young's modulus along the rolling direction (MPa).
fn sheet(name: &str, about: &str, body: [f64; 5], fields: &[f64; 18]) -> Material {
    let [density, resistivity, yields, tensile, young] = body;
    let step = |(i, h): (usize, &f64)| [*h, (i + 1) as f64 / 10.0];
    let points: Vec<[f64; 2]> = fields.iter().enumerate().map(step).collect();
    grade(Family::Metal, "Sheet steels", name, [128, 134, 142])
        .about(about)
        .from(BODY)
        .density(density * 1e3)
        .put(Slot::Resistivity, resistivity * 1e-2)
        .usual(yields, tensile, "")
        .young(young)
        .note("Along the rolling direction; across it 15 GPa more")
        .usual_poisson(0.28)
        .with(|m| {
            m.magnetization = Some(Magnetization {
                part: FluxPart::Polarization,
                unit: Unit::Tesla,
                curves: vec![CurveAt::any(&points)],
                across: Vec::new(),
                quality: Quality::Typical,
                source: FIELDS.into(),
                note: AT_50_HZ.into(),
            });
        })
        .done()
}

/// Of chokes and transformers at 20 to 300 kHz.
fn power_ferrite() -> Material {
    grade(
        Family::Other,
        "Soft magnetic ferrites",
        "Ferrite MnZn for power",
        [72, 72, 78],
    )
    .about(
        "Manganese zinc ferrite; hardly conducts, brittle. Full at about 0.4 T, at 100 °C at 0.3 T",
    )
    .unchecked()
    .density(4850.0)
    .put(Slot::Permeability, 2200.0)
    .note("A typical value, not one of a data sheet: at a weak field and 25 °C grades lie between 1500 and 3500. Type that of the maker")
    .young(150_000.0)
    .note("A typical value, not one of a data sheet")
    .poisson(0.28)
    .done()
}

pub(super) fn materials() -> Vec<Material> {
    vec![
        sheet(
            "Electrical steel M270-35A",
            "Non-oriented electrical steel after EN 10106, sheet of 0.35 mm, for good machines",
            [7.65, 52.0, 450.0, 565.0, 185_000.0],
            &M270,
        ),
        sheet(
            "Electrical steel M530-50A",
            "Non-oriented electrical steel after EN 10106, sheet of 0.5 mm, for common machines",
            [7.70, 36.0, 295.0, 430.0, 200_000.0],
            &M530,
        ),
        power_ferrite(),
    ]
}

/// The groups of metals a magnetic field hardly notices.
const NOT_MAGNETIC: [&str; 6] = [
    "Aluminium alloys",
    "Aluminium castings",
    "Copper alloys",
    "Magnesium alloys",
    "Titanium alloys",
    "Zinc alloys",
];

/// Mild steels get a curve, metals without iron a permeability of 1.
pub(super) fn give(materials: &mut [Material]) {
    for name in ["Steel S235", "Steel S355"] {
        let own = materials.iter_mut().find(|m| m.name == name);
        let own = own.unwrap_or_else(|| panic!("no material {name}"));
        own.magnetization = Some(Magnetization {
            part: FluxPart::Whole,
            unit: Unit::Tesla,
            curves: vec![CurveAt::any(MILD)],
            across: Vec::new(),
            quality: Quality::Estimated,
            source: PLATE.into(),
            note: PLATE_NOTE.into(),
        });
    }
    let plain = materials.iter_mut();
    for m in plain.filter(|m| NOT_MAGNETIC.contains(&m.group.as_str())) {
        let value = Value::constant(1.0, Unit::One).sourced(Quality::Typical, NEARLY_EMPTY);
        m.set_slot(Slot::Permeability, Some(value))
            .expect("the unit fits");
    }
}
