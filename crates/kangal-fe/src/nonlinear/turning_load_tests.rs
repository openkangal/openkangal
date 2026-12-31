// SPDX-License-Identifier: AGPL-3.0-or-later
//! Forces that turn along with their face (docs/design/nonlinear.md, "Forces
//! that turn along"). The values of the cantilever are the closed solution of
//! a bar that bends only.

use super::test_parts::*;
use super::turning::{made_right, Following};
use super::{Ending, LoadSet, Stage, Study, TurningForce};
use crate::load_vector;
use kangal_field::Mesh;

/// The shares of an even traction on the side set `set`.
fn shares(mesh: &Mesh, set: &str) -> Vec<(u32, f64)> {
    let mut problem = empty();
    force_on(&mut problem, mesh, set, [1.0, 0.0, 0.0]);
    let all = load_vector(mesh, &problem).unwrap();
    let all = (0u32..).zip(all.chunks_exact(3).map(|f| f[0]));
    all.filter(|s| s.1.abs() > 1e-12).collect()
}

/// A bar clamped at one end with a force at the other that stays square to
/// it: across and along over the length at `P L² / E I` = 1, 2 and 4.
#[test]
fn a_force_that_stays_square_bends_a_cantilever() {
    bends(&[1.0, 2.0]);
}

#[test]
#[ignore = "known fault: docs/KNOWN-FAULTS.md, a bar that a turning force bends far"]
fn a_force_that_stays_square_bends_it_far() {
    bends(&[1.0, 2.0, 4.0]);
}

fn bends(loads: &[f64]) {
    let (length, side) = (100.0, 2.0f64);
    let unit = YOUNG * side.powi(4) / 12.0 / (length * length);
    let mesh = block([length, side, side], [40, 2, 1], true, straight);
    let turning = TurningForce {
        body: 0,
        shares: shares(&mesh, "x1"),
        force: [0.0, unit, 0.0],
        moment: [0.0; 3],
        at: [length, 0.5 * side, 0.5 * side],
    };
    let mut problem = empty();
    problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    let model = one(mesh, problem);
    let mut study = Study {
        large: true,
        loads: vec![LoadSet {
            turning: vec![turning],
            ..LoadSet::default()
        }],
        stages: loads.iter().map(|f| Stage::all("Push", 1, *f)).collect(),
        ..Study::new(&model, vec![steel()])
    };
    watch_node(&mut study, [length, 0.5 * side, 0.5 * side]);
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    assert_eq!(out.kept.len(), loads.len());
    let known = [
        [0.320642, 0.064354],
        [0.573839, 0.232638],
        [0.786168, 0.657254],
    ];
    for (kept, [across, back]) in out.kept.iter().zip(known) {
        let at = out.history[kept.history].watched[0];
        close(at[1], across * length, 0.01, "across");
        close(-at[0], back * length, 0.01, "towards the clamp");
    }
}

/// What it says about its change is the change of its forces.
#[test]
fn its_stiffness_is_the_slope_of_its_forces() {
    let mesh = block([4.0, 3.0, 2.0], [1, 1, 1], false, straight);
    let of = TurningForce {
        body: 0,
        shares: shares(&mesh, "x1"),
        force: [3.0, -2.0, 1.0],
        moment: [5.0, 1.0, -4.0],
        at: [6.0, 1.0, 0.5],
    };
    let nodes: Vec<_> = (of.shares.iter())
        .map(|&(n, share)| (n as usize, mesh.nodes[n as usize], share))
        .collect();
    let load = Following::new(&nodes, &of).unwrap();
    let size = 3 * mesh.nodes.len();
    let u: Vec<f64> = (0..size).map(|i| 0.4 * (1.7 * i as f64).sin()).collect();
    let forces = |u: &[f64]| {
        let mut out = vec![0.0; size];
        load.push(u, 1.5, false, &mut out);
        out
    };
    let led = load.push(&u, 1.5, true, &mut vec![0.0; size]);
    let at = load.freedoms();
    let way: Vec<f64> = (0..size).map(|i| (0.9 * i as f64 + 0.3).cos()).collect();
    let nudged = |by: f64| -> Vec<f64> { u.iter().zip(&way).map(|(u, w)| u + by * w).collect() };
    let step = 1e-5;
    let (more, less) = (forces(&nudged(step)), forces(&nudged(-step)));
    let mut told = vec![0.0; size];
    for (row, &i) in led.stiffness.chunks_exact(at.len()).zip(&at) {
        let own: f64 = row.iter().zip(&at).map(|(k, &j)| k * way[j as usize]).sum();
        told[i as usize] -= own;
    }
    for column in &led.columns {
        let part: f64 = column.by.iter().map(|&(i, v)| v * way[i as usize]).sum();
        for &(i, v) in &column.out {
            told[i as usize] += v * part;
        }
    }
    for i in 0..size {
        let slope = (more[i] - less[i]) / (2.0 * step);
        assert!((told[i] - slope).abs() < 1e-6, "{i}: {} {slope}", told[i]);
    }
}

/// With small displacements it is the force and the moment as they stand.
#[test]
fn it_carries_its_force_and_moment() {
    let mesh = block([4.0, 3.0, 2.0], [1, 2, 2], true, straight);
    let of = TurningForce {
        body: 0,
        shares: shares(&mesh, "x1"),
        force: [100.0, -50.0, 20.0],
        moment: [1000.0, 2000.0, -3000.0],
        at: [80.0, -15.0, 40.0],
    };
    let nodes: Vec<_> = (of.shares.iter())
        .map(|&(n, share)| (n as usize, mesh.nodes[n as usize], share))
        .collect();
    let load = Following::new(&nodes, &of).unwrap();
    let mut out = vec![0.0; 3 * mesh.nodes.len()];
    load.push(&vec![0.0; out.len()], 1.0, false, &mut out);
    let (mut force, mut moment) = ([0.0; 3], [0.0; 3]);
    for (f, p) in out.chunks_exact(3).zip(&mesh.nodes) {
        let arm = [p[0] - of.at[0], p[1] - of.at[1], p[2] - of.at[2]];
        for k in 0..3 {
            let (i, j) = ((k + 1) % 3, (k + 2) % 3);
            force[k] += f[k];
            moment[k] += arm[i] * f[j] - arm[j] * f[i];
        }
    }
    for k in 0..3 {
        assert!((force[k] - of.force[k]).abs() < 1e-8, "{force:?}");
        assert!((moment[k] - of.moment[k]).abs() < 1e-7, "{moment:?}");
    }
}

/// `(1 − u vᵀ) x = b` with `u = (0.5, 0)`, `v = (1, 2)`, `b = (1, 1)`: x = (4, 1);
/// where the product takes all the stiffness away there is no answer.
#[test]
fn a_product_beside_the_factor_is_solved_exactly() {
    let own = made_right(&[1.0, 1.0], &[vec![0.5, 0.0]], &[vec![1.0, 2.0]]).unwrap();
    assert!((own[0] - 4.0).abs() < 1e-12 && (own[1] - 1.0).abs() < 1e-12);
    assert_eq!(made_right(&[1.0], &[vec![1.0]], &[vec![1.0]]), None);
    assert_eq!(made_right(&[1.0], &[vec![1.5]], &[vec![1.0]]), None);
}
