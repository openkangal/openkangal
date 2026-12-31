// SPDX-License-Identifier: AGPL-3.0-or-later
//! A lug on a pin: what it holds at most by balance, and the pin between two
//! walls. The manuals have curves for the lug that are only given as pictures;
//! what stands here are bounds on the safe side of a ductile metal.

use crate::{choice, doubts, output, value, Against, Formula, Given, Proposed, Unit};
use std::f64::consts::PI;

/// How a pull along and one across the lug count together.
const TOGETHER: f64 = 1.6;

/// Across the hole, sheared out behind it, and pressed by the pin.
fn bounds(g: &Given) -> [f64; 3] {
    let (hole, thick, strength) = (g.get("hole"), g.get("thick"), g.get("strength"));
    let behind = g.get("edge") - 0.5 * hole;
    [
        (g.get("width") - hole) * thick * strength,
        2.0 * behind * thick * strength / 3.0_f64.sqrt(),
        hole * thick * strength,
    ]
}

fn lug(g: &Given) -> Vec<f64> {
    let own = bounds(g);
    if own.iter().any(|b| *b <= 0.0) {
        return Vec::new();
    }
    let along = own.into_iter().fold(f64::INFINITY, f64::min);
    let holds = match g.choice("pull") {
        0 => along,
        _ => {
            let (s, c) = g.get("angle").sin_cos();
            let part = |v: f64, of: f64| (v.abs() / of).powf(TOGETHER);
            (part(c, along) + part(s, g.get("across"))).powf(-1.0 / TOGETHER)
        }
    };
    let may = holds / g.get("factor");
    let mut out = own.to_vec();
    out.extend([holds, may, may / g.get("force")]);
    out
}

fn pin(g: &Given) -> Vec<f64> {
    let d = g.get("diameter");
    let arm = 0.5 * g.get("outer") + 0.25 * g.get("middle") + g.get("gap");
    let half = 0.5 * g.get("force");
    let moment = half * arm;
    let bent = 32.0 * moment / (PI * d.powi(3));
    let shear = half / (PI / 4.0 * d * d);
    // Two cuts through the pin.
    let holds = 0.5 * PI * d * d * g.get("shear");
    vec![moment / 1e3, bent, shear, holds / g.get("force")]
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "lug",
        name: "Lug on a pin, bound by balance",
        written: "least of  (W - D) t Rm,  2 (e - D/2) t Rm / sqrt(3),  D t Rm;  slanted: ((cos / P along)^1.6 + (sin / P across)^1.6)^(-1/1.6)",
        source: "Bounds by balance worked out here; the slanted pull: Air Force Stress Manual, chapter 9, Lug Analysis",
        assumes: &[
            "The metal is ductile and the pin fits closely and stays straight",
            "Bounds by balance, not the curves of a manual: keep the factor",
            "One pull, not many: nothing is said of fatigue",
            "Before a mesh: no check by a code",
        ],
        inputs: &[
            value("force", "Pull on the lug", Unit::Force, 20_000.0, Proposed::Force),
            value("width", "Width of the lug", Unit::Length, 50.0, Proposed::Middle),
            value("hole", "Diameter of the hole", Unit::Length, 20.0, Proposed::Bore),
            value("thick", "Thickness", Unit::Length, 10.0, Proposed::Shortest),
            value("edge", "From the middle of the hole to the edge", Unit::Length, 30.0, Proposed::Usual),
            value("strength", "Tensile strength", Unit::Stress, 500.0, Proposed::Usual),
            choice("pull", "The pull goes", &["Along the lug", "Slanted"]),
            value("angle", "Angle from the lug", Unit::Angle, std::f64::consts::FRAC_PI_4, Proposed::Usual)
                .only("pull", &[1]).or_zero(),
            value("across", "What the lug holds across it", Unit::Force, 90_000.0, Proposed::Usual)
                .only("pull", &[1]),
            value("factor", "Factor kept", Unit::Number, 2.0, Proposed::Usual),
        ],
        outputs: &[
            output("Torn across the hole at", Unit::Force, Against::Nothing),
            output("Sheared out at", Unit::Force, Against::Nothing),
            output("Pressed by the pin at", Unit::Force, Against::Nothing),
            output("It holds at most", Unit::Force, Against::Nothing),
            output("It may carry", Unit::Force, Against::Nothing),
            output("Over the pull", Unit::Number, Against::Nothing),
        ],
        usual_difference: 30.0,
        compute: lug,
        broken: |g| {
            doubts(&[
                (
                    g.get("factor") < 1.5,
                    "These are bounds: a factor below 1.5 leaves nothing for what they do not see",
                ),
                (
                    g.get("thick") < 0.2 * g.get("hole"),
                    "A thin lug may buckle behind the pin",
                ),
            ])
        },
    },
    Formula {
        id: "lug_pin",
        name: "Pin of a lug between two walls",
        written: "M = P/2 (t1/2 + t2/4 + g);  stress = 32 M / (pi d^3);  it is cut through at 1.571 d^2 tau",
        source: "Air Force Stress Manual, chapter 9, Lug Analysis",
        assumes: &[
            "Each wall presses evenly along the pin",
            "The bending stress is that of a round bar that stays elastic",
            "Before a mesh: no check by a code",
        ],
        inputs: &[
            value("force", "Pull on the lug", Unit::Force, 20_000.0, Proposed::Force),
            value("diameter", "Diameter of the pin", Unit::Length, 20.0, Proposed::Usual),
            value("outer", "Thickness of each outer wall", Unit::Length, 6.0, Proposed::Usual),
            value("middle", "Thickness of the middle wall", Unit::Length, 10.0, Proposed::Usual),
            value("gap", "Gap on each side", Unit::Length, 0.5, Proposed::Usual).or_zero(),
            value("shear", "Shear strength of the pin", Unit::Stress, 300.0, Proposed::Usual),
        ],
        outputs: &[
            output("Moment in the pin", Unit::Moment, Against::Nothing),
            output("Bending stress of the pin", Unit::Stress, Against::Nothing),
            output("Shear stress of the pin", Unit::Stress, Against::Nothing),
            output("Shear it holds over the pull", Unit::Number, Against::Nothing),
        ],
        usual_difference: 25.0,
        compute: pin,
        broken: |_| Vec::new(),
    },
];

#[cfg(test)]
mod tests {
    use crate::tests::{near, solved};

    #[test]
    fn a_lug_is_held_by_the_least_of_three_bounds() {
        let out = solved("lug", &[]);
        near(out[0], 150_000.0, 1e-9);
        near(out[1], 115_470.05, 1e-6);
        near(out[2], 100_000.0, 1e-9);
        near(out[3], 100_000.0, 1e-9);
        near(out[4], 50_000.0, 1e-9);
        // 150000 along: the pin is not what decides in a lug this wide.
        let wide = [
            ("hole", 30.0),
            ("width", 60.0),
            ("edge", 60.0),
            ("pull", 1.0),
        ];
        near(solved("lug", &wide)[3], 101_269.0, 1e-4);
    }

    #[test]
    fn a_pin_between_two_walls() {
        let out = solved("lug_pin", &[]);
        // 10000 N at 3 + 2.5 + 0.5.
        near(out[0], 60.0, 1e-9);
        near(
            out[1],
            60_000.0 * 32.0 / (std::f64::consts::PI * 8000.0),
            1e-9,
        );
        near(out[3], 1.571 * 400.0 * 300.0 / 20_000.0, 1e-3);
    }
}
