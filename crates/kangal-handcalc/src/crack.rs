// SPDX-License-Identifier: AGPL-3.0-or-later
//! A crack in a wall. The formulas are those of `kangal_crack`
//! (docs/design/cracks.md, "By formula"); here they stand beside a result.

use crate::{choice, doubts, output, value, Against, Formula, Given, Input, Proposed, Unit};
use kangal_crack::{hand, Crack, Doubt, Shape, Split, Stress, Wall};

/// In the order of [`Shape::ALL`].
const SHAPES: &[&str] = &[
    "Half ellipse at a face",
    "Quarter ellipse at an edge",
    "Ellipse inside the wall",
    "Quarter ellipse at a hole",
    "Half ellipse in a hole",
    "Through the wall",
    "Through the wall, from one side",
    "Through the wall, from a hole",
];
const CURVED: &[usize] = &[0, 1, 2, 3, 4];
const AT_HOLE: &[usize] = &[3, 4, 7];

/// `MPa·√mm` in `MPa·√m`.
const ROOT_OF_METRE: f64 = 31.622_776_601_683_793;

const TOUGHNESS: Input = value(
    "toughness",
    "Fracture toughness",
    Unit::StressIntensity,
    60.0,
    Proposed::Toughness,
);

fn read(g: &Given) -> (Crack, Wall, Stress) {
    let shape = Shape::ALL.get(g.choice("shape")).copied();
    let mut crack = Crack::new(shape.unwrap_or_default(), g.get("depth"), g.get("length"));
    crack.both_sides = g.choice("sides") == 1;
    let wall = Wall {
        thickness: g.get("thickness"),
        width: g.get("width"),
        hole: g.get("diameter") / 2.0,
    };
    let stress = Stress::Split(Split {
        membrane: g.get("pull"),
        bending: g.get("bending"),
    });
    (crack, wall, stress)
}

fn loaded(g: &Given) -> Vec<f64> {
    let (crack, wall, stress) = read(g);
    let Ok(front) = hand::along_front(&crack, &wall, &stress) else {
        return Vec::new();
    };
    let largest = front.iter().map(|p| p[1]).fold(0.0, kangal_field::larger) / ROOT_OF_METRE;
    if !(largest > 0.0) {
        return Vec::new();
    }
    vec![largest, g.get("toughness") / largest]
}

fn outside(g: &Given) -> Vec<&'static str> {
    let (crack, wall, stress) = read(g);
    let has = hand::doubts(&crack, &wall, &stress);
    let is = |d: Doubt| has.contains(&d);
    doubts(&[
        (
            is(Doubt::Slender),
            "Depth over length is outside the range of the formula",
        ),
        (
            is(Doubt::NearlyThrough),
            "The crack takes more than 0.8 of the wall",
        ),
        (
            is(Doubt::Wide),
            "The crack takes more than half of the width",
        ),
        (
            is(Doubt::HoleSize),
            "The formula is for a hole with a radius of 0.5 to 2 times the thickness",
        ),
        (
            is(Doubt::BendingOnSafeSide),
            "Bending counts with its largest stress, on the safe side",
        ),
    ])
}

pub(crate) const FORMULAS: &[Formula] = &[Formula {
    id: "crack",
    name: "Crack in a wall",
    written: "K = F s sqrt(pi a / Q);  safety = toughness / K, with F of the shape and the wall",
    source: "Newman and Raju, NASA TM-85793 (1984); through the wall: Tada, Paris and Irwin, Stress Analysis of Cracks Handbook",
    assumes: &[
        "The crack is square to the stress that opens it",
        "The wall is flat and the stress far from the crack is even along it",
        "The material stays elastic but for a small zone at the front",
    ],
    inputs: &[
        choice("shape", "Shape", SHAPES),
        value("pull", "Stress on average", Unit::Stress, 100.0, Proposed::Usual).or_zero(),
        value("bending", "Bending stress at the face", Unit::Stress, 0.0, Proposed::Usual).or_zero(),
        value("depth", "Depth, or half the height inside", Unit::Length, 2.0, Proposed::Usual)
            .only("shape", CURVED),
        value("length", "Half the length, or the length from a side", Unit::Length, 4.0, Proposed::Usual),
        value("thickness", "Thickness", Unit::Length, 10.0, Proposed::Shortest),
        value("width", "Width", Unit::Length, 100.0, Proposed::Middle),
        value("diameter", "Diameter of the hole", Unit::Length, 10.0, Proposed::Bore)
            .only("shape", AT_HOLE),
        choice("sides", "At the hole", &["One crack", "One on each side"]).only("shape", AT_HOLE),
        TOUGHNESS,
    ],
    outputs: &[
        output(
            "Largest stress intensity",
            Unit::StressIntensity,
            Against::StressIntensity,
        ),
        output("Safety against fracture", Unit::Number, Against::Nothing),
    ],
    usual_difference: 7.0,
    compute: loaded,
    broken: outside,
}];
