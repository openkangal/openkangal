// SPDX-License-Identifier: AGPL-3.0-or-later
//! Toughness and crack growth of the built-in library, given to the grades
//! they belong to (docs/design/material-data.md, "Sources").
//!
//! The plain "Steel" of a part nobody chose a grade for gets none: how tough
//! it is depends on the grade far more than its strength does.

use crate::material::{Family, Material};
use crate::slot::Slot;
use crate::value::{Quality, Value};
use crate::ROOM_TEMPERATURE;

const RULES: &str = "American Bureau of Shipping, Guidance Notes on Fracture Analysis for Marine and Offshore Structures (2022), section 5 with table 3, after BS 7910";
const GROWS: &str = "Upper bound for design, in air up to 100 \u{b0}C; a mean curve is slower";
const CARRIED: &str = "The values of steel carried over by the stiffness, for a first estimate";
const BOOK: &str =
    "E. R. Johnson, Aerospace Structures, Virginia Tech, table 13.2, after Dowling (1999)";
const CHARPY: &str =
    "Lower bound for 27 J in the notch bar test and 25 mm thickness, after BS 7910; to be checked";

/// Metres per cycle at 1 MPa·√m for steel, with the exponent 3.
const FACTOR: f64 = 1.65e-11;
const EXPONENT: f64 = 3.0;
/// MPa·√m at load ratios up to 0 and from 0.5 on.
const THRESHOLD: [f64; 2] = [5.4, 2.0];
/// MPa. The rule is stated for steels up to this yield strength, and for the
/// others by their stiffness beside that of steel.
const STRONGEST: f64 = 600.0;
const STEEL: f64 = 207_000.0;
/// Of aluminium in air.
const LEAST_OF_ALUMINIUM: f64 = 0.7;

const AUSTENITIC: &[&str] = &[
    "Stainless steel 30",
    "Stainless steel 316",
    "Stainless steel 321",
    "Stainless steel 904L",
];

/// Names, toughness (MPa·√m), source and what it was measured on.
const TOUGH: &[(&str, f64, &str, &str)] = &[
    (
        "Aluminium 2014-T6",
        24.0,
        BOOK,
        "Of 2014-T651 along the rolling direction",
    ),
    (
        "Aluminium 2024-T3",
        34.0,
        BOOK,
        "Of 2024-T351 along the rolling direction",
    ),
    (
        "Aluminium 7075-T6",
        29.0,
        BOOK,
        "Of 7075-T651 along the rolling direction",
    ),
    ("Titanium Ti-6Al-4V", 66.0, BOOK, "Annealed"),
    (
        "Steel S235",
        62.0,
        CHARPY,
        "At the temperature of the notch bar test of the quality",
    ),
    (
        "Steel S275",
        62.0,
        CHARPY,
        "At the temperature of the notch bar test of the quality",
    ),
    (
        "Steel S355",
        62.0,
        CHARPY,
        "At the temperature of the notch bar test of the quality",
    ),
    (
        "Steel S355, 20 to 600 °C",
        62.0,
        CHARPY,
        "At the temperature of the notch bar test of the quality",
    ),
];

/// Gives every material what is known of cracks in it.
pub(super) fn give(materials: &mut [Material]) {
    for m in materials.iter_mut().filter(|m| m.family == Family::Metal) {
        if let Some((_, v, source, note)) = TOUGH.iter().find(|t| m.name == t.0) {
            put(
                m,
                Slot::FractureToughness,
                *v,
                Quality::Typical,
                source,
                note,
            );
        }
        grows(m);
    }
}

fn put(m: &mut Material, slot: Slot, v: f64, quality: Quality, source: &str, note: &str) {
    let value = Value::constant(v, slot.usual_unit()).sourced(quality, source);
    m.set_slot(slot, Some(value.note(note)))
        .expect("the usual unit of the slot");
}

fn grows(m: &mut Material) {
    let named = |starts: &[&str]| starts.iter().any(|s| m.name.starts_with(s));
    let austenitic = named(AUSTENITIC);
    let (steel, aluminium) = (named(&["Steel "]), named(&["Aluminium "]));
    let titanium = named(&["Titanium "]);
    if steel || austenitic {
        let yields = m.yield_strength_at(ROOM_TEMPERATURE);
        if yields.is_ok_and(|y| y <= STRONGEST) {
            let first = THRESHOLD[usize::from(austenitic)];
            law(m, FACTOR, [first, THRESHOLD[1]], Quality::Typical, GROWS);
        }
        return;
    }
    if !aluminium && !titanium {
        return;
    }
    let Ok((young, _)) = m.isotropic_at(ROOM_TEMPERATURE) else {
        return;
    };
    let ratio = young / STEEL;
    let least = match aluminium {
        true => LEAST_OF_ALUMINIUM,
        false => ratio * THRESHOLD[1],
    };
    let threshold = [ratio * THRESHOLD[0], least];
    let factor = FACTOR / ratio.powi(3);
    law(m, factor, threshold, Quality::Estimated, CARRIED);
}

fn law(m: &mut Material, factor: f64, threshold: [f64; 2], quality: Quality, note: &str) {
    for (slot, v) in [
        (Slot::CrackGrowthFactor, factor),
        (Slot::CrackGrowthExponent, EXPONENT),
        (Slot::CrackThreshold, threshold[0]),
        (Slot::CrackLeastThreshold, threshold[1]),
    ] {
        put(m, slot, v, quality, RULES, note);
    }
}
