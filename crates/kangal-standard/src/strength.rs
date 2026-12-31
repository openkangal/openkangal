// SPDX-License-Identifier: AGPL-3.0-or-later
//! The strength of screws by property class (the least values of ISO 898-1
//! and, for stainless steel, ISO 3506-1), and which nut goes with it.
//! Compared with published tables after these standards, two or more for
//! each class; not with the standards themselves. The screw steels 4.8 and 5.8
//! of `kangal-matdata` have the nominal strengths of the class, which are lower.

use crate::material::{Material, STAINLESS, STEEL};

/// The least strengths of a class, MPa.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PropertyClass {
    pub name: &'static str,
    pub tensile: f64,
    /// Yield, or the stress at 0.2 % lasting strain.
    pub yielding: f64,
    /// The stress a test pulls it with, without a lasting change; none is
    /// given for stainless steel.
    pub proof: Option<f64>,
    /// What makes the strengths uncertain for this size, in words; empty:
    /// nothing.
    pub doubt: &'static str,
}

const fn steel(name: &'static str, tensile: f64, yielding: f64, proof: f64) -> PropertyClass {
    PropertyClass {
        name,
        tensile,
        yielding,
        proof: Some(proof),
        doubt: "",
    }
}

const fn stainless(name: &'static str, tensile: f64, yielding: f64) -> PropertyClass {
    PropertyClass {
        name,
        tensile,
        yielding,
        proof: None,
        doubt: "",
    }
}

const CLASSES: &[PropertyClass] = &[
    steel("4.6", 400.0, 240.0, 225.0),
    steel("4.8", 420.0, 340.0, 310.0),
    steel("5.6", 500.0, 300.0, 280.0),
    steel("5.8", 520.0, 420.0, 380.0),
    steel("8.8", 800.0, 640.0, 580.0),
    steel("10.9", 1040.0, 940.0, 830.0),
    steel("12.9", 1220.0, 1100.0, 970.0),
    stainless("A2-70", 700.0, 450.0),
    stainless("A4-80", 800.0, 600.0),
];

/// 8.8 above 16 mm.
const THICK_8_8: PropertyClass = steel("8.8", 830.0, 660.0, 600.0);

/// Both standards end at this thread, mm.
const LARGEST: f64 = 39.0;
/// ISO 3506-1 left the strength of the cold worked classes 70 and 80 above
/// this thread to an agreement until its edition of 2020, mm.
const LARGEST_COLD_WORKED: f64 = 24.0;

/// The class by name for a thread of `diameter` mm.
pub fn class(name: &str, diameter: f64) -> Option<PropertyClass> {
    let mut found = match name {
        "8.8" if diameter > 16.0 => THICK_8_8,
        _ => *CLASSES.iter().find(|c| c.name == name)?,
    };
    if diameter > LARGEST {
        found.doubt = "standard ends at M39";
    } else if found.proof.is_none() && diameter > LARGEST_COLD_WORKED {
        found.doubt = "above M24: ask the supplier";
    }
    Some(found)
}

impl PropertyClass {
    pub fn material(&self) -> Material {
        if self.name.starts_with('A') {
            STAINLESS
        } else {
            STEEL
        }
    }

    /// The class of the nut that holds what the screw does: the first
    /// number of the screw's class, for stainless steel the same class.
    pub fn nut(&self) -> &'static str {
        match self.name {
            "10.9" => "10",
            "12.9" => "12",
            "A2-70" => "A2-70",
            "A4-80" => "A4-80",
            _ => "8",
        }
    }
}

/// The material of a nut or washer by the class it is ordered in.
pub fn material(class: Option<&str>) -> Material {
    if class.is_some_and(|c| c.starts_with('A')) {
        STAINLESS
    } else {
        STEEL
    }
}
