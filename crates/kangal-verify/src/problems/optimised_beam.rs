// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffest beam of half the volume of its box.
//!
//! Half of a beam on two supports, 60 by 20 elements, loaded in the middle:
//! Andreassen, Clausen, Schevenels, Lazarov and Sigmund, "Efficient topology
//! optimization in MATLAB using 88 lines of code" (2011), figure 3, with
//! the density filter of 2.4 elements and penalty 3. Young's modulus, force
//! and thickness are 1.

use crate::{Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_topology::elastic::stiffness::plane_stress;
use kangal_topology::elastic::{Force, Model};
use kangal_topology::{optimise, Cell, Goal, Load, Over, Run as Rounds, Shape};
use kangal_voxel::Frame;

const WIDE: usize = 60;
const HIGH: usize = 20;
const VOLUME: f64 = 0.5;
const FILTER: f64 = 2.4;

pub fn problem() -> Problem {
    Problem {
        id: "optimised-beam",
        title: "Stiffest beam of half the volume",
        physics: Physics::Topology,
        about: "Half of a beam on two supports, its material placed by the density method.",
        source: Source::Benchmark("88-line topology optimisation, density filter"),
        inputs: vec![
            Input::new("elements along", WIDE as f64, ""),
            Input::new("elements across", HIGH as f64, ""),
            Input::new("filled part", VOLUME, ""),
            Input::new("filter radius", FILTER, "elements"),
        ],
        checks: vec![Check::exact("compliance", "", 233.71, 0.002)],
        status: Status::Solved(Method {
            sizes: &[1.0],
            judged_from: 0,
            solve,
        }),
    }
}

fn solve(size: f64) -> Result<Run, VerifyError> {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: size,
        dims: [WIDE, HIGH, 1],
    };
    let (end, top) = (WIDE as f64 * size, HIGH as f64 * size);
    let mut model = Model::new(frame);
    model.hold_plane();
    model.hold_where(|p| p.x == 0.0, [true, false, false]);
    model.hold_where(|p| p.x == end && p.y == 0.0, [false, true, false]);
    let loaded = model.nodes_where(|p| p.x == 0.0 && p.y == top);
    let problem = kangal_topology::Problem {
        cells: vec![Cell::Free; frame.len()],
        material: plane_stress(1.0, 0.3),
        loads: vec![Load::new(Force::on_nodes(&loaded, DVec3::NEG_Y))],
        goal: Goal::Stiffest {
            volume: VOLUME,
            over: Over::All,
        },
        shape: Shape {
            crisp: false,
            ..Shape::new(FILTER * size)
        },
        run: Rounds {
            rounds: 2000,
            soft: 1e-9,
            residual: 1e-8,
            ..Rounds::default()
        },
        model,
    };
    let done = optimise(&problem, None, &mut |_| {}, &|| false)
        .map_err(|e| VerifyError::Engine(e.to_string()))?;
    Ok(Run {
        elements: frame.len(),
        nodes: problem.model.node_count(),
        values: done.compliance,
    })
}
