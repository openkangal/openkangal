// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bar that is pulled and a beam that is bent, by its supports, and the
//! first bending frequency of a beam.

use crate::section::{section, HEIGHT, INNER, OUTER, SHAPE, WIDTH};
use crate::{choice, doubts, output, value, Against, Formula, Given, Input, Proposed, Unit};
use crate::{DENSITY, POISSON, TONNES, YOUNG};
use std::f64::consts::PI;

const FORCE: Input = value("force", "Force", Unit::Force, 1000.0, Proposed::Force);
const LENGTH: Input = value("length", "Length", Unit::Length, 100.0, Proposed::Longest);

/// The supports and loads of a beam: of `F L` the largest moment, of
/// `F L^3 / E I` the largest deflection, of `F L / G A` what shear adds.
const BEAMS: [[f64; 3]; 6] = [
    [1.0, 1.0 / 3.0, 1.0],
    [1.0 / 2.0, 1.0 / 8.0, 1.0 / 2.0],
    [1.0 / 4.0, 1.0 / 48.0, 1.0 / 4.0],
    [1.0 / 8.0, 5.0 / 384.0, 1.0 / 8.0],
    [1.0 / 8.0, 1.0 / 192.0, 1.0 / 4.0],
    [1.0 / 12.0, 1.0 / 384.0, 1.0 / 8.0],
];

/// The square of the root of the frequency equation, by the supports.
const FREQUENCIES: [f64; 4] = [3.516_015, PI * PI, 22.373_285, 22.373_285];

fn bar(g: &Given) -> Vec<f64> {
    let (force, area) = (g.get("force"), g.get("area"));
    let stress = force / area;
    vec![stress, stress * g.get("length") / g.get("young")]
}

fn bent(g: &Given) -> Vec<f64> {
    let s = section(g);
    let (force, length, young) = (g.get("force"), g.get("length"), g.get("young"));
    let Some([moment, deflection, shear]) = BEAMS.get(g.choice("supports")) else {
        return Vec::new();
    };
    let rigidity = young / (2.0 * (1.0 + g.get("poisson")));
    let by_shear = shear * force * length / (rigidity * s.area * s.shear);
    let by_moment = deflection * force * length.powi(3) / (young * s.inertia);
    vec![
        moment * force * length * s.edge / s.inertia,
        by_moment + by_shear,
    ]
}

fn frequency(g: &Given) -> Vec<f64> {
    let s = section(g);
    let root = FREQUENCIES.get(g.choice("supports"));
    let per_length = g.get("density") * TONNES * s.area;
    let stiff = (g.get("young") * s.inertia / per_length).sqrt();
    let length = g.get("length");
    vec![root.copied().unwrap_or(f64::NAN) / (2.0 * PI * length * length) * stiff]
}

fn stocky(g: &Given) -> Vec<&'static str> {
    doubts(&[(
        g.get("length") < 10.0 * section(g).size,
        "The beam is shorter than ten times its height: it is no slender beam any more",
    )])
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "bar",
        name: "Bar in tension",
        written: "stress = F / A;  elongation = F L / (E A)",
        source: "Gere and Goodno, Mechanics of Materials, chapters 1 and 2",
        assumes: &[
            "The section is the same along the bar",
            "The force acts along the middle of the bar",
        ],
        inputs: &[
            FORCE,
            value("area", "Area of the section", Unit::Area, 100.0, Proposed::Usual),
            LENGTH,
            YOUNG,
        ],
        outputs: &[
            output("Stress", Unit::Stress, Against::VonMises),
            output("Elongation", Unit::Length, Against::Displacement),
        ],
        usual_difference: 3.0,
        compute: bar,
        broken: |_| Vec::new(),
    },
    Formula {
        id: "beam",
        name: "Beam in bending",
        written: "stress = M c / I;  deflection = k F L^3 / (E I) + s F L / (G A)",
        source: "Gere and Goodno, Mechanics of Materials, appendix on deflections; Cowper 1966 for the shear",
        assumes: &[
            "The beam is slender and its section is the same along it",
            "The supports give way nowhere",
            "The force is the whole load, also when it is spread evenly",
        ],
        inputs: &[
            choice(
                "supports",
                "Supports and load",
                &[
                    "Held at one end, force at the other",
                    "Held at one end, load spread evenly",
                    "On two supports, force in the middle",
                    "On two supports, load spread evenly",
                    "Held at both ends, force in the middle",
                    "Held at both ends, load spread evenly",
                ],
            ),
            FORCE,
            LENGTH,
            SHAPE,
            WIDTH,
            HEIGHT,
            OUTER,
            INNER,
            YOUNG,
            POISSON,
        ],
        outputs: &[
            output("Largest bending stress", Unit::Stress, Against::VonMises),
            output("Largest deflection", Unit::Length, Against::Displacement),
        ],
        usual_difference: 5.0,
        compute: bent,
        broken: stocky,
    },
    Formula {
        id: "beam_frequency",
        name: "First frequency of a beam",
        written: "f = k / (2 pi L^2) sqrt(E I / (rho A));  k = 3.516 held at one end, 9.870 on two supports, 22.37 held at both ends or free",
        source: "Blevins, Formulas for Natural Frequency and Mode Shape, table of single-span beams",
        assumes: &[
            "The beam is slender and carries no other mass",
            "It swings in the direction of its height, so the height is the smaller side",
        ],
        inputs: &[
            choice(
                "supports",
                "Supports",
                &[
                    "Held at one end",
                    "On two supports",
                    "Held at both ends",
                    "Free",
                ],
            ),
            LENGTH,
            SHAPE,
            WIDTH,
            HEIGHT,
            OUTER,
            INNER,
            YOUNG,
            DENSITY,
        ],
        outputs: &[output(
            "First frequency",
            Unit::Frequency,
            Against::FirstFrequency,
        )],
        usual_difference: 3.0,
        compute: frequency,
        broken: stocky,
    },
];
