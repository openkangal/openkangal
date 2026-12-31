// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat plates under an even pressure: round ones, and rectangles.

use crate::{
    choice, doubts, output, value, Against, Formula, Given, Input, Output, Proposed, Unit,
};
use crate::{POISSON, YOUNG};
use std::f64::consts::PI;

const PRESSURE: Input = value(
    "pressure",
    "Pressure",
    Unit::Stress,
    0.1,
    Proposed::Pressure,
);
const THICKNESS: Input = value(
    "thickness",
    "Thickness",
    Unit::Length,
    5.0,
    Proposed::Shortest,
);
const EDGE: Input = choice("edge", "Edge", &["Held", "Only supported"]);
const OUTPUTS: &[Output] = &[
    output(
        "Largest bending stress",
        Unit::Stress,
        Against::FirstPrincipal,
    ),
    output("Largest deflection", Unit::Length, Against::Displacement),
];
const ASSUMES: &[&str] = &[
    "The plate is thin and bends by less than half its thickness",
    "The edge gives way nowhere",
];

/// Long side over short side of a held rectangle, and of `p b^2 / t^2` the
/// stress in the middle of the long side, of `p b^4 / (E t^3)` the deflection.
const HELD: [[f64; 3]; 7] = [
    [1.0, 0.3078, 0.0138],
    [1.2, 0.3834, 0.0188],
    [1.4, 0.4356, 0.0226],
    [1.6, 0.4680, 0.0251],
    [1.8, 0.4872, 0.0267],
    [2.0, 0.4974, 0.0277],
    // As good as endless.
    [5.0, 0.5000, 0.0284],
];

fn rigidity(g: &Given) -> f64 {
    let nu = g.get("poisson");
    g.get("young") * g.get("thickness").powi(3) / (12.0 * (1.0 - nu * nu))
}

fn round(g: &Given) -> Vec<f64> {
    let (p, r, nu) = (g.get("pressure"), g.get("diameter") / 2.0, g.get("poisson"));
    let bending = p * (r / g.get("thickness")).powi(2);
    let way = p * r.powi(4) / (64.0 * rigidity(g));
    match g.choice("edge") {
        0 => vec![0.75 * bending, way],
        _ => vec![
            3.0 * (3.0 + nu) / 8.0 * bending,
            (5.0 + nu) / (1.0 + nu) * way,
        ],
    }
}

/// The sides, the longer one first.
fn sides(g: &Given) -> [f64; 2] {
    let (a, b) = (g.get("length"), g.get("width"));
    [a.max(b), a.min(b)]
}

fn rectangle(g: &Given) -> Vec<f64> {
    let [a, b] = sides(g);
    let (p, t) = (g.get("pressure"), g.get("thickness"));
    if g.choice("edge") == 0 {
        let ratio = (a / b).min(HELD[HELD.len() - 1][0]);
        let after = HELD.iter().position(|h| h[0] >= ratio).unwrap_or(0).max(1);
        let (lo, hi) = (HELD[after - 1], HELD[after]);
        let part = (ratio - lo[0]) / (hi[0] - lo[0]);
        let at = |i: usize| lo[i] + (hi[i] - lo[i]) * part;
        return vec![
            at(1) * p * (b / t).powi(2),
            at(2) * p * b.powi(4) / (g.get("young") * t.powi(3)),
        ];
    }
    // The double series of Navier in the middle of the plate; the stress is
    // the one across the shorter side.
    let nu = g.get("poisson");
    let (mut moment, mut way) = (0.0, 0.0);
    for m in (1..200).step_by(2) {
        for n in (1..200).step_by(2) {
            let sign = if (m + n) / 2 % 2 == 1 { 1.0 } else { -1.0 };
            let (m, n) = (f64::from(m), f64::from(n));
            let (x, y) = ((m / a).powi(2), (n / b).powi(2));
            let term = sign * 16.0 * p / (PI.powi(2) * m * n);
            way += term / (PI.powi(4) * (x + y).powi(2));
            moment += term * (y + nu * x) / (PI.powi(2) * (x + y).powi(2));
        }
    }
    vec![6.0 * moment / (t * t), way / rigidity(g)]
}

fn thick(g: &Given, across: f64, way: f64) -> Vec<&'static str> {
    let t = g.get("thickness");
    doubts(&[
        (
            t > across / 10.0,
            "The plate is thicker than a tenth of its width: shear bends it further",
        ),
        (
            way > t / 2.0,
            "It bends by more than half its thickness: it is stiffer than this in truth",
        ),
    ])
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "round_plate",
        name: "Round plate under pressure",
        written: "held: stress = 3/4 p r^2 / t^2, deflection = p r^4 / (64 D);  supported: stress = 3 (3 + nu) / 8 p r^2 / t^2, deflection = (5 + nu) / (1 + nu) p r^4 / (64 D);  D = E t^3 / (12 (1 - nu^2))",
        source: "Timoshenko and Woinowsky-Krieger, Theory of Plates and Shells, chapter 3",
        assumes: ASSUMES,
        inputs: &[
            EDGE,
            PRESSURE,
            value("diameter", "Diameter", Unit::Length, 100.0, Proposed::Outside),
            THICKNESS,
            YOUNG,
            POISSON,
        ],
        outputs: OUTPUTS,
        usual_difference: 5.0,
        compute: round,
        broken: |g| thick(g, g.get("diameter"), round(g)[1]),
    },
    Formula {
        id: "rectangular_plate",
        name: "Rectangular plate under pressure",
        written: "held: stress = k1 p b^2 / t^2, deflection = k2 p b^4 / (E t^3), k1 and k2 by a / b;  supported: the double sine series of Navier",
        source: "Young and Budynas, Roark's Formulas for Stress and Strain, table of flat plates with straight edges; Timoshenko and Woinowsky-Krieger, Theory of Plates and Shells, chapter 5",
        assumes: ASSUMES,
        inputs: &[
            EDGE,
            PRESSURE,
            value("length", "Length", Unit::Length, 200.0, Proposed::Longest),
            value("width", "Width", Unit::Length, 100.0, Proposed::Middle),
            THICKNESS,
            YOUNG,
            POISSON,
        ],
        outputs: OUTPUTS,
        usual_difference: 5.0,
        compute: rectangle,
        broken: |g| {
            let mut out = thick(g, sides(g)[1], rectangle(g)[1]);
            if g.choice("edge") == 0 && (g.get("poisson") - 0.3).abs() > 0.05 {
                out.push("The numbers of the held plate are for a Poisson's ratio of 0.3");
            }
            out
        },
    },
];
