// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bends of pipes under pressure and hoses between two parallel couplings
//! (docs/design/pipes.md).

use crate::{choice, output, value, Against, Formula, Given, Proposed, Unit};
use std::f64::consts::{FRAC_PI_2, PI};

/// The walls outside and inside of the bend and the hoop stresses there.
fn bend(g: &Given) -> Vec<f64> {
    let (outer, wall, radius) = (g.get("outer"), g.get("wall"), g.get("radius"));
    let r = 0.5 * (outer - wall);
    if !(wall > 0.0 && 2.0 * wall < outer && radius > 0.5 * outer) {
        return Vec::new();
    }
    // Bent from a straight tube it keeps its volume.
    let there = |side: f64| match g.choice("made") {
        0 => wall * radius / (radius + side * r),
        _ => wall,
    };
    // The forces in the skin balance the pressure along the axis of the bend.
    let hoop = |side: f64| {
        let factor = (2.0 * radius + side * r) / (2.0 * (radius + side * r));
        g.get("pressure") * r / there(side) * factor
    };
    vec![there(1.0), there(-1.0), hoop(1.0), hoop(-1.0)]
}

fn thick(g: &Given) -> Vec<&'static str> {
    match g.get("wall") > g.get("outer") / 20.0 {
        true => vec!["The wall is thicker than a twentieth of the diameter: inside it carries more than this mean"],
        false => Vec::new(),
    }
}

/// Points of the integrals.
const POINTS: usize = 400;

/// `integral of dz / g` and `of sin z dz / g` over half a turn, where
/// `g = sqrt(1 - m (1 - sin z))` is the bend over that at the bottom.
fn shape(m: f64) -> [f64; 2] {
    // z = pi/2 s² takes the edge off an end without a bend.
    let at = |s: f64| {
        let z = FRAC_PI_2 * s * s;
        let g = (1.0 - m * (1.0 - z.sin())).sqrt();
        let per = match s == 0.0 {
            // The limit where the ends are not bent; else 0.
            true if m >= 1.0 => PI / FRAC_PI_2.sqrt(),
            true => 0.0,
            false => PI * s / g,
        };
        [per, per * z.sin()]
    };
    let mut out = [0.0; 2];
    for i in 0..=POINTS {
        let weight = match i {
            0 | POINTS => 1.0,
            i if i % 2 == 1 => 4.0,
            _ => 2.0,
        };
        let v = at(i as f64 / POINTS as f64);
        out[0] += weight * v[0];
        out[1] += weight * v[1];
    }
    // Twice a quarter turn by Simpson's rule.
    out.map(|v| 2.0 * v / (3.0 * POINTS as f64))
}

/// The radius at the bottom and at the couplings, and the least of the two.
fn hose(g: &Given) -> Vec<f64> {
    let (length, distance) = (g.get("length"), g.get("distance"));
    let wanted = length / distance;
    let ratio = |m: f64| {
        let [l, d] = shape(m);
        l / d
    };
    // Below, the couplings would bend it at one point; above, its sides swing
    // out and this form does not hold.
    let mut range = [-1e4, 1.0];
    if !(wanted > ratio(range[0]) && wanted < ratio(range[1])) {
        return Vec::new();
    }
    for _ in 0..80 {
        let middle = 0.5 * (range[0] + range[1]);
        range[usize::from(ratio(middle) >= wanted)] = middle;
    }
    let m = range[0];
    let bottom = distance / shape(m)[1];
    let ends = bottom / (1.0 - m).sqrt();
    vec![if ends < bottom { ends } else { bottom }, bottom, ends]
}

pub(crate) const FORMULAS: &[Formula] = &[
    Formula {
        id: "pipe_bend",
        name: "Bend of a pipe under pressure",
        written: "hoop = p r / t' (2 R + s r) / (2 (R + s r)), s = 1 outside, -1 inside, r = (D - t) / 2;  bent from a straight tube t' = t R / (R + s r)",
        source: "Liepins, NASA CR-884 (1967), membrane forces in a ring; the walls by constant volume",
        assumes: &[
            "The wall is thin: the stress is the mean over it",
            "The section stays round; one that is flattened bends as well",
            "Only the pressure acts: no bending of the run, no heat, no fatigue",
        ],
        inputs: &[
            value("pressure", "Pressure inside", Unit::Stress, 10.0, Proposed::Pressure).or_zero(),
            value("outer", "Outer diameter", Unit::Length, 60.0, Proposed::Outside),
            value("wall", "Wall of the straight pipe", Unit::Length, 3.0, Proposed::Usual),
            value("radius", "Radius of the bend", Unit::Length, 90.0, Proposed::Usual),
            choice("made", "Made", &["Bent from a straight pipe", "With an even wall"]),
        ],
        outputs: &[
            output("Wall outside of the bend", Unit::Length, Against::Nothing),
            output("Wall inside of the bend", Unit::Length, Against::Nothing),
            output("Hoop stress outside of the bend", Unit::Stress, Against::Nothing),
            output("Hoop stress inside of the bend", Unit::Stress, Against::Nothing),
        ],
        usual_difference: 10.0,
        compute: bend,
        broken: thick,
    },
    Formula {
        id: "hose_u",
        name: "Hose in a U",
        written: "k(z)^2 = c - 2 f sin z;  L = integral dz / k, d = integral sin z dz / k, z from 0 to pi",
        source: "Levien, The elastica: a mathematical history (2008): a bar whose moment is linear in the place",
        assumes: &[
            "The two couplings are parallel and at one height",
            "The hose has no weight and no twist, and bends alike everywhere",
            "It is not longer than 2.188 times the distance: then its sides swing out",
        ],
        inputs: &[
            value("length", "Length of the hose", Unit::Length, 400.0, Proposed::Usual),
            value("distance", "Distance of the couplings", Unit::Length, 200.0, Proposed::Usual),
        ],
        outputs: &[
            output("Least radius", Unit::Length, Against::Nothing),
            output("Radius at the bottom", Unit::Length, Against::Nothing),
            output("Radius at the couplings", Unit::Length, Against::Nothing),
        ],
        usual_difference: 2.0,
        compute: hose,
        broken: |_| Vec::new(),
    },
];
