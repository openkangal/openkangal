// SPDX-License-Identifier: AGPL-3.0-or-later
//! Permittivity, loss, leak and dielectric strength of the insulators of the built-in
//! library (docs/design/material-data.md, "Sources").

use crate::material::Material;
use crate::slot::Slot;
use crate::value::{Quality, Value};

const PLASTICS: &str =
    "Table \"Electrical Properties of Plastic Materials\" of a plastics distributor";
const GLASS: &str = "Corning data sheet of glass 7740: 20 °C, 1 MHz";
const PUBLIC: &str =
    "Public table of dielectric constants and strengths, second hand; to be checked";
const LAYER: &str =
    "Of a layer of about a millimetre between flat plates; edges, moisture, age and an alternating voltage lower it much";

/// Name, permittivity over that of empty space and strength (kV/mm; 0: not
/// known), source. Of a range the middle and the lowest strength.
const GIVEN: &[(&str, f64, f64, &str)] = &[
    ("ABS", 3.25, 20.0, PLASTICS),
    ("PA6", 3.6, 25.0, PLASTICS),
    ("PA66", 3.4, 25.0, PLASTICS),
    ("PC", 2.9, 15.0, PLASTICS),
    ("POM", 3.7, 20.0, PLASTICS),
    ("PET", 3.0, 17.0, PLASTICS),
    ("PTFE", 2.05, 50.0, PLASTICS),
    ("PP", 2.4, 30.0, PLASTICS),
    ("PE-HD", 2.35, 22.0, PLASTICS),
    ("PVC-U", 2.9, 14.0, PLASTICS),
    ("Borosilicate glass", 4.6, 0.0, GLASS),
    ("Alumina 99.5 %", 9.6, 0.0, PUBLIC),
    ("FR-4 laminate", 5.2, 27.0, PUBLIC),
    ("Air", 1.000_59, 1.2, PUBLIC),
];

const RF_TABLE: &str = "RF Cafe, table \"Dielectric Constant, Strength, & Loss Tangent\"";

/// Name, the tangent of the loss angle, where it was measured, source. Those
/// whose value the sources give for no frequency, or only for a low one, are
/// left out. A laminate differs by its resin and with the frequency.
const LOST: &[(&str, f64, &str, &str)] = &[
    ("PC", 0.01, "At 1 MHz", PLASTICS),
    ("POM", 0.005, "At 1 MHz", PLASTICS),
    ("PP", 4e-4, "At 1 MHz", PLASTICS),
    ("PTFE", 2.8e-4, "At 3 GHz", RF_TABLE),
    ("PE-HD", 3.1e-4, "At 3 GHz", RF_TABLE),
    ("Borosilicate glass", 0.005, "At 1 MHz", GLASS),
    ("Alumina 99.5 %", 2e-4, "At 1 GHz", RF_TABLE),
    (
        "FR-4 laminate",
        0.008,
        "At 3 GHz; many makers give 0.015 to 0.02: use the data sheet of the board",
        RF_TABLE,
    ),
];

const LEAKS: &str = "Dry and at room temperature, only its power of ten is meant: warmth, moisture and additives lower it, some ten degrees tenfold";

/// Name and resistivity in ohm cm, all of the table of plastics. Of a range
/// the middle of its powers of ten; of "more than" that number.
const LEAKING: &[(&str, f64)] = &[
    ("ABS", 1e15),
    ("PA6", 5e12),
    ("PA66", 1e13),
    ("PC", 1e15),
    ("POM", 1e15),
    ("PET", 1e14),
    ("PTFE", 3e18),
    ("PP", 1e17),
    ("PE-HD", 3e16),
    ("PVC-U", 1e16),
];

/// ohm mm²/m in a ohm cm.
const CENTI: f64 = 1e4;

/// Gives the insulators their electric values.
pub(super) fn give(materials: &mut [Material]) {
    for (name, permittivity, strength, source) in GIVEN {
        let own = materials.iter_mut().find(|m| m.name == *name);
        let own = own.unwrap_or_else(|| panic!("no material {name}"));
        let mut put = |slot: Slot, v: f64, note: &str| {
            let value = Value::constant(v, slot.usual_unit())
                .sourced(Quality::Typical, source)
                .note(note);
            own.set_slot(slot, Some(value)).expect("the unit fits");
        };
        put(Slot::Permittivity, *permittivity, "");
        if *strength > 0.0 {
            put(Slot::DielectricStrength, *strength, LAYER);
        }
    }
    for (name, resistivity) in LEAKING {
        let own = materials.iter_mut().find(|m| m.name == *name);
        let own = own.unwrap_or_else(|| panic!("no material {name}"));
        let value = Value::constant(CENTI * resistivity, Slot::Resistivity.usual_unit())
            .sourced(Quality::Typical, PLASTICS)
            .note(LEAKS);
        own.set_slot(Slot::Resistivity, Some(value))
            .expect("the unit fits");
    }
    for (name, tangent, at, source) in LOST {
        let own = materials.iter_mut().find(|m| m.name == *name);
        let own = own.unwrap_or_else(|| panic!("no material {name}"));
        let value = Value::constant(*tangent, Slot::LossTangent.usual_unit())
            .sourced(Quality::Typical, source)
            .note(at);
        own.set_slot(Slot::LossTangent, Some(value))
            .expect("the unit fits");
    }
}
