// SPDX-License-Identifier: AGPL-3.0-or-later
//! A ball pressed on a flat face, after Hertz.

use crate::{doubts, output, value, Against, Formula, Given, Proposed, Unit, POISSON, YOUNG};
use std::f64::consts::PI;

fn ball(g: &Given) -> Vec<f64> {
    let (force, r) = (g.get("force"), g.get("diameter") / 2.0);
    let give = |young: &str, poisson: &str| (1.0 - g.get(poisson).powi(2)) / g.get(young);
    let stiff = 1.0 / (give("young", "poisson") + give("ball_young", "ball_poisson"));
    let radius = (3.0 * force * r / (4.0 * stiff)).cbrt();
    let pressure = 3.0 * force / (2.0 * PI * radius * radius);
    vec![radius, pressure, 0.31 * pressure, radius * radius / r]
}

pub(crate) const FORMULAS: &[Formula] = &[Formula {
    id: "ball",
    name: "Ball on a flat face",
    written: "a = (3 F R / (4 E'))^(1/3);  p0 = 3 F / (2 pi a^2);  way = a^2 / R;  1 / E' = (1 - n1^2) / E1 + (1 - n2^2) / E2",
    source: "Johnson, Contact Mechanics, chapter 4 (after Hertz)",
    assumes: &[
        "The spot is small beside the ball, and there is no friction",
        "Both stay elastic",
    ],
    inputs: &[
        value("force", "Force", Unit::Force, 100.0, Proposed::Force),
        value("diameter", "Diameter of the ball", Unit::Length, 10.0, Proposed::Outside),
        YOUNG,
        POISSON,
        value("ball_young", "Young's modulus of the ball", Unit::Stress, 210_000.0, Proposed::Young),
        value("ball_poisson", "Poisson's ratio of the ball", Unit::Number, 0.3, Proposed::Poisson),
    ],
    outputs: &[
        output("Radius of the spot", Unit::Length, Against::Nothing),
        output("Largest pressure", Unit::Stress, Against::Nothing),
        output("Largest shear stress, under the face", Unit::Stress, Against::Shear),
        output("They come closer by", Unit::Length, Against::Displacement),
    ],
    usual_difference: 10.0,
    compute: ball,
    broken: |g| {
        doubts(&[(
            ball(g)[0] > 0.1 * g.get("diameter") / 2.0,
            "The spot is larger than a tenth of the ball's radius: the formula is for small ones",
        )])
    },
}];
