// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two long round tubes in each other that exchange heat by radiation alone,
//! as a quarter of a short piece between planes of symmetry.

use crate::assembly::on;
use crate::geometry::{ring_sector, Part};
use crate::heat::{celsius, run_of, HeatCase};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use kangal_analysis::heat::{FaceAction, HeatEnclosure, HeatMaterial, Mirror, ZERO_CELSIUS};
use std::f64::consts::{FRAC_PI_2, LN_10};

const RADII: [f64; 4] = [8.0, 10.0, 20.0, 22.0];
const LENGTH: f64 = 6.0;
const EMISSIVITY: [f64; 2] = [0.6, 0.4];
const CONDUCTIVITY: f64 = 20.0;
const HOT: f64 = 700.0;
const COLD: f64 = 50.0;
/// mW/(mm² K⁴)
const SIGMA: f64 = 5.670_374_419e-11;

/// The heat (mW) through the quarter: wall, gap and wall in a row.
fn heat() -> f64 {
    let turn = FRAC_PI_2 * LENGTH;
    let wall = |a: f64, b: f64| (b / a).log10() * LN_10 / (turn * CONDUCTIVITY);
    let (inner, outer) = (turn * RADII[1], turn * RADII[2]);
    let hinder = 1.0 / EMISSIVITY[0] + inner / outer * (1.0 / EMISSIVITY[1] - 1.0);
    let (mut low, mut high) = (0.0, 1e6);
    for _ in 0..100 {
        let q = 0.5 * (low + high);
        let t = [
            HOT + ZERO_CELSIUS - q * wall(RADII[0], RADII[1]),
            COLD + ZERO_CELSIUS + q * wall(RADII[2], RADII[3]),
        ];
        let fourth = |t: f64| t.powi(3) * t;
        if t[0] > 0.0 && inner * SIGMA * (fourth(t[0]) - fourth(t[1])) / hinder > q {
            low = q;
        } else {
            high = q;
        }
    }
    low
}

pub fn problem() -> Problem {
    Problem {
        id: "tubes-that-radiate",
        title: "Tubes that radiate to each other",
        physics: Physics::Thermal,
        about: "A hot tube in a cold one with nothing between them; a quarter of a piece of 6 mm with planes of symmetry all round.",
        source: Source::ClosedForm("exchange of grey round surfaces"),
        inputs: vec![
            Input::new("inner tube, inside radius", RADII[0], "mm"),
            Input::new("inner tube, outside radius", RADII[1], "mm"),
            Input::new("outer tube, inside radius", RADII[2], "mm"),
            Input::new("outer tube, outside radius", RADII[3], "mm"),
            Input::new("conductivity", CONDUCTIVITY, "W/(m K)"),
            Input::new("emissivity, inner tube", EMISSIVITY[0], ""),
            Input::new("emissivity, outer tube", EMISSIVITY[1], ""),
            Input::new("temperature inside", HOT, "°C"),
            Input::new("temperature outside", COLD, "°C"),
        ],
        checks: vec![Check::exact("heat", "W", 1e-3 * heat(), 0.01)],
        status: Status::Solved(Method {
            sizes: &[5.0, 3.5, 2.5],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let ring = |a: f64, b: f64| Part::extruded(&ring_sector(a, b, 0.0, FRAC_PI_2), LENGTH);
    let (inner, outer) = (ring(RADII[0], RADII[1])?, ring(RADII[2], RADII[3])?);
    let mut c = HeatCase::default();
    let a = c.body(&inner, HeatMaterial::new(CONDUCTIVITY), size)?;
    let b = c.body(&outer, HeatMaterial::new(CONDUCTIVITY), size)?;
    c.act(a, &[inner.side(3)?], FaceAction::Temperature(celsius(HOT)));
    c.act(b, &[outer.side(1)?], FaceAction::Temperature(celsius(COLD)));
    let mirror = |point, normal| Mirror { point, normal };
    c.structure.enclosures.push(HeatEnclosure {
        name: "Gap".into(),
        faces: vec![
            (vec![on(a, inner.side(1)?)], EMISSIVITY[0].into()),
            (vec![on(b, outer.side(3)?)], EMISSIVITY[1].into()),
        ],
        surroundings: None,
        mirrors: vec![
            mirror([0.0; 3], [1.0, 0.0, 0.0]),
            mirror([0.0; 3], [0.0, 1.0, 0.0]),
            mirror([0.0; 3], [0.0, 0.0, 1.0]),
            mirror([0.0, 0.0, LENGTH], [0.0, 0.0, -1.0]),
        ],
    });
    let r = c.steady()?;
    Ok(run_of(
        r.elements,
        &r.nodes,
        vec![1e-3 * r.flows.conditions[0]],
    ))
}
