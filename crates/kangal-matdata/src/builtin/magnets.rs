// SPDX-License-Identifier: AGPL-3.0-or-later
//! Permanent magnets of the built-in library
//! (docs/design/material-data.md, "Sources").
//!
//! AlNiCo is left out: against a field of its own it does not follow a
//! straight line, which is how a study takes a magnet.

use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::slot::Slot;
use crate::table::Table;
use crate::unit::{TemperatureUnit, Unit};
use crate::value::{Quality, Value};

const SINTERED: &str = "Arnold Magnetic Technologies, table of sintered neodymium iron boron";
const DERIVED: &str =
    "Derived from the remanence and the energy product of the same table by the equation (BH)max = Br²/(4 μ0 μ)";
const SAMARIUM: &str = "Adams Magnetic Products, table of grades, middle of the range";
const FERRITE: &str = "Public table of hard ferrites, second hand; to be checked";

pub(super) fn materials() -> Vec<Material> {
    let mut all: Vec<Material> = NEODYMIUM.iter().map(neodymium).collect();
    all.extend([samarium(), ferrite()]);
    all
}

fn magnet(family: Family, name: &str, color: [u8; 3]) -> Grade {
    grade(family, "Permanent magnets", name, color)
}

/// Name, remanence (T) and coercivity (kA/m) at 20 °C, what a degree takes
/// off the coercivity (%), the highest temperature (°C).
const NEODYMIUM: &[(&str, f64, f64, f64, f64)] = &[
    ("Magnet NdFeB N35", 1.210, 955.0, 0.618, 80.0),
    ("Magnet NdFeB N42", 1.315, 955.0, 0.618, 80.0),
    ("Magnet NdFeB N52", 1.450, 875.0, 0.618, 60.0),
    ("Magnet NdFeB N42SH", 1.310, 1592.0, 0.549, 150.0),
    ("Magnet NdFeB N40UH", 1.285, 1990.0, 0.465, 180.0),
];

/// What a degree takes off the remanence, %.
const REMANENCE_LOSS: f64 = 0.12;

/// From 20 °C to the highest temperature of the grade; hotter has no value.
fn falling(at_room: f64, loss: f64, hottest: f64) -> Table {
    let hot = at_room * (1.0 - 0.01 * loss * (hottest - 20.0));
    let points = [(20.0, at_room), (hottest, (hot * 1e4).round() / 1e4)];
    Table::new(TemperatureUnit::Celsius, &points)
}

fn neodymium(&(name, kept, against, loss, hottest): &(&str, f64, f64, f64, f64)) -> Material {
    let over_heat = |m: &mut Material, slot: Slot, unit: Unit, table: Table| {
        let value = Value::table(table, unit).sourced(Quality::Typical, SINTERED);
        m.set_slot(slot, Some(value)).expect("the unit fits");
    };
    magnet(Family::Metal, name, [150, 152, 158])
        .about("Sintered neodymium iron boron, along its direction of pressing; brittle, rusts without a coat")
        .from(SINTERED)
        .density(7500.0)
        .put(Slot::Resistivity, 1.8)
        .put(Slot::ServiceTemperature, hottest)
        .with(|m| {
            let remanence = falling(kept, REMANENCE_LOSS, hottest);
            over_heat(m, Slot::Remanence, Unit::Tesla, remanence);
            let coercivity = falling(against, loss, hottest);
            over_heat(m, Slot::Coercivity, Unit::KAPerM, coercivity);
        })
        .estimated(DERIVED)
        .put(Slot::Permeability, 1.03)
        .unchecked()
        .young(160_000.0)
        .poisson(0.24)
        .done()
}

fn samarium() -> Material {
    magnet(Family::Metal, "Magnet Sm2Co17", [140, 142, 150])
        .about("Sintered samarium cobalt of 24 to 26 MGOe, for heat; very brittle")
        .from(SAMARIUM)
        .put(Slot::Remanence, 1.035)
        .put(Slot::Coercivity, 1432.0)
        .note("Smallest value: 18 kOe")
        .estimated(DERIVED)
        .put(Slot::Permeability, 1.07)
        .unchecked()
        .density(8300.0)
        .put(Slot::Resistivity, 0.86)
        .young(150_000.0)
        .poisson(0.27)
        .done()
}

fn ferrite() -> Material {
    magnet(Family::Other, "Magnet hard ferrite Y30BH", [70, 70, 74])
        .about("Anisotropic strontium ferrite; hardly conducts, does not rust, brittle")
        .from(FERRITE)
        .put(Slot::Remanence, 0.385)
        .put(Slot::Coercivity, 238.0)
        .put(Slot::Permeability, 1.05)
        .unchecked()
        .density(4900.0)
        .young(150_000.0)
        .poisson(0.28)
        .done()
}
