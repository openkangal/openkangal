// SPDX-License-Identifier: AGPL-3.0-or-later
//! A round hole in a plate that is pulled.

use crate::{doubts, output, value, Against, Formula, Given, Proposed, Unit};

fn pulled(g: &Given) -> Vec<f64> {
    let (w, d) = (g.get("width"), g.get("diameter"));
    if d >= w {
        return Vec::new();
    }
    let net = g.get("force") / ((w - d) * g.get("thickness"));
    let left = 1.0 - d / w;
    let factor = 2.0 + 0.284 * left - 0.600 * left.powi(2) + 1.32 * left.powi(3);
    vec![net, factor, factor * net]
}

pub(crate) const FORMULAS: &[Formula] = &[Formula {
    id: "hole",
    name: "Hole in a plate in tension",
    written: "net stress = F / ((W - d) t);  k = 2 + 0.284 x - 0.600 x^2 + 1.32 x^3 with x = 1 - d / W;  largest stress = k net stress",
    source: "Pilkey, Peterson's Stress Concentration Factors, chart of the finite-width plate with a hole, after Howland",
    assumes: &[
        "The hole is in the middle of the width",
        "The plate is pulled evenly, far from the hole",
    ],
    inputs: &[
        value("force", "Force", Unit::Force, 10_000.0, Proposed::Force),
        value("width", "Width", Unit::Length, 50.0, Proposed::Middle),
        value("thickness", "Thickness", Unit::Length, 5.0, Proposed::Shortest),
        value("diameter", "Diameter of the hole", Unit::Length, 10.0, Proposed::Bore),
    ],
    outputs: &[
        output("Stress beside the hole on average", Unit::Stress, Against::Nothing),
        output("Stress concentration", Unit::Number, Against::Nothing),
        output("Largest stress", Unit::Stress, Against::FirstPrincipal),
    ],
    usual_difference: 6.0,
    compute: pulled,
    broken: |g| {
        doubts(&[(
            g.get("thickness") > 2.0 * g.get("diameter"),
            "The plate is thick beside the hole: the stress is a few percent higher inside",
        )])
    },
}];
