// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pieces that fly against a sheet: at which speed they go through, and how
//! fast they are behind it.
//!
//! The formula shears a plug of the outline of the piece out of the sheet.
//! It was fitted to blunt pieces of metal and flat sheets, so the material
//! has a number of its own for it, measured by such tests.

use crate::{choice, doubts, output, value, Against, Formula, Given, Proposed, Unit};

/// The shear number of the materials of the tests, MPa, in the order of the
/// choice.
const TESTED: [f64; 5] = [276.0, 900.0, 1200.0, 1300.0, 251.0];
/// Degrees from a square hit up to which something of the way goes across.
const FLAT: f64 = 89.0;
/// kg/m³ times mm³ in kg.
const KILOGRAM: f64 = 1e-9;
/// mm/s in a m/s, and N mm in a J.
const MILLI: f64 = 1e3;

fn shear(g: &Given) -> f64 {
    let own = g.get("shear");
    TESTED.get(g.choice("material")).copied().unwrap_or(own)
}

fn punch(g: &Given) -> Vec<f64> {
    let slant = g.get("angle");
    if slant >= FLAT.to_radians() {
        return Vec::new();
    }
    let (mass, thick) = (g.get("mass"), g.get("thick"));
    // J: MPa mm³ are N mm.
    let square = g.get("around") * shear(g) * thick * thick / MILLI;
    let limit = (2.0 * square / mass).sqrt() / slant.cos();
    let speed = g.get("flies") / MILLI;
    let plug = g.get("density") * KILOGRAM * g.get("area") * thick / slant.cos();
    let left = (speed * speed - limit * limit).max(0.0).sqrt() / (1.0 + plug / mass);
    // The sheet that just holds it: the limit goes with its thickness.
    let needed = thick * speed / limit;
    vec![limit * MILLI, left * MILLI, needed]
}

fn broken(g: &Given) -> Vec<&'static str> {
    let thick = g.get("thick");
    let mass = g.get("mass");
    let speed = g.get("flies") / MILLI;
    doubts(&[
        (
            !(1.6..=9.5).contains(&thick),
            "The tests had sheets of 1.6 to 9.5 mm",
        ),
        (
            !(0.6..=0.85).contains(&mass),
            "The tests had pieces of about 0.65 to 0.8 kg: a much heavier or lighter one may go through more easily or less",
        ),
        (
            !(45.0..=265.0).contains(&speed),
            "The tests had speeds of about 45 to 265 m/s",
        ),
        (
            g.choice("material") == TESTED.len(),
            "The shear strength of a material is only a first guess of its number: without tests take a good margin",
        ),
    ])
}

pub(crate) const FORMULAS: &[Formula] = &[Formula {
    id: "punch",
    name: "Piece that flies against a sheet",
    written: "goes through above v = sqrt(2 L C t^2 / (m cos^2 a));  behind it: sqrt(v0^2 - v^2) / (1 + rho A t / (m cos a));  L: the outline of the piece, A: its area, both as seen along its way, C: the shear number of the sheet",
    source: "Lundin and Mueller, Advanced Aircraft Materials, Engine Debris Penetration Testing, DOT/FAA/AR-03/37, 2005",
    assumes: &[
        "The piece is blunt, stiff and stays whole: one that bends or breaks up does less than this",
        "The sheet is flat and held far from where it is hit: a ring or a stretched skin gives way differently",
        "The speed is that at which half of the pieces go through, not one that is safe",
    ],
    inputs: &[
        value("mass", "Mass of the piece", Unit::Mass, 0.77, Proposed::Usual),
        value("flies", "Its speed", Unit::Velocity, 170_000.0, Proposed::Usual),
        value("around", "Its outline along its way, all round", Unit::Length, 770.0, Proposed::Usual),
        value("area", "Its area along its way", Unit::Area, 37_200.0, Proposed::Usual),
        value("angle", "Angle from a square hit", Unit::Angle, 0.0, Proposed::Usual).or_zero(),
        value("thick", "Thickness of the sheet", Unit::Length, 6.35, Proposed::Shortest),
        value("density", "Density of the sheet", Unit::Density, 2780.0, Proposed::Density),
        choice(
            "material",
            "Sheet of",
            &[
                "Aluminium 2024-T351",
                "Titanium Ti-6Al-4V",
                "Inconel 625 LCF",
                "Stainless steel 321, annealed",
                "Fibre composite, in general",
                "Another one, by its shear strength",
            ],
        ),
        value("shear", "Its shear strength", Unit::Stress, 300.0, Proposed::Usual).only("material", &[5]),
    ],
    outputs: &[
        output("Goes through above", Unit::Velocity, Against::Nothing),
        output("Its speed behind the sheet", Unit::Velocity, Against::Nothing),
        output("Sheet that just holds it", Unit::Length, Against::Nothing),
    ],
    usual_difference: 10.0,
    compute: punch,
    broken,
}];

#[cfg(test)]
mod tests {
    use super::*;

    const INCH: f64 = 25.4;
    /// ft/s in mm/s.
    const FOOT: f64 = 304.8;

    /// Mass (kg), outline (in), area (in²), thickness (in) and speed (ft/s).
    fn shot(piece: [f64; 5]) -> Vec<f64> {
        let [mass, around, area, thick, speed] = piece;
        let f = &FORMULAS[0];
        let mut values = f.usual();
        values[..6].copy_from_slice(&[
            mass,
            speed * FOOT,
            around * INCH,
            area * INCH * INCH,
            0.0,
            thick * INCH,
        ]);
        f.solve(&values).unwrap()
    }

    /// Two shots of the tests in the report, with the values it works out.
    #[test]
    fn the_shots_of_the_report() {
        let out = shot([0.772, 30.4, 57.7, 0.25, 553.0]);
        assert!((out[0] / FOOT - 489.0).abs() < 2.0, "{}", out[0] / FOOT);
        assert!((out[1] / FOOT - 140.0).abs() < 2.0, "{}", out[1] / FOOT);
        // A thicker sheet is hit slower than it needs to go through.
        let held = shot([0.770, 16.1, 30.0, 0.375, 500.0]);
        assert!((held[0] / FOOT - 536.0).abs() < 2.0, "{}", held[0] / FOOT);
        assert_eq!(held[1], 0.0);
        // The one that just holds it is hit at its limit.
        assert!((held[2] / (0.375 * INCH) - 500.0 / (held[0] / FOOT)).abs() < 1e-9);
    }

    #[test]
    fn a_slanted_hit_needs_more_speed_and_an_untested_case_says_so() {
        let f = &FORMULAS[0];
        let mut values = f.usual();
        assert!(f.doubts(&values).is_empty(), "{:?}", f.doubts(&values));
        let square = f.solve(&values).unwrap()[0];
        values[4] = 60f64.to_radians();
        assert!((f.solve(&values).unwrap()[0] / square - 2.0).abs() < 1e-9);
        values[4] = 90f64.to_radians();
        assert!(f.solve(&values).is_none());
        // A chip of a grinding wheel, against a sheet of another material.
        let mut chip = f.usual();
        (chip[0], chip[7]) = (0.05, 5.0);
        assert_eq!(f.doubts(&chip).len(), 2);
        assert_eq!(f.solve(&chip).unwrap().len(), 3);
    }
}
