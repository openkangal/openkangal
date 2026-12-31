// SPDX-License-Identifier: AGPL-3.0-or-later
//! Friction pairs of the built-in library, given to the materials they were
//! measured on (docs/design/material-data.md, "Sources").

use crate::lists::FrictionPair;
use crate::material::Material;
use crate::unit::Unit;
use crate::value::{Quality, Value};

const SOURCE: &str = "NASA RP-1228 (1990), table IV";
const NOTE: &str =
    "From old tests on clean surfaces; dirt, roughness, speed and coatings change it much";

/// Partner, state, at rest and sliding; below zero: not in the table.
type Pair = (&'static str, &'static str, f64, f64);
const NOT: f64 = -1.0;

const MILD_STEEL: &[Pair] = &[
    ("Steel", "dry", 0.74, 0.57),
    ("Steel", "greased", NOT, 0.09),
    ("Cast iron", "dry", NOT, 0.23),
    ("Cast iron", "greased", 0.183, 0.133),
    ("Bronze", "dry", NOT, 0.34),
    ("Bronze", "greased", NOT, 0.173),
    ("Aluminium", "dry", 0.61, 0.47),
    ("Brass", "dry", 0.51, 0.44),
    ("Copper", "dry", 0.53, 0.36),
    ("PTFE", "dry", 0.04, NOT),
];
const HARD_STEEL: &[Pair] = &[
    ("Hard steel", "dry", 0.78, 0.42),
    ("Hard steel", "greased", 0.11, 0.08),
];
const ALUMINIUM: &[Pair] = &[
    ("Steel", "dry", 0.61, 0.47),
    ("Aluminium", "dry", 1.05, 1.4),
];
const BRASS: &[Pair] = &[
    ("Steel", "dry", 0.51, 0.44),
    ("Cast iron", "dry", NOT, 0.30),
];
const COPPER: &[Pair] = &[
    ("Steel", "dry", 0.53, 0.36),
    ("Cast iron", "dry", 1.05, 0.29),
];
const BRONZE: &[Pair] = &[
    ("Steel", "dry", NOT, 0.34),
    ("Steel", "greased", NOT, 0.173),
    ("Cast iron", "dry", NOT, 0.22),
];
const CAST_IRON: &[Pair] = &[
    ("Cast iron", "dry", 1.10, 0.15),
    ("Cast iron", "greased", NOT, 0.07),
    ("Steel", "dry", NOT, 0.23),
    ("Steel", "greased", 0.183, 0.133),
];
const MAGNESIUM: &[Pair] = &[("Steel", "dry", NOT, 0.42), ("Magnesium", "dry", 0.6, NOT)];
const ZINC: &[Pair] = &[("Cast iron", "dry", 0.85, 0.21)];
const PTFE: &[Pair] = &[("Steel", "dry", 0.04, NOT), ("PTFE", "dry", 0.04, NOT)];
const OAK: &[Pair] = &[
    ("Oak", "dry, along the grain", 0.62, 0.48),
    ("Oak", "dry, across the grain", 0.54, 0.32),
    ("Cast iron", "dry", NOT, 0.49),
];
const GLASS: &[Pair] = &[("Glass", "dry", 0.94, 0.40)];

/// Starts of names, and the pairs of the materials that have them. The first
/// that fits counts.
const GIVEN: &[(&str, &[Pair])] = &[
    ("Steel 100Cr6", HARD_STEEL),
    ("Tool steel X", HARD_STEEL),
    ("Steel S", MILD_STEEL),
    ("Steel C", MILD_STEEL),
    ("Steel DC", MILD_STEEL),
    ("Steel 11SMn30", MILD_STEEL),
    ("Aluminium nitride", &[]),
    ("Aluminium ", ALUMINIUM),
    ("Brass", BRASS),
    ("Copper", COPPER),
    ("Bronze", BRONZE),
    ("Cast iron", CAST_IRON),
    ("Magnesium", MAGNESIUM),
    ("Zinc", ZINC),
    ("PTFE", PTFE),
    ("Oak", OAK),
    ("Red oak", OAK),
];

/// The pairs for a material of this name.
fn pairs(name: &str) -> &'static [Pair] {
    match name {
        "Steel" => return MILD_STEEL,
        "Glass" => return GLASS,
        _ => {}
    }
    let found = GIVEN.iter().find(|(start, _)| name.starts_with(start));
    found.map_or(&[], |f| f.1)
}

/// Gives every material the pairs that are known of it.
pub(super) fn give(materials: &mut [Material]) {
    let value = |v: f64| {
        (v >= 0.0).then(|| {
            Value::constant(v, Unit::One)
                .sourced(Quality::Typical, SOURCE)
                .note(NOTE)
        })
    };
    for m in materials {
        let pairs = pairs(&m.name).iter();
        m.friction.extend(pairs.map(|p| FrictionPair {
            partner: p.0.into(),
            state: p.1.into(),
            sticking: value(p.2),
            sliding: value(p.3),
        }));
    }
}
