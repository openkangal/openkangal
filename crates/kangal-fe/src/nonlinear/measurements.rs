// SPDX-License-Identifier: AGPL-3.0-or-later
//! Measurements behind docs/design/nonlinear.md: the collapse of beams, the
//! growth of a tube, and where the time goes. With those of the contact
//! (`coupling/contact/timing_tests.rs`) they are all this crate ignores:
//! `cargo test --release -p kangal-fe --lib -- --ignored --nocapture <name>`.

use super::element::Ask;
use super::forces::Factors;
use super::plastic_tests::{tube, INNER, OUTER};
use super::setup::Ready;
use super::test_parts::*;
use super::{hand, Control, Ending, Hardening, Outcome, Progress, Study, Watch};
use crate::coupling::Model;
use std::time::Instant;

const HEIGHT: f64 = 10.0;
const HALF: f64 = 5.0;

fn reached(out: &Outcome) -> f64 {
    assert!(matches!(out.ending, Ending::Limit(_)), "{:?}", out.ending);
    out.history.last().unwrap().loads[0]
}

/// Half a beam in half its width with a force on its middle section, one and
/// a half times that of hinge theory. `flat`: it cannot change its width.
fn beam(length: f64, cells: [usize; 3], flat: bool) -> Model {
    let grade = |p: [f64; 3]| [length * (p[0] / length).powf(1.7), p[1], p[2]];
    let mesh = block([length, HEIGHT, HALF], cells, true, grade);
    let mut problem = empty();
    hold(&mut problem, &mesh, "x0", 0, 0.0);
    hold(&mut problem, &mesh, "x1", 1, 0.0);
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    if flat {
        hold(&mut problem, &mesh, "z1", 2, 0.0);
    }
    let force = 1.5 * hand::plastic_moment(HALF, HEIGHT, YIELD) / length;
    force_on(&mut problem, &mesh, "x0", [0.0, -force, 0.0]);
    one(mesh, problem)
}

fn told(what: &str, model: &Model, control: Control) {
    let mut study = Study::new(model, vec![metal(Hardening::ideal(YIELD))]);
    study.control = control;
    let begin = Instant::now();
    let out = compute(&study);
    let iterations: usize = out.history.iter().map(|h| h.iterations).sum();
    println!(
        "{what}: {:.4} of hinge theory, left {:.1e}, balance {:.1e}, {} steps, {iterations} it, {:.0} s",
        1.5 * reached(&out),
        out.history.last().unwrap().quality.left,
        out.history.last().unwrap().quality.balance,
        out.history.len() - 1,
        begin.elapsed().as_secs_f64()
    );
}

fn exact(force: f64) -> Control {
    Control {
        force,
        ..Control::default()
    }
}

#[test]
#[ignore = "a measurement"]
fn measure_beam_tolerance() {
    let model = beam(200.0, [30, 4, 2], false);
    for force in [1e-3, 1e-4, 1e-5, 1e-6] {
        told(&format!("force {force:.0e}"), &model, exact(force));
    }
}

#[test]
#[ignore = "a measurement"]
fn measure_beam_length() {
    for length in [50.0f64, 100.0, 200.0, 400.0] {
        let cells = [(5.0 * length.sqrt()) as usize / 2, 4, 2];
        let model = beam(length, cells, false);
        told(&format!("length {length}"), &model, exact(1e-6));
    }
}

#[test]
#[ignore = "a measurement"]
fn measure_beam_mesh() {
    for (n, flat) in [(2, false), (4, false), (6, false), (2, true), (4, true)] {
        let model = beam(100.0, [6 * n, n, n / 2], flat);
        told(&format!("cells {n} flat {flat}"), &model, exact(1e-6));
    }
}

/// The same beam with the force over the top between 90 and 110: the moment
/// is even over the middle, and hinge theory exact.
#[test]
#[ignore = "a measurement"]
fn measure_even_moment() {
    for (n, force) in [(2, 1e-4), (2, 1e-6), (4, 1e-4), (4, 1e-6)] {
        let mesh = block(
            [200.0, HEIGHT, HALF],
            [20 * n / 2, n, n / 2],
            true,
            straight,
        );
        let mut problem = empty();
        hold(&mut problem, &mesh, "x0", 0, 0.0);
        hold(&mut problem, &mesh, "x1", 1, 0.0);
        hold(&mut problem, &mesh, "z0", 2, 0.0);
        let load = 1.5 * hand::plastic_moment(HALF, HEIGHT, YIELD) / 100.0;
        for &(element, face) in &mesh.side_sets["y1"] {
            let nodes = mesh.blocks[0].element(element as usize);
            let middle = (kangal_field::TET_FACES[face as usize].iter())
                .map(|&i| mesh.nodes[nodes[i] as usize][0] / 3.0)
                .sum::<f64>();
            if (90.0..110.0).contains(&middle) {
                problem.loads.push(crate::Load::Traction {
                    element: element as usize,
                    face: face as usize,
                    traction: [0.0, -load / (20.0 * HALF), 0.0],
                });
            }
        }
        let model = one(mesh, problem);
        told(
            &format!("even moment, cells {n}, force {force:.0e}"),
            &model,
            exact(force),
        );
    }
}

#[test]
#[ignore = "a measurement"]
fn measure_correction() {
    let mesh = block([120.0, 40.0, 20.0], [36, 12, 6], true, straight);
    let nodes = mesh.nodes.len();
    let mut problem = empty();
    problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    force_on(&mut problem, &mesh, "x1", [0.0, -5000.0, 0.0]);
    let model = one(mesh, problem);
    for large in [false, true] {
        let study = Study {
            large,
            ..Study::new(&model, vec![metal(Hardening::ideal(YIELD))])
        };
        let t = Instant::now();
        let ready = Ready::new(&study, usize::MAX, &|| false).unwrap();
        println!("{nodes} nodes, large {large}: ready {:?}", t.elapsed());
        let u = vec![0.0; ready.layout.freedoms()];
        let before = (ready.solids.iter())
            .map(|s| vec![Default::default(); s.count()])
            .collect();
        let factors = Factors {
            loads: vec![1.0],
            moved: 0.0,
            ..Factors::default()
        };
        for stiffness in [false, true, true] {
            let ask = Ask {
                large,
                stiffness,
                stressed: true,
                hours: 0.0,
            };
            let t = Instant::now();
            let forces = ready
                .forces(&u, &factors, &before, &ready.untouched_joints(), ask, None)
                .ok()
                .unwrap();
            println!("  forces, stiffness {stiffness}: {:?}", t.elapsed());
            let Some(k) = &forces.matrix else { continue };
            let t = Instant::now();
            let factor = ready.equations().factor(k, &|| false).unwrap();
            println!("  factor: {:?}", t.elapsed());
            let t = Instant::now();
            factor
                .solve(&ready.equations().gather(&forces.left()))
                .unwrap();
            println!("  solve: {:?}", t.elapsed());
        }
    }
}

/// How the growth of the tube with the front half way through the wall comes
/// near 0.135473 mm, from one-dimensional elements along the radius.
#[test]
#[ignore = "a measurement"]
fn the_growth_of_a_tube_converges() {
    let pressure = hand::tube_pressure(INNER, OUTER, 150.0, YIELD);
    for (cells, parabolic) in [(3, true), (5, true), (8, true), (12, true), (12, false)] {
        for size in [0.25, 0.05] {
            let model = tube(pressure, cells, parabolic);
            let mut study = Study::new(&model, vec![metal(Hardening::ideal(YIELD))]);
            study.control.largest = size;
            study.control.first = size;
            watch_node(&mut study, [OUTER, 0.0, 0.0]);
            let out = compute(&study);
            let last = out.history.last().unwrap();
            println!(
                "{cells} {parabolic} {size}: {:.6} {:?} {:?}",
                last.watched[0][0], last.spread, last.quality
            );
        }
    }
}

/// How long a part of about 30,000 nodes takes: a bracket-like cantilever
/// bent past first yield.
#[test]
#[ignore = "a measurement"]
fn the_time_of_thirty_thousand_nodes() {
    let mesh = block([120.0, 40.0, 20.0], [36, 12, 6], true, straight);
    let nodes = mesh.nodes.len();
    let mut problem = empty();
    problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    let collapse = hand::plastic_moment(20.0, 40.0, YIELD) / 120.0;
    force_on(&mut problem, &mesh, "x1", [0.0, -0.95 * collapse, 0.0]);
    let model = one(mesh, problem);
    for large in [false, true] {
        let study = Study {
            large,
            ..Study::new(
                &model,
                vec![metal(Hardening::bilinear(YIELD, 2_000.0, YOUNG))],
            )
            .then("Unloading", 0.0)
        };
        let begin = Instant::now();
        let mut told = |p: &Progress| {
            let now = begin.elapsed().as_secs_f64();
            println!("  step {} iteration {} at {now:.1} s", p.step, p.iteration);
            true
        };
        let mut watch = Watch {
            progress: &mut told,
            stopped: &|| false,
            memory: usize::MAX,
        };
        let out = super::run(&study, &mut watch).unwrap();
        let iterations: usize = out.history.iter().map(|h| h.iterations).sum();
        println!(
            "{nodes} nodes, large {large}: {:?}, {} steps, {iterations} iterations, {:.1} s",
            out.ending,
            out.history.len() - 1,
            begin.elapsed().as_secs_f64()
        );
        for h in &out.history {
            println!(
                "  {:?} {} {:?} {:?}",
                h.at, h.iterations, h.spread, h.quality
            );
        }
    }
}
