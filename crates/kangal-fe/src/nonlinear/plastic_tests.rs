// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plastic flow with small displacements against closed forms.

use super::setup::Ready;
use super::steps::walk;
use super::test_parts::*;
use super::{hand, Beyond, Cause, Ending, Hardening, Keep, Law, Outcome, Stage, Study, Watch};
use crate::coupling::{FaceRef, Model, Tie, TieKind};
use kangal_field::Mesh;
use std::f64::consts::FRAC_PI_2;

/// A bar pulled and pressed by its end: the stress after each stage.
fn cycle(hardening: Hardening, parabolic: bool, strain: f64) -> Vec<f64> {
    let mesh = block([10.0, 4.0, 4.0], [2, 1, 1], parabolic, straight);
    let mut problem = empty();
    hold(&mut problem, &mesh, "x0", 0, 0.0);
    hold(&mut problem, &mesh, "y0", 1, 0.0);
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    hold(&mut problem, &mesh, "x1", 0, 10.0 * strain);
    let model = one(mesh, problem);
    let study = Study::new(&model, vec![metal(hardening)])
        .then("Back", -1.0)
        .then("Again", 1.0);
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let last = out.history.last().unwrap();
    assert!(last.quality.balance < 1e-6 && last.quality.volume < 1e-9);
    (out.kept.iter())
        .map(|k| k.bodies[0].stress[0][0])
        .collect()
}

#[test]
fn a_bar_goes_to_and_fro() {
    let (tangent, e) = (10_000.0, 0.01);
    let curve = || Hardening::bilinear(YIELD, tangent, YOUNG);
    let first = YIELD + tangent * (e - YIELD / YOUNG);
    for parabolic in [false, true] {
        // The surface moves: the same stress at the same strain ever after.
        let moving = cycle(curve().moving(1.0), parabolic, e);
        for (got, want) in moving.iter().zip([first, -first, first]) {
            close(*got, want, 1e-6, "kinematic");
        }
        // It grows: elastic over twice the stress reached.
        let grown = |from: f64| from + tangent * (2.0 * e - 2.0 * from / YOUNG);
        let growing = cycle(curve(), parabolic, e);
        let second = grown(first);
        for (got, want) in growing.iter().zip([first, -second, grown(second)]) {
            close(*got, want, 1e-6, "isotropic");
        }
    }
}

pub(super) const INNER: f64 = 100.0;
pub(super) const OUTER: f64 = 200.0;

/// A quarter of a tube held along its axis, `factor` times the pressure
/// `pressure` in the bore.
pub(super) fn tube(pressure: f64, cells: usize, parabolic: bool) -> Model {
    tube_of(pressure, cells, |size, cells, map| {
        block(size, cells, parabolic, map)
    })
}

/// The same with the mesh that `make` gives for a block, its cells and the map
/// that bends it round.
pub(super) fn tube_of(
    pressure: f64,
    cells: usize,
    make: impl Fn([f64; 3], [usize; 3], &dyn Fn([f64; 3]) -> [f64; 3]) -> Mesh,
) -> Model {
    let around = |p: [f64; 3]| {
        let r = INNER + p[0];
        [r * p[1].cos(), r * p[1].sin(), p[2]]
    };
    let size = (OUTER - INNER) / cells as f64;
    let mesh = make(
        [OUTER - INNER, FRAC_PI_2, size],
        [cells, 2 * cells, 1],
        &around,
    );
    let mut problem = empty();
    hold(&mut problem, &mesh, "y0", 1, 0.0);
    hold(&mut problem, &mesh, "y1", 0, 0.0);
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    hold(&mut problem, &mesh, "z1", 2, 0.0);
    pressure_on(&mut problem, &mesh, "x0", pressure);
    one(mesh, problem)
}

fn limit(out: &Outcome) -> f64 {
    match &out.ending {
        Ending::Limit(l) => {
            assert_eq!(l.cause, Cause::Collapse, "{l}");
            assert!(l.to_string().contains("collapse"), "{l}");
            l.at.part
        }
        other => panic!("{other:?}"),
    }
}

/// The front of plastic flow half way through the wall, then the load off.
#[test]
fn a_tube_yields_from_the_bore() {
    let front = 150.0;
    let pressure = hand::tube_pressure(INNER, OUTER, front, YIELD);
    let model = tube(pressure, 8, true);
    let mut study = Study::new(&model, vec![metal(Hardening::ideal(YIELD))]).then("Unloading", 0.0);
    watch_node(&mut study, [OUTER, 0.0, 0.0]);
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let mesh = &out.meshes[0];
    let (loaded, bare) = (&out.kept[0], &out.kept[1]);
    // Worked out apart from this code with elements along the radius alone;
    // Hill's front and the elastic ring outside it give 0.1351 mm.
    let growth = out.history[loaded.history].watched[0][0];
    close(growth, 0.135_473, 0.01, "growth outside");
    // Radial stress against Hill's, through the plastic part.
    for r in [100.0, 120.0, 140.0] {
        let node = nearest(mesh, [r, 0.0, 0.0]) as usize;
        let r = mesh.nodes[node][0];
        let want = -pressure + 2.0 / 3f64.sqrt() * YIELD * (r / INNER).ln();
        let got = loaded.bodies[0].stress[node][0];
        assert!(
            (got - want).abs() < 0.04 * pressure,
            "radial at {r}: {got} is not {want}"
        );
    }
    // Taking the load off is elastic: what stays is the difference to Lamé.
    let bore = nearest(mesh, [INNER, 0.0, 0.0]) as usize;
    let lame = pressure * (OUTER * OUTER + INNER * INNER) / (OUTER * OUTER - INNER * INNER);
    let hoop = |k: &super::KeptStep| k.bodies[0].stress[bore][1];
    close(hoop(loaded) - hoop(bare), lame, 0.03, "elastic return");
    assert!(hoop(bare) < -20.0, "the bore stays pressed: {}", hoop(bare));
    let quality = out.history[loaded.history].quality;
    assert!(quality.energy < 0.05, "{quality:?}");
}

/// The limit pressure of the tube.
#[test]
fn a_tube_collapses_at_its_limit_pressure() {
    let asked = 1.25;
    let pressure = asked * hand::tube_limit_pressure(INNER, OUTER, YIELD);
    for (cells, parabolic, part) in [(4, true, 0.015), (8, false, 0.04)] {
        let model = tube(pressure, cells, parabolic);
        let out = compute(&Study::new(&model, vec![metal(Hardening::ideal(YIELD))]));
        let found = asked * limit(&out);
        println!("limit {found:.4} with {cells} cells, parabolic {parabolic}");
        close(found, 1.0, part, "limit pressure");
    }
}

/// The same tube of a material that nearly keeps its volume: Lamé's growth of
/// the bore. Elements whose every point has its own change of volume lock.
#[test]
fn elements_that_share_their_volume_do_not_lock() {
    let poisson = 0.4999;
    let model = |cells, parabolic| tube(1.0, cells, parabolic);
    let growth = |model: &Model, plain: bool| {
        // Never yields, but is cut into elements as a metal.
        let law = Law::Plastic {
            young: YOUNG,
            poisson,
            hardening: Hardening::ideal(1e6),
        };
        let mut study = Study::new(model, vec![law]);
        study.control.first = 1.0;
        study.control.largest = 1.0;
        watch_node(&mut study, [INNER, 0.0, 0.0]);
        let mut ready = Ready::new(&study, usize::MAX, &|| false).unwrap();
        if plain {
            ready.solids[0].share_nothing();
        }
        let mut watch = Watch {
            progress: &mut |_| true,
            stopped: &|| false,
            memory: usize::MAX,
        };
        let leg = super::steps::Leg {
            until: study.stages.len(),
            from: None,
            eye: None,
            eases: false,
        };
        let out = walk(ready, leg, &mut watch).unwrap().outcome;
        out.history.last().unwrap().watched[0][0]
    };
    let k = INNER * INNER / (OUTER * OUTER - INNER * INNER);
    let around = (1.0 - 2.0 * poisson) * INNER + OUTER * OUTER / INNER;
    let want = (1.0 + poisson) * k / YOUNG * around;
    let (ten, four) = (model(4, true), model(8, false));
    close(growth(&ten, false), want, 0.01, "ten nodes");
    close(growth(&four, false), want, 0.03, "four nodes");
    let locked = growth(&four, true) / want;
    println!("four nodes without sharing: {locked:.3} of the growth");
    assert!(locked < 0.7, "{locked}");
}

/// A bar bent by turning its end, thrice the curvature of first yield.
#[test]
fn a_beam_reaches_its_plastic_moment() {
    let (length, width, height) = (20.0, 4.0, 10.0);
    let times = 3.0;
    let turn = times * 2.0 * YIELD / (YOUNG * height) * length;
    let mesh = block([length, height, width], [4, 6, 2], true, straight);
    let mut problem = empty();
    hold(&mut problem, &mesh, "x0", 0, 0.0);
    for &n in &mesh.node_sets["x1"] {
        let y = mesh.nodes[n as usize][1] - 0.5 * height;
        pin(&mut problem, n, 0);
        problem.restraints.last_mut().unwrap().value = -turn * y;
    }
    pin(&mut problem, nearest(&mesh, [0.0, 0.0, 0.0]), 1);
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    let model = one(mesh, problem);
    let out = compute(&Study::new(&model, vec![metal(Hardening::ideal(YIELD))]));
    assert_eq!(out.ending, Ending::Complete);
    let mesh = &out.meshes[0];
    let own = &out.kept[0].bodies[0];
    let moment: f64 = (mesh.node_sets["x1"].iter())
        .map(|&n| -own.reaction[3 * n as usize] * mesh.nodes[n as usize][1])
        .sum();
    let want = hand::plastic_moment(width, height, YIELD) * (1.0 - 1.0 / (3.0 * times * times));
    close(moment, want, 0.01, "moment");
    // Yielded but for the middle third.
    close(
        out.history.last().unwrap().spread.yielded,
        2.0 / 3.0,
        0.1,
        "yielded part",
    );
}

/// A bent and pulled bar of two pieces with different meshes, glued, against
/// the same bar in one piece.
#[test]
fn glued_bodies_flow_as_one() {
    let force = [0.0, -260.0, 0.0];
    let hard = Hardening::bilinear(YIELD, 5_000.0, YOUNG);
    let whole = block([40.0, 6.0, 4.0], [16, 4, 2], true, straight);
    let mut problem = empty();
    problem.restrain_set(&whole, "x0", [true; 3], 0.0).unwrap();
    force_on(&mut problem, &whole, "x1", force);
    let single = one(whole, problem);
    let mut study = Study::new(&single, vec![metal(hard.clone())]);
    watch_node(&mut study, [40.0, 3.0, 2.0]);
    let one_piece = compute(&study);

    let left = block([20.0, 6.0, 4.0], [8, 4, 2], true, straight);
    let right = block([20.0, 6.0, 4.0], [7, 3, 2], true, |p| {
        [p[0] + 20.0, p[1], p[2]]
    });
    let (mut a, mut b) = (empty(), empty());
    a.restrain_set(&left, "x0", [true; 3], 0.0).unwrap();
    force_on(&mut b, &right, "x1", force);
    let node = nearest(&right, [40.0, 3.0, 2.0]);
    let mut model = Model::default();
    let i = model.body("Left", left, a);
    let j = model.body("Right", right, b);
    let faces = [FaceRef::new(i, "x1"), FaceRef::new(j, "x0")];
    let [first, second] = faces;
    model
        .ties
        .push(Tie::new("Glue", first, second, TieKind::Bonded));
    let mut study = Study::new(&model, vec![metal(hard.clone()), metal(hard)]);
    study.watched.push(super::NodeRef { body: 1, node });
    let glued = compute(&study);
    assert_eq!(
        (&one_piece.ending, &glued.ending),
        (&Ending::Complete, &Ending::Complete)
    );
    let end = |o: &Outcome| o.history.last().unwrap().clone();
    assert!(end(&glued).spread.yielded > 0.05);
    close(
        end(&glued).watched[0][1],
        end(&one_piece).watched[0][1],
        0.01,
        "deflection",
    );
    close(end(&glued).held[0][1], 260.0, 1e-3, "reaction");
    assert!(end(&glued).quality.balance < 1e-6);
}

#[test]
fn the_end_of_a_curve_and_a_stop_are_told() {
    let mesh = block([10.0, 4.0, 4.0], [2, 1, 1], true, straight);
    let mut problem = empty();
    problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    hold(&mut problem, &mesh, "x1", 0, 1.0);
    let model = one(mesh, problem);
    let short = Hardening::table(vec![[0.0, YIELD], [0.03, 300.0]], Beyond::Refuse);
    let study = Study {
        keep: Keep::All,
        ..Study::new(&model, vec![metal(short)])
    };
    let out = compute(&study);
    let Ending::Limit(l) = &out.ending else {
        panic!("{:?}", out.ending)
    };
    assert!(
        matches!(l.cause, Cause::BeyondCurve { last, .. } if last == 0.03),
        "{l}"
    );
    assert!(l.at.part > 0.05 && l.at.part < 0.35, "{l}");
    assert_eq!(out.kept.len() + 1, out.history.len());

    let mut calls = 0;
    let stopped = super::run(
        &study,
        &mut Watch {
            progress: &mut |_| {
                calls += 1;
                calls < 4
            },
            stopped: &|| false,
            memory: usize::MAX,
        },
    );
    assert_eq!(stopped.unwrap().ending, Ending::Stopped);
}

/// A free body is refused before the first step.
#[test]
fn a_loose_body_is_refused() {
    let mesh = block([10.0, 4.0, 4.0], [2, 1, 1], true, straight);
    let mut problem = empty();
    hold(&mut problem, &mesh, "x0", 0, 0.0);
    let model = one(mesh, problem);
    let study = Study {
        stages: vec![Stage::all("Loading", 1, 1.0)],
        ..Study::new(&model, vec![steel()])
    };
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
        memory: usize::MAX,
    };
    assert_eq!(
        super::run(&study, &mut watch).unwrap_err(),
        super::NonlinearError::Loose
    );
}

/// A bar held between walls, heated until it yields and cooled again: it ends
/// up in tension.
#[test]
fn a_held_bar_yields_when_heated() {
    let free = 2e-3;
    for large in [false, true] {
        let mesh = block([10.0, 4.0, 4.0], [2, 1, 1], true, straight);
        let mut problem = empty();
        for set in ["x0", "x1"] {
            hold(&mut problem, &mesh, set, 0, 0.0);
        }
        hold(&mut problem, &mesh, "y0", 1, 0.0);
        hold(&mut problem, &mesh, "z0", 2, 0.0);
        let model = one(mesh, problem);
        let mut study = Study {
            large,
            ..Study::new(&model, vec![metal(Hardening::ideal(YIELD))]).then("Cooling", 0.0)
        };
        study.loads[0].free_strain = vec![free];
        let out = compute(&study);
        assert_eq!(out.ending, Ending::Complete);
        let along = |k: usize| out.kept[k].bodies[0].stress[0][0];
        // The law speaks of the stress per undeformed area.
        let swollen = if large { (1.0 + free).powi(3) } else { 1.0 };
        close(along(0), -YIELD / swollen, 0.002, "hot");
        close(along(1), YOUNG * free - YIELD, 0.005, "cold");
        assert!(out.history.last().unwrap().quality.energy < 0.05);
    }
}
