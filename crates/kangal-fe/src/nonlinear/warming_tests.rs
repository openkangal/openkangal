// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that are not equally warm.

use crate::coupling::Model;
use crate::nonlinear::test_parts::*;
use crate::nonlinear::{Ending, Hardening, Law, LoadSet, Stage, Study};

const LONG: f64 = 20.0;

/// The strain wanted at `x`, which grows along the bar.
const SLOPE: f64 = 2e-4;

fn warmed(model: &Model) -> LoadSet {
    let nodes = &model.bodies[0].mesh.nodes;
    LoadSet {
        warmed: vec![nodes.iter().map(|p| SLOPE * p[0]).collect()],
        ..LoadSet::default()
    }
}

/// A bar that only its supports keep in place bends as it wants: it has no
/// stress, although every place wants another strain. `u = c (x² - y² - z²) /
/// 2`, `c x y`, `c x z`.
#[test]
fn a_free_bar_warms_without_stress() {
    let mesh = block([LONG, 6.0, 6.0], [5, 2, 2], true, straight);
    let mut problem = empty();
    let mut at = |p: [f64; 3], dofs: &[u8]| {
        let node = nearest(&mesh, p);
        dofs.iter().for_each(|d| pin(&mut problem, node, *d));
    };
    at([0.0; 3], &[0, 1, 2]);
    at([LONG, 0.0, 0.0], &[1, 2]);
    at([0.0, 6.0, 0.0], &[2]);
    let model = one(mesh, problem);
    let laws: [Law; 2] = [steel(), metal(Hardening::ideal(YIELD))];
    for law in laws {
        let mut study = Study::new(&model, vec![law]);
        study.loads = vec![warmed(&model)];
        watch_node(&mut study, [LONG, 6.0, 6.0]);
        let out = compute(&study);
        assert_eq!(out.ending, Ending::Complete);
        let state = &out.kept[0].bodies[0];
        let most = (state.stress.iter().flatten()).fold(0.0f64, |m, s| m.max(s.abs()));
        println!("largest stress {most:.2e} MPa");
        assert!(most < 1e-3 * YOUNG * SLOPE * LONG, "{most}");
        let u = out.history.last().unwrap().watched[0];
        let want = [
            0.5 * SLOPE * (LONG * LONG - 72.0),
            6.0 * SLOPE * LONG,
            6.0 * SLOPE * LONG,
        ];
        for (u, want) in u.iter().zip(want) {
            close(*u, want, 1e-3, "the far corner");
        }
    }
}

/// Held at both ends, thin to the sides: the stress is even along the bar,
/// that of the mean strain, and yields when that is large enough.
#[test]
fn a_held_bar_yields_by_warming() {
    let mesh = block([LONG, 2.0, 2.0], [10, 1, 1], true, straight);
    let mut problem = empty();
    for (set, dof) in [("x0", 0), ("x1", 0), ("y0", 1), ("z0", 2)] {
        hold(&mut problem, &mesh, set, dof, 0.0);
    }
    let model = one(mesh, problem);
    let tangent = 10_000.0;
    let hard = Hardening::bilinear(YIELD, tangent, YOUNG);
    let mut study = Study::new(&model, vec![metal(hard)]);
    study.loads = vec![warmed(&model)];
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let mean = 0.5 * SLOPE * LONG;
    let stress = YIELD + tangent * (mean - YIELD / YOUNG);
    let held = out.kept[0].bodies[0].reaction.chunks_exact(3);
    let nodes = held.zip(&out.meshes[0].nodes);
    let push: f64 = nodes.filter(|n| n.1[0] < 1e-9).map(|n| n.0[0]).sum();
    close(push, 4.0 * stress, 1e-2, "the push on the wall");
    let energy = out.history.last().unwrap().quality.energy;
    assert!(energy < 0.03, "the work of the warming: {energy}");
}

/// Loads that go ways of their own, one of them below zero: a pull and a
/// warming of a bar. Beyond the yield stress it keeps what flowed; the
/// warming adds its strain in every stage.
#[test]
fn every_load_goes_its_own_way() {
    let mesh = block([LONG, 4.0, 4.0], [4, 1, 1], true, straight);
    let mut problem = empty();
    for (set, dof) in [("x0", 0), ("y0", 1), ("z0", 2)] {
        hold(&mut problem, &mesh, set, dof, 0.0);
    }
    let stress = 200.0;
    force_on(&mut problem, &mesh, "x1", [16.0 * stress, 0.0, 0.0]);
    let model = one(mesh, problem);
    let tangent = 10_000.0;
    let hard = Hardening::bilinear(YIELD, tangent, YOUNG);
    let mut study = Study::new(&model, vec![metal(hard)]);
    let wanted = 1e-3;
    study.loads.push(LoadSet {
        free_strain: vec![wanted],
        ..LoadSet::default()
    });
    let ways = [[0.5, 1.0], [1.5, -2.0], [-0.5, 0.0], [0.0, 1.0]];
    let stage = |way: &[f64; 2]| Stage {
        loads: way.to_vec(),
        ..Stage::all("Way", 2, 0.0)
    };
    study.stages = ways.iter().map(stage).collect();
    watch_node(&mut study, [LONG, 0.0, 0.0]);
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let flowed = (1.5 * stress - YIELD) * (1.0 / tangent - 1.0 / YOUNG);
    for (k, ([pull, warm], left)) in ways.iter().zip([0.0, flowed, flowed, flowed]).enumerate() {
        let want = LONG * (pull * stress / YOUNG + left + warm * wanted);
        let got = out.history[out.kept[k].history].watched[0][0];
        close(got, want, 2e-3, &format!("the end after stage {k}"));
    }
}
