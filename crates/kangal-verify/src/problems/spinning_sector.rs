// SPDX-License-Identifier: AGPL-3.0-or-later
//! A disc with a bore that turns, on a twelfth of it.
//!
//! In plane stress the tangential stress at the bore is
//! `rho w² ((3 + nu) b² + (1 - nu) a²) / 4` and the rim grows by
//! `rho w² b ((1 - nu) b² + (3 + nu) a²) / (4 E)`.

use super::with_steel;
use crate::assembly::{on, Assembly, STEEL};
use crate::engine::{unwatched, DENSITY, POISSON, YOUNG};
use crate::geometry::{ring_sector, Part};
use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_analysis::structure::{compute_wheel_on, mesh_structure, WheelPlan};
use kangal_analysis::{Axes, Hold};
use std::f64::consts::TAU;

const BORE: f64 = 20.0;
const RADIUS: f64 = 100.0;
const THICKNESS: f64 = 4.0;
const SPEED: f64 = 1000.0;
const SECTORS: usize = 12;

pub fn problem() -> Problem {
    let pull = DENSITY * SPEED * SPEED / 4.0;
    let (a2, b2) = (BORE * BORE, RADIUS * RADIUS);
    let growth = pull * RADIUS * ((1.0 - POISSON) * b2 + (3.0 + POISSON) * a2) / YOUNG;
    Problem {
        id: "spinning-sector",
        title: "Spinning disc on one sector",
        physics: Physics::Static,
        about: "A thin disc with a bore turning about its axis, computed on a twelfth of it.",
        source: Source::ClosedForm("rotating disc in plane stress"),
        inputs: with_steel(vec![
            Input::new("radius of the bore", BORE, "mm"),
            Input::new("radius", RADIUS, "mm"),
            Input::new("thickness", THICKNESS, "mm"),
            Input::new("speed", SPEED, "rad/s"),
            Input::new("density", DENSITY, "t/mm³"),
        ]),
        checks: vec![
            Check::theory(
                "tangential stress at the bore",
                "MPa",
                pull * ((3.0 + POISSON) * b2 + (1.0 - POISSON) * a2),
                0.02,
            ),
            Check::theory("growth of the rim", "mm", growth, 0.01),
        ],
        status: Status::Solved(Method {
            sizes: &[6.0, 4.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let sector = ring_sector(BORE, RADIUS, 0.0, TAU / SECTORS as f64);
    let part = Part::extruded(&sector, THICKNESS)?;
    let mut a = Assembly::default();
    a.body("Sector", &part, STEEL, size);
    let around = Hold::Directions {
        axes: Axes::Around {
            point: DVec3::ZERO,
            direction: DVec3::Z,
        },
        values: [None, Some(0.0), Some(0.0)],
    };
    a.hold(around, vec![on(0, part.start()?)]);
    let plan = WheelPlan {
        point: DVec3::ZERO,
        direction: DVec3::Z,
        sectors: SECTORS,
        low: vec![on(0, part.side(0)?)],
        high: vec![on(0, part.side(2)?)],
        speed: SPEED,
        loads: Vec::new(),
    };
    let r = unwatched(|w| {
        let meshed = mesh_structure(&a.inner, w)?.swap_remove(0);
        compute_wheel_on(&a.inner, &meshed, &plan, w)
    })?;
    let mean = |radius: f64, read: &dyn Fn(usize) -> f64| {
        let on = |p: &DVec3| (p.truncate().length() - radius).abs() < 1e-6;
        let values: Vec<f64> = (r.shape.nodes.iter().enumerate())
            .filter(|(_, p)| on(p))
            .map(|(i, _)| read(i))
            .collect();
        values.iter().sum::<f64>() / values.len() as f64
    };
    // Across the radius: [xx yy zz yz xz xy].
    let around = |i: usize| {
        let out = r.shape.nodes[i].truncate().normalize();
        let (t, s) = (out.perp(), r.stress[i]);
        t.x * t.x * s[0] + t.y * t.y * s[1] + 2.0 * t.x * t.y * s[5]
    };
    Ok(Run {
        elements: r.shape.elements,
        nodes: r.shape.nodes.len(),
        values: vec![
            mean(BORE, &around),
            mean(RADIUS, &|i| r.displacement[i].truncate().length()),
        ],
    })
}
