// SPDX-License-Identifier: AGPL-3.0-or-later
//! One mass on a spring.

use crate::{output, value, Against, Formula, Given, Proposed, Unit};
use std::f64::consts::PI;

fn swinging(g: &Given) -> Vec<f64> {
    // N/mm is 1000 N/m.
    let own = (1000.0 * g.get("stiffness") / g.get("mass")).sqrt();
    vec![own / (2.0 * PI)]
}

pub(crate) const FORMULAS: &[Formula] = &[Formula {
    id: "one_mass",
    name: "One mass on a spring",
    written: "f = sqrt(k / m) / (2 pi)",
    source: "Rao, Mechanical Vibrations, chapter 2",
    assumes: &[
        "The mass is stiff and the spring has no mass",
        "It moves in one direction only",
    ],
    inputs: &[
        value(
            "stiffness",
            "Stiffness",
            Unit::Stiffness,
            1000.0,
            Proposed::Usual,
        ),
        value("mass", "Mass", Unit::Mass, 1.0, Proposed::Mass),
    ],
    outputs: &[output(
        "First frequency",
        Unit::Frequency,
        Against::FirstFrequency,
    )],
    usual_difference: 5.0,
    compute: swinging,
    broken: |_| Vec::new(),
}];
