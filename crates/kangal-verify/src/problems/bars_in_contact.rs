// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two bars of different metals end to end, with a resistance between
//! them: `q = (T1 - T2) / (L1/k1 + 1/h + L2/k2)`. The meshes do not match;
//! every mesh gives the solution to rounding.

use crate::geometry::{rectangle, Part};
use crate::heat::{celsius, run_of, HeatCase};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::heat::{FaceAction, HeatMaterial, Pass};

const SIDE: f64 = 12.0;
const LENGTHS: [f64; 2] = [20.0, 30.0];
const CONDUCTIVITIES: [f64; 2] = [380.0, 16.0];
/// mW/(mm²·K).
const CONDUCTANCE: f64 = 2.0;
const HOT: f64 = 200.0;
const COLD: f64 = 20.0;
/// Only rounding is allowed.
const EXACT: f64 = 1e-6;

pub fn problem() -> Problem {
    let own: f64 = (LENGTHS.iter().zip(CONDUCTIVITIES))
        .map(|(l, k)| l / k)
        .sum();
    let flux = (HOT - COLD) / (own + 1.0 / CONDUCTANCE);
    Problem {
        id: "bars-in-contact",
        title: "Heat across a joint of two bars",
        physics: Physics::Thermal,
        about: "A copper and a steel bar end to end with meshes that do not match and a contact resistance.",
        source: Source::ClosedForm("thermal resistances in series"),
        inputs: vec![
            Input::new("side of the section", SIDE, "mm"),
            Input::new("length of the copper bar", LENGTHS[0], "mm"),
            Input::new("length of the steel bar", LENGTHS[1], "mm"),
            Input::new("conductivity of copper", CONDUCTIVITIES[0], "W/(m K)"),
            Input::new("conductivity of steel", CONDUCTIVITIES[1], "W/(m K)"),
            Input::new("contact conductance", 1000.0 * CONDUCTANCE, "W/(m² K)"),
            Input::new("temperature of the hot end", HOT, "°C"),
            Input::new("temperature of the cold end", COLD, "°C"),
        ],
        checks: vec![
            Check::exact("heat", "W", 1e-3 * flux * SIDE * SIDE, EXACT),
            Check::exact("drop across the joint", "K", flux / CONDUCTANCE, EXACT),
        ],
        status: Status::Solved(Method {
            sizes: &[5.0, 3.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let [a, b] = LENGTHS;
    let profile = rectangle(SIDE, SIDE);
    let first = Part::slab(&profile, 0.0, a)?;
    let second = Part::slab(&profile, a, a + b)?;
    let mut c = HeatCase::default();
    c.body(&first, HeatMaterial::new(CONDUCTIVITIES[0]), size)?;
    c.body(&second, HeatMaterial::new(CONDUCTIVITIES[1]), 0.8 * size)?;
    c.act(0, &[first.start()?], FaceAction::Temperature(celsius(HOT)));
    c.act(1, &[second.end()?], FaceAction::Temperature(celsius(COLD)));
    c.join(
        [first.end()?, second.start()?],
        Pass::Conductance(CONDUCTANCE),
    );
    let r = c.steady()?;
    let through = r.flows.contacts[0];
    Ok(run_of(
        r.elements,
        &r.nodes,
        vec![1e-3 * through.heat, through.drop],
    ))
}
