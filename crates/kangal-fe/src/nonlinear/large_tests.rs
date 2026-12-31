// SPDX-License-Identifier: AGPL-3.0-or-later
//! Large displacements and rubber against closed forms.

use super::element::Ask;
use super::forces::Factors;
use super::setup::Ready;
use super::test_parts::*;
use super::{hand, Cause, Ending, Hardening, Law, Rubber, Stage, Study};

/// A strained body turned as a whole answers with the same forces, turned.
#[test]
fn a_turn_changes_nothing() {
    let mesh = block([2.0, 1.0, 1.0], [2, 1, 1], true, straight);
    let turn = |p: [f64; 3]| {
        let (s, c) = 2.1f64.sin_cos();
        let q = [c * p[0] - s * p[1], s * p[0] + c * p[1], p[2]];
        [q[2], q[0], q[1]]
    };
    let strained = |p: [f64; 3]| {
        [
            1.1 * p[0] + 0.05 * p[1] * p[0],
            p[1] - 0.04 * p[2],
            0.95 * p[2],
        ]
    };
    let move_by = |to: &dyn Fn([f64; 3]) -> [f64; 3]| -> Vec<f64> {
        let one = |p: &[f64; 3]| {
            let q = to(*p);
            [q[0] - p[0], q[1] - p[1], q[2] - p[2]]
        };
        mesh.nodes.iter().flat_map(one).collect()
    };
    let (plain, turned) = (move_by(&strained), move_by(&|p| turn(strained(p))));
    let model = one(mesh.clone(), empty());
    let curve = Hardening::bilinear(YIELD, 2_000.0, YOUNG).moving(0.5);
    for law in [metal(curve), Law::neo_hooke(1.0, 500.0)] {
        let study = Study {
            large: true,
            ..Study::new(&model, vec![law])
        };
        let ready = Ready::new(&study, usize::MAX, &|| false).unwrap();
        let factors = Factors {
            loads: vec![0.0],
            moved: 0.0,
            ..Factors::default()
        };
        let ask = Ask {
            large: true,
            stiffness: false,
            stressed: false,
            hours: 0.0,
        };
        let fresh = vec![vec![Default::default(); ready.solids[0].count()]];
        let of = |u: &[f64]| {
            ready
                .forces(u, &factors, &fresh, &ready.untouched_joints(), ask, None)
                .unwrap()
                .inner
        };
        let (a, b) = (of(&plain), of(&turned));
        let most = a.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        for (a, b) in a.chunks_exact(3).zip(b.chunks_exact(3)) {
            let a = turn([a[0], a[1], a[2]]);
            assert!((0..3).all(|k| (a[k] - b[k]).abs() < 1e-9 * most));
        }
    }
}

/// A thin cantilever bent far over: the elastica at `F L² / E I = 5`.
#[test]
fn a_cantilever_bends_far_over() {
    let (length, side) = (100.0, 2.0f64);
    let ei = YOUNG * side.powi(4) / 12.0;
    let force = 5.0 * ei / (length * length);
    let mesh = block([length, side, side], [40, 2, 1], true, straight);
    let mut problem = empty();
    problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    force_on(&mut problem, &mesh, "x1", [0.0, force, 0.0]);
    let model = one(mesh, problem);
    let mut study = Study {
        large: true,
        ..Study::new(&model, vec![steel()])
    };
    watch_node(&mut study, [length, 0.5 * side, 0.5 * side]);
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let last = out.history.last().unwrap();
    let [back, across] = hand::large_deflection(length, ei, force);
    close(-last.watched[0][0], back, 0.01, "towards the clamp");
    close(last.watched[0][1], across, 0.01, "across");
    println!(
        "elastica: {:.3} of {back:.3}, {:.3} of {across:.3}, {} steps, {} iterations",
        -last.watched[0][0],
        last.watched[0][1],
        out.history.len() - 1,
        out.history.iter().map(|h| h.iterations).sum::<usize>()
    );
}

/// A strut pressed along its axis: the balance is lost at Euler's load.
#[test]
fn a_strut_becomes_unstable() {
    let (length, side) = (100.0, 4.0f64);
    let euler =
        std::f64::consts::PI.powi(2) * YOUNG * side.powi(4) / 12.0 / (4.0 * length * length);
    let mesh = block([length, side, side], [20, 1, 1], true, straight);
    let mut problem = empty();
    problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    force_on(&mut problem, &mesh, "x1", [-1.25 * euler, 0.0, 0.0]);
    let model = one(mesh, problem);
    let study = Study {
        large: true,
        ..Study::new(&model, vec![steel()])
    };
    let out = compute(&study);
    let Ending::Limit(l) = &out.ending else {
        panic!("{:?}", out.ending)
    };
    assert_eq!(l.cause, Cause::Unstable, "{l}");
    close(1.25 * l.at.part, 1.0, 0.015, "Euler's load");
}

/// A block of rubber drawn to twice its length and pressed to 60 %.
#[test]
fn a_rubber_block_follows_mooney_and_rivlin() {
    let (c10, c01) = (0.3, 0.1);
    let law = Law::Rubber {
        energy: Rubber::mooney(c10, c01),
        bulk: 2_000.0,
    };
    let size = [10.0, 6.0, 6.0];
    for parabolic in [false, true] {
        let mesh = block(size, [3, 2, 2], parabolic, straight);
        let mut problem = empty();
        hold(&mut problem, &mesh, "x0", 0, 0.0);
        hold(&mut problem, &mesh, "y0", 1, 0.0);
        hold(&mut problem, &mesh, "z0", 2, 0.0);
        hold(&mut problem, &mesh, "x1", 0, size[0]);
        let model = one(mesh, problem);
        let study = Study {
            large: true,
            ..Study::new(&model, vec![law.clone()])
        }
        .then("Pressing", -0.4);
        let out = compute(&study);
        assert_eq!(out.ending, Ending::Complete);
        for (kept, stretch) in out.kept.iter().zip([2.0, 0.6]) {
            let pull: f64 = (out.meshes[0].node_sets["x1"].iter())
                .map(|&n| kept.bodies[0].reaction[3 * n as usize])
                .sum();
            let want = hand::rubber_pull(c10, c01, stretch) * size[1] * size[2];
            close(pull, want, 0.002, "pull");
        }
    }
}

/// A bar of metal drawn to 1.2 times its length by a true stress curve: the
/// force is the true stress on the area that is left.
#[test]
fn a_metal_bar_is_drawn_far() {
    let (grown, tangent) = (1.2f64, 1_000.0);
    let mesh = block([10.0, 4.0, 4.0], [3, 1, 1], true, straight);
    let mut problem = empty();
    hold(&mut problem, &mesh, "x0", 0, 0.0);
    hold(&mut problem, &mesh, "y0", 1, 0.0);
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    hold(&mut problem, &mesh, "x1", 0, 10.0 * (grown - 1.0));
    let model = one(mesh, problem);
    let mut study = Study {
        large: true,
        ..Study::new(
            &model,
            vec![metal(Hardening::bilinear(YIELD, tangent, YOUNG))],
        )
    };
    study.stages = vec![Stage::all("Drawing", 1, 1.0)];
    let out = compute(&study);
    let kept = &out.kept[0].bodies[0];
    let pull: f64 = (out.meshes[0].node_sets["x1"].iter())
        .map(|&n| kept.reaction[3 * n as usize])
        .sum();
    let stress = YIELD + tangent * (grown.ln() - YIELD / YOUNG);
    close(pull, stress * 16.0 / grown, 0.002, "force");
    close(kept.stress[0][0], stress, 0.002, "true stress");
    close(
        kept.plastic_strain[0],
        grown.ln() - stress / YOUNG,
        1e-4,
        "plastic strain",
    );
}
