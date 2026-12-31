// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pieces that break off a turning body and hit the ring around it: the
//! energy of the piece against the thickness of the ring.
//!
//! The metal ring gives way as a sheet does in `punch.rs`, by shearing the
//! outline of the piece out; the number of its material comes from rings. The
//! fabric ring has nothing but tests behind it.

use crate::{choice, doubts, output, value, Against, Formula, Given, Proposed, Unit};
use std::f64::consts::PI;

/// The shear strength of the metals at high speed, MPa: 145 000 psi.
const TESTED: [f64; 1] = [999.7];
/// The fabric: inches for the root of a foot-pound, from rings at full size
/// and, below, from sheets shot at.
const FABRIC: [f64; 2] = [0.00141, 0.00341];
/// J in a foot-pound, and mm in an inch.
const FOOT_POUND: f64 = 1.355_818;
const INCH: f64 = 25.4;
/// N mm in a J.
const MILLI: f64 = 1e3;

/// The energy of the motion of a piece, J, by its mass, the distance of its
/// middle from the axis and the turns a minute. What it turns about itself
/// with goes past the ring.
fn energy(g: &Given) -> f64 {
    let speed = g.get("turns") * PI / 30.0 * g.get("arm") / MILLI;
    0.5 * g.get("mass") * speed * speed
}

fn metal(g: &Given) -> Vec<f64> {
    let own = g.get("shear");
    let shear = TESTED.get(g.choice("material")).copied().unwrap_or(own);
    let square = g.get("angle").sin();
    if square <= 0.0 {
        return Vec::new();
    }
    let energy = energy(g);
    // N for each mm of thickness to shear it out all round.
    let around = shear * g.get("around");
    let needed = square * (energy * MILLI / around).sqrt();
    let thick = g.get("thick");
    let takes = around * (thick / square).powi(2) / MILLI;
    vec![energy, needed, takes]
}

fn metal_doubts(g: &Given) -> Vec<&'static str> {
    doubts(&[
        (
            g.choice("material") == TESTED.len(),
            "The shear strength from a slow test is only a first guess: metals sheared fast are stronger, and a brittle one gives way sooner",
        ),
        (
            g.get("thick") > 0.2 * g.get("around"),
            "The ring is thick against the piece: it is dented and torn rather than sheared",
        ),
        (
            g.get("angle") > 0.5 * PI,
            "A path to the wall is at most square to it: 90 degrees",
        ),
    ])
}

fn fabric(g: &Given) -> Vec<f64> {
    let energy = energy(g);
    let root = (energy / FOOT_POUND).sqrt() * INCH;
    vec![energy, FABRIC[0] * root, FABRIC[1] * root]
}

fn fabric_doubts(g: &Given) -> Vec<&'static str> {
    // The blades the source works with, 28 to 1850 thousand inch-pounds.
    let known = 3_100.0..=210_000.0;
    doubts(&[(
        !known.contains(&energy(g)),
        "The source covers pieces of about 3 to 210 kJ",
    )])
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "housing",
        name: "Piece of a turning body against a metal ring",
        written: "E = m (w r)^2 / 2;  t = sin(a) sqrt(E / (U L));  L: the outline of the piece as it meets the ring, U: the shear strength of the ring at high speed, a: the angle between its path and the wall",
        source: "Lane, Development of an Advanced Fan Blade Containment System, DOT/FAA/CT-89/20, 1989, section 2.3",
        assumes: &[
            "The piece stays whole and meets the ring with its smallest outline: one that bends or breaks up does less",
            "The ring gives way by shearing a plug out; nothing is said of how far it bulges",
            "There is no margin in it: the source compares it with rings in service only roughly, 0.66 in for some of 0.25 to 0.75 in",
        ],
        inputs: &[
            value("mass", "Mass of the piece", Unit::Mass, 2.0, Proposed::Usual),
            value("arm", "From the axis to the middle of the piece", Unit::Length, 540.0, Proposed::Usual),
            value("turns", "The body turned with", Unit::Speed, 5160.0, Proposed::Speed),
            value("around", "Its outline where it hits, all round", Unit::Length, 302.0, Proposed::Usual),
            value("angle", "Between its path and the wall (90: square)", Unit::Angle, PI / 2.0, Proposed::Usual),
            value("thick", "Thickness of the ring", Unit::Length, 17.0, Proposed::Shortest),
            choice("material", "Ring of", &["Titanium", "Another one, by its shear strength"]),
            value("shear", "Its shear strength", Unit::Stress, 300.0, Proposed::Usual).only("material", &[1]),
        ],
        outputs: &[
            output("Energy of the piece", Unit::Energy, Against::Nothing),
            output("Ring that just holds it", Unit::Length, Against::Nothing),
            output("Energy this ring just holds", Unit::Energy, Against::Nothing),
        ],
        usual_difference: 30.0,
        compute: metal,
        broken: metal_doubts,
    },
    Formula {
        id: "fabric_housing",
        name: "Piece of a turning body against a fabric ring",
        written: "E = m (w r)^2 / 2;  t = K sqrt(E);  t in inches, E in foot-pounds, K = 0.00141 from rings at full size, 0.00341 from sheets shot at",
        source: "Lane, Development of an Advanced Fan Blade Containment System, DOT/FAA/CT-89/20, 1989, section 2.4",
        assumes: &[
            "Dry aramid fabric (Kevlar) wound round, free to stretch: it holds by giving way far, so there must be room around it",
            "The pieces were blades: a compact piece with sharp edges cuts the fabric sooner",
            "It is the least thickness that held in the tests, without a margin",
        ],
        inputs: &[
            value("mass", "Mass of the piece", Unit::Mass, 2.0, Proposed::Usual),
            value("arm", "From the axis to the middle of the piece", Unit::Length, 540.0, Proposed::Usual),
            value("turns", "The body turned with", Unit::Speed, 5160.0, Proposed::Speed),
        ],
        outputs: &[
            output("Energy of the piece", Unit::Energy, Against::Nothing),
            output("Fabric that just holds it, by the rings", Unit::Length, Against::Nothing),
            output("The same by the sheets shot at", Unit::Length, Against::Nothing),
        ],
        usual_difference: 50.0,
        compute: fabric,
        broken: fabric_doubts,
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    const INCH_POUND: f64 = 0.112_984_8;

    /// Values whose piece has `inch_pounds`, by its mass alone.
    fn with_energy(f: &Formula, inch_pounds: f64) -> Vec<f64> {
        let mut values = f.usual();
        let speed = values[2] * PI / 30.0 * values[1] / 1e3;
        values[0] = 2.0 * inch_pounds * INCH_POUND / (speed * speed);
        values
    }

    /// The blade of 750 000 in-lb whose tip is 5.79 by 0.159 in, for which the
    /// report works out a titanium ring of 0.66 in.
    #[test]
    fn the_ring_of_the_report() {
        let f = &FORMULAS[0];
        let mut values = with_energy(f, 7.5e5);
        values[3] = 2.0 * (5.79 + 0.159) * INCH;
        let out = f.solve(&values).unwrap();
        assert!((out[0] / INCH_POUND / 7.5e5 - 1.0).abs() < 1e-9);
        assert!((out[1] / INCH - 0.66).abs() < 0.005, "{}", out[1] / INCH);
        // A ring of that thickness just holds that energy.
        values[5] = out[1];
        let same = f.solve(&values).unwrap();
        assert!((same[2] / out[0] - 1.0).abs() < 1e-9);
        // A flat path needs less, half at 30 degrees.
        values[4] = PI / 6.0;
        let flat = f.solve(&values).unwrap();
        assert!((flat[1] / out[1] - 0.5).abs() < 1e-9);
    }

    /// 10 000 ft-lb: 0.141 in by the rings.
    #[test]
    fn fabric_goes_with_the_root_of_the_energy() {
        let f = &FORMULAS[1];
        let out = f.solve(&with_energy(f, 120_000.0)).unwrap();
        assert!((out[1] / INCH - 0.141).abs() < 1e-4, "{}", out[1] / INCH);
        assert!((out[2] / INCH - 0.341).abs() < 1e-4, "{}", out[2] / INCH);
        assert!(
            f.doubts(&f.usual()).is_empty(),
            "{:?}",
            f.doubts(&f.usual())
        );
        let mut chip = f.usual();
        chip[0] = 0.01;
        assert_eq!(f.doubts(&chip).len(), 1);
    }
}
