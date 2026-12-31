// SPDX-License-Identifier: AGPL-3.0-or-later
//! Discs and rings that turn.

use crate::{choice, doubts, output, value, Against, Formula, Given, Proposed, Unit};
use crate::{DENSITY, POISSON, TONNES, YOUNG};

fn spinning(g: &Given) -> Vec<f64> {
    let (ro, nu) = (g.get("outer") / 2.0, g.get("poisson"));
    let turns = g.get("speed") * std::f64::consts::TAU / 60.0;
    let pull = g.get("density") * TONNES * turns.powi(2);
    let stretch = pull * ro / g.get("young");
    let ri = g.get("inner") / 2.0;
    let kind = g.choice("kind");
    if kind != 0 && ri >= ro {
        return Vec::new();
    }
    match kind {
        0 => vec![
            (3.0 + nu) / 8.0 * pull * ro * ro,
            (1.0 - nu) / 4.0 * stretch * ro * ro,
        ],
        1 => vec![
            pull / 4.0 * ((3.0 + nu) * ro * ro + (1.0 - nu) * ri * ri),
            stretch / 4.0 * ((1.0 - nu) * ro * ro + (3.0 + nu) * ri * ri),
        ],
        _ => {
            let mean = (ri + ro) / 2.0;
            let hoop = pull * mean * mean;
            vec![hoop, hoop * mean / g.get("young")]
        }
    }
}

pub(crate) const FORMULAS: &[Formula] = &[Formula {
    id: "spinning",
    name: "Spinning disc or ring",
    written: "disc: hoop = (3 + nu) / 8 rho w^2 R^2 in the middle;  with a bore: hoop = rho w^2 / 4 ((3 + nu) R^2 + (1 - nu) r^2) at it;  thin ring: hoop = rho w^2 r^2",
    source: "Timoshenko and Goodier, Theory of Elasticity, chapter 4, rotating discs",
    assumes: &[
        "The disc is equally thick all over and thin",
        "Nothing but its own mass pulls at it, and nothing holds it from growing",
    ],
    inputs: &[
        choice("kind", "Kind", &["Full disc", "Disc with a bore", "Thin ring"]),
        value("speed", "Speed", Unit::Speed, 10_000.0, Proposed::Speed),
        value("outer", "Outer diameter", Unit::Length, 200.0, Proposed::Outside),
        value("inner", "Inner diameter", Unit::Length, 40.0, Proposed::Bore).only("kind", &[1, 2]),
        DENSITY,
        YOUNG,
        POISSON,
    ],
    outputs: &[
        output("Largest hoop stress", Unit::Stress, Against::FirstPrincipal),
        output("The outer radius grows by", Unit::Length, Against::Displacement),
    ],
    usual_difference: 4.0,
    compute: spinning,
    broken: |g| {
        doubts(&[(
            g.choice("kind") == 2 && g.get("inner") < 0.85 * g.get("outer"),
            "The ring is too thick for a thin ring: take the disc with a bore",
        )])
    },
}];
