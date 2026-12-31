// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bolts in tension and shear.

use crate::{doubts, output, value, Against, Formula, Given, Proposed, Unit};
use std::f64::consts::PI;

/// The area a metric thread carries with; `None`: there is no such thread.
pub(crate) fn stress_area(diameter: f64, pitch: f64) -> Option<f64> {
    let across = diameter - 0.938_194 * pitch;
    (across > 0.0).then(|| PI / 4.0 * across * across)
}

fn bolted(g: &Given) -> Vec<f64> {
    let Some(area) = stress_area(g.get("diameter"), g.get("pitch")) else {
        return Vec::new();
    };
    let each = area * g.get("count");
    let (tension, shear) = (g.get("tension") / each, g.get("shear") / each);
    let whole = (tension * tension + 3.0 * shear * shear).sqrt();
    vec![area, tension, shear, whole, g.get("yield") / whole]
}

pub(crate) const FORMULAS: &[Formula] = &[Formula {
    id: "bolt",
    name: "Bolt in tension and shear",
    written: "As = pi / 4 (d - 0.9382 P)^2;  stress = F / As;  shear = V / As;  von Mises = sqrt(stress^2 + 3 shear^2)",
    source: "ISO 898-1 for the stress area; Budynas and Nisbett, Shigley's Mechanical Engineering Design, chapter on fasteners",
    assumes: &[
        "The bolts share the load evenly",
        "The shear goes through the thread",
        "Metric thread; the tension is all the bolt carries, with its tightening",
    ],
    inputs: &[
        value("tension", "Tension of all bolts", Unit::Force, 10_000.0, Proposed::Force).or_zero(),
        value("shear", "Shear of all bolts", Unit::Force, 0.0, Proposed::Usual).or_zero(),
        value("count", "Number of bolts", Unit::Number, 1.0, Proposed::Usual),
        value("diameter", "Thread diameter", Unit::Length, 10.0, Proposed::Usual),
        value("pitch", "Pitch", Unit::Length, 1.5, Proposed::Usual),
        value("yield", "Yield strength of the bolt", Unit::Stress, 640.0, Proposed::Usual),
    ],
    outputs: &[
        output("Stress area of one bolt", Unit::Area, Against::Nothing),
        output("Stress of the tension", Unit::Stress, Against::Nothing),
        output("Shear stress", Unit::Stress, Against::Nothing),
        output("Von Mises stress", Unit::Stress, Against::VonMises),
        output("Safety factor", Unit::Number, Against::Nothing),
    ],
    usual_difference: 10.0,
    compute: bolted,
    broken: |g| {
        doubts(&[(
            g.get("pitch") > 0.25 * g.get("diameter"),
            "The pitch is large for this diameter: look it up",
        )])
    },
}];
