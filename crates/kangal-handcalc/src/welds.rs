// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillet welds as lines with a throat: a load in their plane beside their
//! middle, and one that bends the piece off its ground.

use crate::{choice, doubts, output, value, Against, Formula, Given, Input, Proposed, Unit};

type Line = [[f64; 2]; 2];

/// The lines of a shape, `across` wide and `along` high; the force runs along
/// `y`.
fn lines(shape: usize, across: f64, along: f64) -> Vec<Line> {
    let (x, y) = (across, along);
    let [left, right] = [[[0.0, 0.0], [0.0, y]], [[x, 0.0], [x, y]]];
    let [low, high] = [[[0.0, 0.0], [x, 0.0]], [[0.0, y], [x, y]]];
    match shape {
        0 => vec![left, right],
        1 => vec![low, high],
        2 => vec![left, right, low, high],
        3 => vec![left, low, high],
        _ => vec![left],
    }
}

/// What the lines are together.
struct Group {
    length: f64,
    middle: [f64; 2],
    /// Second moments per throat: about `x` and about `y`, mm³.
    second: [f64; 2],
}

impl Group {
    fn of(all: &[Line]) -> Group {
        let size = |l: &Line| (l[1][0] - l[0][0]).hypot(l[1][1] - l[0][1]);
        let half = |l: &Line, k: usize| 0.5 * (l[0][k] + l[1][k]);
        let length: f64 = all.iter().map(size).sum();
        let middle = [0, 1].map(|k| all.iter().map(|l| size(l) * half(l, k)).sum::<f64>() / length);
        // Of a line about its own middle, and of its middle about that of all.
        let about = |k: usize| -> f64 {
            let own = |l: &Line| {
                let (long, off) = (l[1][k] - l[0][k], half(l, k) - middle[k]);
                size(l) * (long * long / 12.0 + off * off)
            };
            all.iter().map(own).sum()
        };
        Group {
            length,
            middle,
            second: [about(1), about(0)],
        }
    }
}

/// The shear stress of `force` (along `-y`) at `arm` beside the middle: the
/// largest at an end of a line.
fn in_plane(all: &[Line], throat: f64, force: f64, arm: f64) -> f64 {
    let g = Group::of(all);
    let turn = -force * arm / (throat * (g.second[0] + g.second[1]));
    let even = -force / (throat * g.length);
    let at = |p: &[f64; 2]| {
        let r = [p[0] - g.middle[0], p[1] - g.middle[1]];
        (-turn * r[1]).hypot(even + turn * r[0])
    };
    all.iter().flatten().map(at).fold(0.0, kangal_field::larger)
}

/// The same of a force that also bends the piece away at `arm` from the welds.
fn off_ground(all: &[Line], throat: f64, force: f64, arm: f64) -> f64 {
    let g = Group::of(all);
    let far = |p: &[f64; 2]| (p[1] - g.middle[1]).abs();
    let far = all
        .iter()
        .flatten()
        .map(far)
        .fold(0.0, kangal_field::larger);
    let bent = force * arm * far / (throat * g.second[0]);
    bent.hypot(force / (throat * g.length))
}

fn worked(g: &Given, stress: fn(&[Line], f64, f64, f64) -> f64) -> Vec<f64> {
    let all = lines(g.choice("shape"), g.get("across"), g.get("along"));
    let throat = g.get("leg") / 2.0_f64.sqrt();
    let own = stress(&all, throat, g.get("force"), g.get("arm"));
    vec![throat, own, g.get("allowed") / own]
}

const SHAPES: Input = choice(
    "shape",
    "Welds",
    &[
        "Two lines along the force",
        "Two lines across the force",
        "All round",
        "One line along the force and two across",
        "One line along the force",
    ],
);
const ACROSS: Input = value(
    "across",
    "Width across the force",
    Unit::Length,
    60.0,
    Proposed::Usual,
)
.only("shape", &[0, 1, 2, 3]);
const ALONG: Input = value(
    "along",
    "Height along the force",
    Unit::Length,
    80.0,
    Proposed::Usual,
);
const LEG: Input = value("leg", "Leg of the weld", Unit::Length, 5.0, Proposed::Usual);
const ALLOWED: Input = value(
    "allowed",
    "Shear stress the weld may carry",
    Unit::Stress,
    130.0,
    Proposed::Usual,
);
const OUTPUTS: &[crate::Output] = &[
    output("Throat", Unit::Length, Against::Nothing),
    output(
        "Largest stress of the throat",
        Unit::Stress,
        Against::Nothing,
    ),
    output("Safety factor", Unit::Number, Against::Nothing),
];
const ASSUMES: &[&str] = &[
    "The pieces are stiff and the welds are lines that carry by their throat, leg / sqrt(2)",
    "The whole length carries: the ends of a line are not taken off",
    "Before a mesh: no check by a code",
];
const SOURCE: &str = "Hijazi, class notes on welded joints, Hashemite University; the second moments of the lines worked out here";

fn thin(g: &Given) -> Vec<&'static str> {
    doubts(&[(
        g.get("leg") > 0.25 * g.get("along"),
        "The welds are thick for their length: they are no lines any more",
    )])
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "welds_beside",
        name: "Group of fillet welds, load beside its middle",
        written: "stress = F / (a L), and square to the way r from the middle  M r / (a J),  J = sum(L^3 / 12 + L m^2);  both added as arrows, worst end of a line",
        source: SOURCE,
        assumes: ASSUMES,
        inputs: &[
            value("force", "Force in the plane of the welds", Unit::Force, 10_000.0, Proposed::Force),
            value("arm", "From the middle of the welds to the force", Unit::Length, 130.0, Proposed::Usual).or_zero(),
            SHAPES,
            ACROSS,
            ALONG,
            LEG,
            ALLOWED,
        ],
        outputs: OUTPUTS,
        usual_difference: 20.0,
        compute: |g| worked(g, in_plane),
        broken: thin,
    },
    Formula {
        id: "welds_bent",
        name: "Group of fillet welds, piece bent off its ground",
        written: "stress = sqrt((F / (a L))^2 + (F arm y / (a I))^2),  I = sum of the second moments of the lines across the bending",
        source: SOURCE,
        assumes: ASSUMES,
        inputs: &[
            value("force", "Force along the ground", Unit::Force, 5000.0, Proposed::Force),
            value("arm", "From the welds to the force", Unit::Length, 100.0, Proposed::Usual).or_zero(),
            SHAPES,
            ACROSS,
            ALONG,
            LEG,
            ALLOWED,
        ],
        outputs: OUTPUTS,
        usual_difference: 20.0,
        compute: |g| worked(g, off_ground),
        broken: thin,
    },
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::{near, solved};

    #[test]
    fn two_welds_beside_a_load() {
        let g = Group::of(&lines(0, 60.0, 80.0));
        // d (3 b² + d²) / 6
        near(g.second[0] + g.second[1], 229_333.333, 1e-6);
        assert_eq!((g.length, g.middle), (160.0, [30.0, 40.0]));
        near(solved("welds_beside", &[])[1], 91.868, 1e-4);
    }

    #[test]
    fn two_welds_bent_off_their_ground() {
        // By hand: I = 2 x 80³ / 12 = 85333.3, a = 3.53553.
        let out = solved("welds_bent", &[]);
        let bent: f64 = 500_000.0 * 40.0 / (3.535_534 * 85_333.33);
        let even = 5000.0 / (3.535_534 * 160.0);
        near(out[1], (bent * bent + even * even).sqrt(), 1e-5);
        // A line on each side of the bending carries more by its distance.
        let across = solved("welds_bent", &[("shape", 1.0), ("across", 80.0)]);
        assert!(across[1] < out[1]);
    }
}
