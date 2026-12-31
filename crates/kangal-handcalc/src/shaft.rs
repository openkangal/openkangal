// SPDX-License-Identifier: AGPL-3.0-or-later
//! A round shaft in torsion.

use crate::{
    choice, doubts, output, value, Against, Formula, Given, Proposed, Unit, POISSON, YOUNG,
};
use std::f64::consts::PI;

fn twist(g: &Given) -> Vec<f64> {
    let d = g.get("outer");
    let hole = match g.choice("section") {
        0 => 0.0,
        _ => g.get("inner"),
    };
    if hole >= d {
        return Vec::new();
    }
    let polar = PI / 32.0 * (d.powi(4) - hole.powi(4));
    // N m into N mm.
    let moment = 1000.0 * g.get("moment");
    let shear = moment * d / 2.0 / polar;
    let rigidity = g.get("young") / (2.0 * (1.0 + g.get("poisson")));
    let angle = moment * g.get("length") / (rigidity * polar);
    vec![shear, 3f64.sqrt() * shear, angle, angle * d / 2.0]
}

pub(crate) const FORMULAS: &[Formula] = &[Formula {
    id: "shaft",
    name: "Round shaft in torsion",
    written: "shear stress = T r / J;  angle = T L / (G J);  J = pi (D^4 - d^4) / 32",
    source: "Gere and Goodno, Mechanics of Materials, chapter 3",
    assumes: &[
        "The section is round and the same along the shaft",
        "One end is held, the moment acts on the other",
    ],
    inputs: &[
        value("moment", "Moment", Unit::Moment, 100.0, Proposed::Usual),
        value("length", "Length", Unit::Length, 100.0, Proposed::Longest),
        choice("section", "Section", &["Round", "Tube"]),
        value(
            "outer",
            "Outer diameter",
            Unit::Length,
            20.0,
            Proposed::Outside,
        ),
        value(
            "inner",
            "Inner diameter",
            Unit::Length,
            10.0,
            Proposed::Bore,
        )
        .only("section", &[1]),
        YOUNG,
        POISSON,
    ],
    outputs: &[
        output("Largest shear stress", Unit::Stress, Against::Shear),
        output("Von Mises stress of it", Unit::Stress, Against::VonMises),
        output("Angle of twist", Unit::Angle, Against::Nothing),
        output("Way of the outside", Unit::Length, Against::Displacement),
    ],
    usual_difference: 3.0,
    compute: twist,
    broken: |g| {
        doubts(&[(
            g.get("length") < g.get("outer"),
            "The shaft is shorter than its diameter: its ends change the stress everywhere",
        )])
    },
}];
