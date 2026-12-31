// SPDX-License-Identifier: AGPL-3.0-or-later
//! Motions with closed answers. Units: mm, N, s, t.

use super::super::test_parts::*;
use super::super::{Creep, Ending, Follow, Hardening, Law, NonlinearError, Stage, Study, Watch};
use super::{run, Motion, MotionOutcome};
use crate::coupling::{Contact, ContactLaw, FaceRef, Model, Point, PointSpring};
use crate::Load;
use std::f64::consts::PI;

const DENSITY: f64 = 7.85e-9;

fn follow(study: &Study, motion: &Motion) -> MotionOutcome {
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
        memory: usize::MAX,
    };
    run(study, motion, &mut watch).unwrap()
}

/// A bar along x, 10 by 10, held at x0 along x and across by symmetry, pulled
/// at x1.
fn bar(length: f64, pull: f64) -> Model {
    let mesh = block([length, 10.0, 10.0], [6, 1, 1], true, straight);
    let mut problem = empty();
    hold(&mut problem, &mesh, "x0", 0, 0.0);
    hold(&mut problem, &mesh, "y0", 1, 0.0);
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    pressure_on(&mut problem, &mesh, "x1", -pull);
    one(mesh, problem)
}

/// The first natural time of a bar held at one end: 4 L / c.
fn period(length: f64) -> f64 {
    4.0 * length / (YOUNG / DENSITY).sqrt()
}

/// A bar let go from its preload swings about zero in its natural time.
#[test]
fn a_bar_let_go_swings() {
    let model = bar(100.0, 100.0);
    let mut study = Study::new(&model, vec![steel()]);
    watch_node(&mut study, [100.0, 0.0, 0.0]);
    let whole = period(100.0);
    let mut motion = Motion::until(whole, vec![DENSITY]);
    // Let go over a tenth of the time, so that few higher modes ring.
    motion.loads = vec![vec![[0.0, 1.0], [0.1 * whole, 0.0]]];
    motion.longest = Some(whole / 80.0);
    let out = follow(&study, &motion);
    assert_eq!(out.outcome.ending, Ending::Complete);
    let at = |p: &super::MotionPoint| out.outcome.history[p.history].watched[0][0];
    let still = 100.0 * 100.0 / YOUNG;
    close(at(&out.points[0]), still, 1e-3, "preload");
    // It passes zero after a quarter, counted from the middle of the change.
    let passed = out.points.windows(2).find(|w| at(&w[1]) < 0.0).unwrap();
    let (a, b) = (at(&passed[0]), at(&passed[1]));
    let zero = passed[0].time + passed[1].step * a / (a - b);
    close(zero, (0.25 + 0.05) * whole, 0.03, "a quarter");
    let least = out.points.iter().map(at).fold(0.0, f64::min);
    // Its end moves evenly between the turning points, 4 times the way at rest
    // in a period. Let go over a time, that is a mean over this time: the
    // point is rounded by a quarter of the time times the speed.
    let rounded = 1.0 - 0.25 * 0.1 * 4.0;
    println!("other side {least}, lost {}", out.lost());
    close(least, -rounded * still, 0.05, "the other side");
    assert!(out.lost() < 0.02, "{}", out.lost());
}

/// A load that comes at once stretches a bar twice as far as at rest.
#[test]
fn a_sudden_load_counts_twice() {
    let model = bar(100.0, 50.0);
    let mut study = Study::new(&model, vec![steel()]);
    study.stages.clear();
    watch_node(&mut study, [100.0, 0.0, 0.0]);
    let mut motion = Motion::until(0.75 * period(100.0), vec![DENSITY]);
    motion.loads = vec![vec![[0.0, 1.0]]];
    motion.longest = Some(period(100.0) / 200.0);
    let out = follow(&study, &motion);
    let most = (out.points.iter())
        .map(|p| out.outcome.history[p.history].watched[0][0])
        .fold(0.0, f64::max);
    println!("most {most}, lost {}", out.lost());
    close(most, 2.0 * 50.0 * 100.0 / YOUNG, 0.03, "twice");
    assert!(out.lost().abs() < 0.03, "{}", out.lost());
}

/// The balance has the largest error of the whole run with its time.
#[test]
fn the_balance_covers_the_whole_run() {
    let model = bar(100.0, 50.0);
    let mut study = Study::new(&model, vec![steel()]);
    study.stages.clear();
    let mut motion = Motion::until(0.5 * period(100.0), vec![DENSITY]);
    motion.loads = vec![vec![[0.0, 1.0]]];
    for large in [true, false] {
        study.large = large;
        let out = follow(&study, &motion);
        let balance = out.balance();
        println!("{balance}");
        let off = |p: &super::MotionPoint| p.work.found() - p.work.given();
        let most = out.points.iter().map(|p| off(p).abs()).fold(0.0, f64::max);
        assert_eq!(balance.off.abs(), most);
        let there = out.points.iter().find(|p| p.time == balance.time);
        assert_eq!(off(there.unwrap()), balance.off);
    }
}

/// The volume of a mesh whose corners have moved.
fn volume(mesh: &kangal_field::Mesh, moved: &[f64]) -> f64 {
    let at = |n: u32| {
        let n = n as usize;
        [0, 1, 2].map(|k| mesh.nodes[n][k] + moved[3 * n + k])
    };
    let block = &mesh.blocks[0];
    let one = |e: usize| {
        let own = block.element(e);
        let [o, a, b, c] = [0, 1, 2, 3].map(|i| at(own[i]));
        let d = |p: [f64; 3]| [0, 1, 2].map(|k| p[k] - o[k]);
        super::super::tensor::det(&[d(a), d(b), d(c)]) / 6.0
    };
    (0..block.len()).map(one).sum()
}

/// A constant pressure on all faces that follows them: its work is the
/// pressure times the volume lost, whatever the way. The balance shows steps
/// that are far too long, though the force itself depends on the error.
#[test]
fn the_balance_judges_a_following_pressure() {
    const PRESSURE: f64 = 2000.0;
    let mesh = block([10.0; 3], [2; 3], false, straight);
    let mut problem = empty();
    for side in ["x0", "x1", "y0", "y1", "z0", "z1"] {
        pressure_on(&mut problem, &mesh, side, PRESSURE);
    }
    let model = one(mesh, problem);
    let mut study = Study::new(&model, vec![steel()]);
    study.stages.clear();
    study.large = true;
    // A wave crosses the block in 2e-6 s.
    let mut motion = Motion::until(6e-6, vec![DENSITY]);
    motion.loads = vec![vec![[0.0, 1.0]]];
    motion.longest = Some(2e-8);
    let out = follow(&study, &motion);
    println!("{}", out.balance());
    assert!(out.lost() < 0.01, "{}", out.balance());
    let mesh = &out.outcome.meshes[0];
    let kept = &out.outcome.kept;
    let end = &kept[kept.len() - 1].bodies[0].displacement;
    let lost = volume(mesh, &vec![0.0; end.len()]) - volume(mesh, end);
    let work = out.points[out.points.len() - 1].work.loads;
    close(work, PRESSURE * lost, 0.01, "the work of the pressure");
    // No look at the error, and steps of 25 times what it swings in.
    let mut motion = Motion {
        end: 1e-3,
        ..motion
    };
    motion.longest = Some(1e-4);
    motion.error = 1e9;
    let out = follow(&study, &motion);
    println!("{}", out.balance());
    assert!(out.lost() > 0.05, "{}", out.balance());
}

/// A free block keeps its speed, and a force gives it `F t / m`.
#[test]
fn a_free_block_is_pushed() {
    let mesh = block([10.0; 3], [2; 3], false, straight);
    let mut problem = empty();
    force_on(&mut problem, &mesh, "z0", [0.0, 0.0, 5.0]);
    let model = one(mesh, problem);
    for large in [false, true] {
        let mut study = Study::new(&model, vec![steel()]);
        study.stages.clear();
        study.large = large;
        let mut motion = Motion::until(1e-3, vec![DENSITY]);
        motion.loads = vec![vec![[0.0, 1.0]]];
        motion.velocities = vec![[100.0, 0.0, 0.0]];
        let out = follow(&study, &motion);
        let last = &out.points[out.points.len() - 1];
        let mass = DENSITY * 1000.0;
        close(last.momentum[0], 100.0 * mass, 1e-6, "kept");
        close(last.momentum[2], 5.0 * 1e-3, 1e-3, "given");
        close(
            last.work.loads,
            last.momentum[2].powi(2) / (2.0 * mass),
            0.02,
            "work",
        );
    }
}

/// A pendulum of steel swings through a large angle: the energy of its height
/// turns into speed.
#[test]
fn a_pendulum_turns_far() {
    let mesh = block([100.0, 5.0, 5.0], [5, 1, 1], true, straight);
    let mut problem = empty();
    let edge: Vec<u32> = (0..mesh.nodes.len() as u32)
        .filter(|&n| mesh.nodes[n as usize][0] < 1e-9 && mesh.nodes[n as usize][2] < 1e-9)
        .collect();
    for &n in &edge {
        (0..3).for_each(|k| pin(&mut problem, n, k));
    }
    // Its weight, 1000 times that on earth, as a force on the nodes.
    let gravity = 9.81e6;
    for e in 0..mesh.blocks[0].len() {
        let mass = crate::element_mass(&mesh, e).unwrap();
        for (row, &node) in mass.chunks_exact(10).zip(mesh.blocks[0].element(e)) {
            let weight = DENSITY * gravity * row.iter().sum::<f64>();
            let force = [0.0, 0.0, -weight];
            problem.loads.push(Load::Nodal { node, force });
        }
    }
    let model = one(mesh, problem);
    let mut study = Study::new(&model, vec![steel()]);
    study.stages.clear();
    study.large = true;
    watch_node(&mut study, [100.0, 0.0, 0.0]);
    // From level to hanging: 1.854 sqrt(2 L / 3 g).
    let down = 1.854_07 * (2.0 * 100.0 / (3.0 * gravity)).sqrt();
    let mut motion = Motion::until(1.3 * down, vec![DENSITY]);
    motion.loads = vec![vec![[0.0, 1.0]]];
    // A turn through a large angle in the usual steps, about a sixth of a
    // radian each, loses about 1 %.
    motion.error = 1e-4;
    let out = follow(&study, &motion);
    assert_eq!(out.outcome.ending, Ending::Complete);
    // It passes the middle when its end has come 100 mm to the side.
    let at = |p: &super::MotionPoint| out.outcome.history[p.history].watched[0][0];
    let passed = out.points.windows(2).find(|w| at(&w[1]) < -100.0).unwrap();
    let (a, b) = (at(&passed[0]) + 100.0, at(&passed[1]) + 100.0);
    let time = passed[0].time + passed[1].step * a / (a - b);
    println!("{} steps, lost {}", out.points.len(), out.lost());
    close(time, down, 0.02, "hanging");
    let speed = passed[1].watched[0][0].abs();
    close(speed, (3.0 * gravity * 100.0).sqrt(), 0.03, "speed");
    assert!(out.lost() < 0.01, "{}", out.lost());
}

/// A bar pulled over its yield stress at once keeps a plastic strain, and the
/// books balance.
#[test]
fn a_blow_leaves_plastic_strain() {
    let model = bar(100.0, 200.0);
    let mut study = Study::new(
        &model,
        vec![metal(Hardening::bilinear(YIELD, 20_000.0, YOUNG))],
    );
    study.stages = vec![Stage::all("Pull", 1, 1.0)];
    let whole = period(100.0);
    let mut motion = Motion::until(2.0 * whole, vec![DENSITY]);
    motion.loads = vec![vec![
        [0.0, 1.0],
        [0.0, 2.0],
        [0.6 * whole, 2.0],
        [0.7 * whole, 0.0],
    ]];
    motion.longest = Some(whole / 60.0);
    motion.damping = 0.5 * PI / whole;
    let out = follow(&study, &motion);
    assert_eq!(out.outcome.ending, Ending::Complete);
    let work = out.points[out.points.len() - 1].work;
    assert!(
        out.points[0].work.plastic == 0.0 && work.plastic > 0.0,
        "{work:?}"
    );
    assert!(work.damping > 0.0);
    assert!(out.lost() < 0.03, "{}", out.lost());
}

/// A support that moves evenly takes a free bar along.
#[test]
fn a_support_that_moves_takes_the_bar_along() {
    let mesh = block([100.0, 10.0, 10.0], [6, 1, 1], true, straight);
    let mut problem = empty();
    hold(&mut problem, &mesh, "x0", 0, 1.0);
    hold(&mut problem, &mesh, "y0", 1, 0.0);
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    let model = one(mesh, problem);
    let mut study = Study::new(&model, vec![steel()]);
    study.stages.clear();
    let whole = period(100.0);
    let mut motion = Motion::until(0.4 * whole, vec![DENSITY]);
    // 1000 mm/s.
    motion.moved = vec![[0.0, 0.0], [1.0, 1000.0]];
    motion.longest = Some(whole / 200.0);
    let out = follow(&study, &motion);
    // The front has not come back yet: rho c v A pushes for 2 L / c.
    let c = (YOUNG / DENSITY).sqrt();
    let push = DENSITY * c * 1000.0 * 100.0;
    let last = &out.points[out.points.len() - 1];
    println!("lost {}", out.lost());
    close(last.momentum[0], push * last.time, 0.03, "momentum");
    let given = last.work.start + last.work.loads;
    close(given, push * 1000.0 * last.time, 0.03, "work");
    assert!(out.lost().abs() < 0.03, "{}", out.lost());
}

/// What only a static case can do is said, not left out.
#[test]
fn what_a_motion_cannot_do_is_refused() {
    let motion = Motion::until(1e-3, vec![DENSITY]);
    let refused = |study: &Study, motion: &Motion, word: &str| {
        let mut watch = Watch {
            progress: &mut |_| true,
            stopped: &|| false,
            memory: usize::MAX,
        };
        match run(study, motion, &mut watch) {
            Err(NonlinearError::NotYet(what)) => assert!(what.contains(word), "{what}"),
            Err(e) => panic!("{word}: {e}"),
            Ok(_) => panic!("{word} was taken"),
        }
    };
    let model = bar(100.0, 100.0);
    let mut study = Study::new(&model, vec![steel()]);
    let how = Follow {
        down_to: 0.5,
        steps: 5,
        largest: 1.0,
    };
    study.stages = vec![Stage::all("Pull", 1, 1.0).following(how)];
    refused(&study, &motion, "beyond the largest load");
    let creeping = Law::Creeping {
        young: YOUNG,
        poisson: POISSON,
        hardening: None,
        creep: Creep::steady(1e-12, 4.0),
    };
    refused(&Study::new(&model, vec![creeping]), &motion, "creep");

    let mut sprung = bar(100.0, 100.0);
    let end = sprung.point(Point::new("End", [100.0, 5.0, 5.0]));
    sprung.springs.push(PointSpring {
        name: "Spring".into(),
        from: end,
        to: None,
        stiffness: [1.0; 6],
    });
    refused(&Study::new(&sprung, vec![steel()]), &motion, "springs");

    let mut pair = bar(100.0, 100.0);
    let next = block([10.0; 3], [1; 3], true, |p| [p[0] + 100.0, p[1], p[2]]);
    let next = pair.body("Next", next, empty());
    let (first, second) = (FaceRef::new(0, "x1"), FaceRef::new(next, "x0"));
    let seat = Contact::new("Seat", first, second, ContactLaw::Smooth);
    pair.contacts.push(seat);
    let two = Motion::until(1e-3, vec![DENSITY; 2]);
    refused(&Study::new(&pair, vec![steel(), steel()]), &two, "part");
}
