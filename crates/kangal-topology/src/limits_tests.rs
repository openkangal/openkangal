// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::drive::Drive;
use crate::elastic::stiffness::isotropic;
use crate::elastic::Model;
use crate::problem::{Cell, Goal, Load, Run, Shape};
use kangal_voxel::Frame;

/// The derivatives of every limit against differences, on an uneven block.
#[test]
fn the_derivatives_are_those_of_the_values() {
    check_derivatives(Vec::new(), 0.35, 0.6);
}

/// The same when the block falls and turns: more of it pulls more. Some
/// densities are where the stiffness goes straight.
#[test]
fn the_derivatives_of_a_part_that_loads_itself() {
    let own = Drive {
        about: DVec3::new(3.0, -2.0, 1.0),
        speed: DVec3::new(20.0, 0.0, 150.0),
        gain: DVec3::Y * 300.0,
        ..Drive::weight(2.7e-6, DVec3::new(0.0, -9810.0, 2000.0))
    };
    check_derivatives(vec![own], 0.15, 0.8);
}

fn check_derivatives(own: Vec<Drive>, least: f32, more: f32) {
    let frame = Frame {
        origin: DVec3::ZERO,
        cell: 2.0,
        dims: [8, 5, 4],
    };
    let mut model = Model::new(frame);
    model.hold_where(|p| p.x == 0.0, [true; 3]);
    let end = model.nodes_where(|p| p.x == 16.0);
    let top = model.nodes_where(|p| p.y == 10.0 && p.x == 8.0);
    let limits = [
        Limit::Compliance {
            load: 0,
            at_most: 0.1,
        },
        Limit::Displacement {
            load: 0,
            reading: Force::on_nodes(&top, DVec3::new(0.3, 1.0, 0.0)),
            at_most: 0.001,
        },
        Limit::Stress {
            load: 0,
            at_most: 5.0,
        },
    ];
    let problem = Problem {
        cells: vec![Cell::Free; frame.len()],
        loads: vec![Load {
            own,
            ..Load::new(Force::on_nodes(&end, DVec3::new(100.0, -200.0, 50.0)))
        }],
        model,
        material: isotropic(70_000.0, 0.33),
        goal: Goal::Lightest {
            limits: limits.to_vec(),
        },
        shape: Shape::new(4.0),
        run: Run::default(),
    };
    let solver = Solver::new(&problem.model, &[problem.material]).unwrap();
    let density: Vec<f32> = (0..frame.len())
        .map(|e| least + more * (e * 37 % 101) as f32 / 101.0)
        .collect();
    let fine = Tolerance {
        residual: 1e-11,
        ..Tolerance::default()
    };
    for limit in &limits {
        let read = |density: &[f32]| {
            // A fresh watch, so that the peak's memory plays no part.
            let mut watch = Watch::new(&problem, std::slice::from_ref(limit));
            let share = [stiffness(&problem, density)];
            let mut ready = solver.prepare(&share, &|| false).unwrap();
            let load = problem.force_on(&problem.loads[0], density);
            let answers = vec![ready.solve(&load, None, fine, &|| false).unwrap()];
            let mut round = Round {
                problem: &problem,
                solver: &solver,
                ready: &mut ready,
                density,
                answers: &answers,
                tolerance: fine,
                stopped: &|| false,
            };
            let read = watch.read(&mut round, (0, limit), 1.0).unwrap();
            let peak = watch.peak[0];
            let weight = read.by_weight.unwrap_or_else(|| vec![0.0; density.len()]);
            let by: Vec<f64> = (read.by_density.iter().zip(&weight))
                .map(|(b, w)| (f64::from(*b) + f64::from(*w)) / peak)
                .collect();
            ((read.value + 1.0) / peak, by)
        };
        let (_, by) = read(&density);
        let largest = by.iter().fold(0.0f64, |m, b| m.max(b.abs()));
        for e in [9, 33, 62, 90, 121, 154] {
            let at = |step: f32| {
                let mut d = density.clone();
                d[e] += step;
                (read(&d).0, f64::from(d[e]))
            };
            let ((a, da), (b, db)) = (at(0.01), at(-0.01));
            let want = (a - b) / (da - db);
            println!("{e}: {} for {want}", by[e]);
            assert!(
                (by[e] - want).abs() < 2e-3 * largest,
                "{} for {want}",
                by[e]
            );
        }
    }
}
