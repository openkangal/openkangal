// SPDX-License-Identifier: AGPL-3.0-or-later
//! A column that buckles.

use crate::section::{section, HEIGHT, INNER, OUTER, SHAPE, WIDTH};
use crate::{choice, doubts, output, value, Against, Formula, Given, Proposed, Unit, YOUNG};
use std::f64::consts::PI;

/// The length that buckles, of the whole length, by the ends.
const ENDS: [f64; 4] = [2.0, 1.0, 0.699, 0.5];

fn buckling(g: &Given) -> Vec<f64> {
    let s = section(g);
    let ends = ENDS.get(g.choice("ends")).copied().unwrap_or(f64::NAN);
    let length = ends * g.get("length");
    let load = PI * PI * g.get("young") * s.inertia / (length * length);
    let slender = length / (s.inertia / s.area).sqrt();
    vec![load, load / s.area, slender, load / g.get("force")]
}

pub(crate) const FORMULAS: &[Formula] = &[Formula {
    id: "column",
    name: "Column, buckling",
    written: "F = pi^2 E I / (k L)^2;  k = 2 one end free, 1 hinged, 0.7 held and hinged, 0.5 held at both ends",
    source: "Gere and Goodno, Mechanics of Materials, chapter 11 (after Euler)",
    assumes: &[
        "The column is straight and the force acts along its middle",
        "It buckles in the direction of its height, so the height is the smaller side",
        "The material does not yield before it buckles",
    ],
    inputs: &[
        choice(
            "ends",
            "Ends",
            &[
                "Held and free",
                "Hinged at both",
                "Held and hinged",
                "Held at both",
            ],
        ),
        value("force", "Force", Unit::Force, 1000.0, Proposed::Force),
        value("length", "Length", Unit::Length, 500.0, Proposed::Longest),
        SHAPE,
        WIDTH,
        HEIGHT,
        OUTER,
        INNER,
        YOUNG,
        value("yield", "Yield strength", Unit::Stress, 235.0, Proposed::Yield),
    ],
    outputs: &[
        output("Force at which it buckles", Unit::Force, Against::Nothing),
        output("Stress at that force", Unit::Stress, Against::Nothing),
        output("Slenderness", Unit::Number, Against::Nothing),
        output("Safety against buckling", Unit::Number, Against::Nothing),
    ],
    usual_difference: 5.0,
    compute: buckling,
    broken: |g| {
        doubts(&[(
            buckling(g)[1] > g.get("yield") / 2.0,
            "The column is stocky: it yields before it buckles like this, so the true load is lower",
        )])
    },
}];
