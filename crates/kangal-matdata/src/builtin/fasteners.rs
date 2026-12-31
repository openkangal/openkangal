// SPDX-License-Identifier: AGPL-3.0-or-later
//! Property classes of screws and nuts, for the standard parts
//! (docs/design/material-data.md).

use super::grade::{grade, Grade};
use crate::material::{Family, Material};
use crate::slot::Slot;

const SCREWS: &str = "Fastenal, table of property classes after ISO 898-1";
/// The class itself says both strengths.
const DESIGNATION: &str = "Designation of ISO 898-1: a hundredth of the tensile strength, and ten times the ratio of both; equation";
const NUTS: &str = "Fastenal, table of property classes of nuts after ISO 898-2";
const STAINLESS: &str = "Published tables of property classes after ISO 3506-1";

/// Class, yield and tensile strength, stress of the proof load (MPa) and
/// Rockwell C hardness; zero: not given.
const CLASSES: [(&str, [f64; 2], f64, f64); 9] = [
    ("4.6", [240.0, 400.0], 225.0, 0.0),
    ("4.8", [320.0, 400.0], 0.0, 0.0),
    ("5.6", [300.0, 500.0], 280.0, 0.0),
    ("5.8", [400.0, 500.0], 380.0, 0.0),
    ("6.8", [480.0, 600.0], 440.0, 0.0),
    ("8.8", [640.0, 800.0], 580.0, 22.0),
    ("9.8", [720.0, 900.0], 0.0, 0.0),
    ("10.9", [940.0, 1040.0], 830.0, 32.0),
    ("12.9", [1100.0, 1220.0], 970.0, 39.0),
];

/// Class and stress of the proof load, MPa.
const NUT_CLASSES: [(&str, f64); 3] = [("8", 800.0), ("10", 1000.0), ("12", 1200.0)];

/// Class, yield and tensile strength, MPa.
const STAINLESS_CLASSES: [(&str, [f64; 2]); 6] = [
    ("A2-50", [210.0, 500.0]),
    ("A2-70", [450.0, 700.0]),
    ("A2-80", [600.0, 800.0]),
    ("A4-50", [210.0, 500.0]),
    ("A4-70", [450.0, 700.0]),
    ("A4-80", [600.0, 800.0]),
];

pub(super) fn materials() -> Vec<Material> {
    let screws = CLASSES.iter().map(screw);
    let nuts = NUT_CLASSES.iter().map(nut);
    screws
        .chain(nuts)
        .chain(STAINLESS_CLASSES.iter().map(stainless))
        .collect()
}

/// What the steels of all these classes have in common.
fn steel(name: &str, color: [u8; 3]) -> Grade {
    grade(Family::Metal, "Screws and nuts", name, color)
        .density(7850.0)
        .young(210_000.0)
        .poisson(0.3)
        .expansion(12.0)
        .conductivity(45.0)
        .heat_capacity(460.0)
}

fn screw(&(class, [yields, tensile], proof, rockwell): &(&str, [f64; 2], f64, f64)) -> Material {
    let read = ["4.6", "8.8", "10.9", "12.9"].contains(&class);
    let mut g = steel(&format!("Screw steel {class}"), [132, 136, 144])
        .about(&format!(
            "Property class {class} of screws and bolts; smallest values, which hold for the screw{}",
            match proof > 0.0 {
                true => format!(". Stress of the proof load {proof} MPa"),
                false => String::new(),
            }
        ))
        .from(if read { SCREWS } else { DESIGNATION })
        .least(yields, tensile, match class {
            "8.8" => "diameter up to 16 mm; above it 660 and 830",
            // What `kangal_standard::strength` has: the least of the standard.
            "4.8" => "the nominal strengths of the class, as EN 1993-1-8 takes them; ISO 898-1 guarantees 340 and 420",
            "5.8" => "the nominal strengths of the class, as EN 1993-1-8 takes them; ISO 898-1 guarantees 420 and 520",
            _ => "",
        });
    if rockwell > 0.0 {
        g = g
            .put(Slot::HardnessRockwellC, rockwell)
            .note("Smallest value");
    }
    g.done()
}

fn nut(&(class, proof): &(&str, f64)) -> Material {
    steel(&format!("Nut steel {class}"), [138, 142, 150])
        .about(&format!(
            "Property class {class} of nuts; goes with screws up to the class of the same number. Under the proof load a nut bears {proof} MPa in the section of the screw; it has no yield or tensile strength of its own"
        ))
        .from(NUTS)
        .put(Slot::HardnessRockwellC, if class == "8" { 30.0 } else { 36.0 })
        .note("Highest value")
        .done()
}

fn stainless(&(class, [yields, tensile]): &(&str, [f64; 2])) -> Material {
    let (like, density) = match class.starts_with("A2") {
        true => ("304", 7900.0),
        false => ("316", 8000.0),
    };
    grade(
        Family::Metal,
        "Screws and nuts",
        &format!("Stainless screw steel {class}"),
        [196, 200, 205],
    )
    .about(&format!(
        "Property class {class} of stainless screws, a steel like {like}; smallest values"
    ))
    .density(density)
    .young(200_000.0)
    .poisson(0.3)
    .expansion(16.0)
    .conductivity(15.0)
    .heat_capacity(500.0)
    .from(STAINLESS)
    .least(yields, tensile, "")
    .done()
}
