// SPDX-License-Identifier: AGPL-3.0-or-later
//! Linkages and gears driven in steps (docs/design/kinematics.md): the
//! positions against closed formulas, over whole turns.

use kangal_solve::joint::{Along, Coordinate, Linked};
use kangal_solve::rigid::{Pose, Relation, Rigid, RigidOptions, V3};
use std::f64::consts::{PI, TAU};

const X: V3 = [1.0, 0.0, 0.0];
const Z: V3 = [0.0, 0.0, 1.0];
const O: V3 = [0.0; 3];

fn options() -> RigidOptions {
    RigidOptions {
        tolerance: 1e-10,
        max_iterations: 100,
        length: 100.0,
    }
}

fn at(t: V3) -> Pose {
    Pose {
        t,
        ..Pose::IDENTITY
    }
}

/// A revolute joint about z: point `p` of `a` on point `q` of `b`; the
/// angle of `b` relative to `a`.
fn revolute(s: &mut Rigid, (a, p): (usize, V3), (b, q): (usize, V3)) -> Coordinate {
    s.relate(
        Relation::Parallel {
            a: (a, Z),
            b: (b, Z),
            sign: None,
        },
        0,
    );
    s.relate(
        Relation::PointPoint {
            a: (a, p),
            b: (b, q),
        },
        0,
    );
    Coordinate {
        along: Along::Turn,
        a: (a, p),
        axis: Z,
        b: (b, q),
        zero: (X, X),
        near: 0.0,
    }
}

fn drive(s: &mut Rigid, c: Coordinate) -> usize {
    s.relate(Relation::Linked(Linked::held(c, 0.0)), 1);
    s.relations.len() - 1
}

#[test]
fn a_slider_crank_follows_its_closed_formula_over_two_turns() {
    let (r, l) = (30.0, 100.0);
    let mut s = Rigid::new();
    let frame = s.body(Pose::IDENTITY, true);
    let crank = s.body(Pose::IDENTITY, false);
    let rod = s.body(at([r, 0.0, 0.0]), false);
    let piston = s.body(at([r + l, 0.0, 0.0]), false);
    let turn = revolute(&mut s, (frame, O), (crank, O));
    revolute(&mut s, (crank, [r, 0.0, 0.0]), (rod, O));
    revolute(&mut s, (rod, [l, 0.0, 0.0]), (piston, O));
    // The piston in its bore along x, kept from turning by its pin.
    s.relate(
        Relation::PointLine {
            a: (piston, O),
            b: (frame, O, X),
        },
        0,
    );
    s.relate(
        Relation::Parallel {
            a: (piston, X),
            b: (frame, X),
            sign: None,
        },
        0,
    );
    assert_eq!(s.freedom(&options()), 1);
    let command = drive(&mut s, turn);
    assert_eq!(s.freedom(&options()), 0);
    let mut last = None;
    for k in 1..=48 {
        let phi = TAU * f64::from(k) / 24.0;
        let done = s.follow(&[(command, phi)], 0.25, &mut last, &options());
        assert_eq!(done.reached, 1.0, "at {phi}");
        let x = r * phi.cos() + (l * l - (r * phi.sin()).powi(2)).sqrt();
        assert!((s.bodies[piston].pose.t[0] - x).abs() < 1e-7, "at {phi}");
    }
}

#[test]
fn a_parallelogram_passes_the_position_where_its_cranks_are_in_line() {
    let (crank_length, base) = (40.0, 100.0);
    let mut s = Rigid::new();
    let frame = s.body(Pose::IDENTITY, true);
    let one = s.body(Pose::IDENTITY, false);
    let two = s.body(at([base, 0.0, 0.0]), false);
    let rod = s.body(at([crank_length, 0.0, 0.0]), false);
    let turn = revolute(&mut s, (frame, O), (one, O));
    revolute(&mut s, (frame, [base, 0.0, 0.0]), (two, O));
    revolute(&mut s, (one, [crank_length, 0.0, 0.0]), (rod, O));
    revolute(
        &mut s,
        (rod, [base, 0.0, 0.0]),
        (two, [crank_length, 0.0, 0.0]),
    );
    // Away from the line first: there it could go either way.
    let command = drive(&mut s, turn);
    let c = PI / 3.0;
    let turned = |t: V3| Pose {
        rot: kangal_solve::rigid::rotation([0.0, 0.0, c]),
        t,
    };
    s.bodies[one].pose = turned(O);
    s.bodies[two].pose = turned([base, 0.0, 0.0]);
    s.bodies[rod].pose = at([crank_length * c.cos(), crank_length * c.sin(), 0.0]);
    s.remember();
    if let Relation::Linked(l) = &mut s.relations[command].0 {
        l.value = c;
    }
    let mut last = None;
    for k in 1..=36 {
        let phi = c + TAU * f64::from(k) / 18.0;
        let done = s.follow(&[(command, phi)], 0.25, &mut last, &options());
        assert_eq!(done.reached, 1.0, "at {phi}");
        let d = s.bodies[rod].pose.direction(X);
        assert!(
            (d[0] - 1.0).abs() < 1e-6,
            "the rod stays level at {phi}: {d:?}"
        );
    }
}

#[test]
fn a_linkage_that_cannot_go_round_stops_at_its_last_position() {
    // A crank of 60 that cannot pass a rod of 50 on a base of 100: the
    // point must stay within 50 of (100, 0): cos >= 0.925.
    let mut s = Rigid::new();
    let frame = s.body(Pose::IDENTITY, true);
    let crank = s.body(Pose::IDENTITY, false);
    let rod = s.body(at([60.0, 0.0, 0.0]), false);
    let block = s.body(at([110.0, 0.0, 0.0]), false);
    let turn = revolute(&mut s, (frame, O), (crank, O));
    revolute(&mut s, (crank, [60.0, 0.0, 0.0]), (rod, O));
    // The block turns about (100, 0) with an arm of 10.
    revolute(&mut s, (rod, [50.0, 0.0, 0.0]), (block, O));
    revolute(
        &mut s,
        (frame, [100.0, 0.0, 0.0]),
        (block, [-10.0, 0.0, 0.0]),
    );
    let command = drive(&mut s, turn);
    let done = s.follow(&[(command, PI)], 0.05, &mut None, &options());
    // The furthest: the point 60 from the origin and 60 from (100, 0).
    let limit = (50.0f64 / 60.0).acos();
    assert!(done.reached < 1.0);
    let phi = done.reached * PI;
    assert!(
        phi <= limit + 1e-6 && phi > limit - 0.02,
        "{phi} of {limit}"
    );
}

#[test]
fn a_gear_pair_keeps_its_ratio_over_five_turns() {
    // 20 and 50 teeth in mesh: the wheel turns back 2/5 as fast.
    let mut s = Rigid::new();
    let frame = s.body(Pose::IDENTITY, true);
    let pinion = s.body(Pose::IDENTITY, false);
    let wheel = s.body(at([70.0, 0.0, 0.0]), false);
    let a = revolute(&mut s, (frame, O), (pinion, O));
    let b = revolute(&mut s, (frame, [70.0, 0.0, 0.0]), (wheel, O));
    s.relate(
        Relation::Linked(Linked {
            first: a,
            second: Some((b, 50.0 / 20.0)),
            value: 0.0,
        }),
        0,
    );
    let command = drive(&mut s, a);
    assert_eq!(s.freedom(&options()), 0);
    let done = s.follow(&[(command, 5.0 * TAU)], 0.005, &mut None, &options());
    assert_eq!(done.reached, 1.0);
    // Five turns of the pinion are two of the wheel, all counted.
    let poses: Vec<Pose> = s.bodies.iter().map(|b| b.pose).collect();
    let Relation::Linked(l) = s.relations[command - 1].0 else {
        panic!("a gear");
    };
    let (wheel_joint, _) = l.second.expect("two joints");
    assert!((wheel_joint.value(&poses) + 2.0 * TAU).abs() < 1e-8);
    assert!((s.bodies[wheel].pose.direction(X)[0] - 1.0).abs() < 1e-8);
}

#[test]
fn a_rotor_on_an_eccentric_keeps_its_tips_on_the_epitrochoid() {
    // Rotary engine: eccentricity e, tips at R; the fixed gear has 2/3 of
    // the teeth of the ring gear in the rotor.
    let (e, big) = (15.0, 105.0);
    let mut s = Rigid::new();
    let housing = s.body(Pose::IDENTITY, true);
    let shaft = s.body(Pose::IDENTITY, false);
    let rotor = s.body(at([e, 0.0, 0.0]), false);
    let main = revolute(&mut s, (housing, O), (shaft, O));
    let lobe = revolute(&mut s, (shaft, [e, 0.0, 0.0]), (rotor, O));
    // Seen from the shaft the housing turns by -main; internal: the rotor
    // the same way, 2/3 as fast: lobe = -2/3 main.
    s.relate(
        Relation::Linked(Linked {
            first: main,
            second: Some((lobe, 1.5)),
            value: 0.0,
        }),
        0,
    );
    let command = drive(&mut s, main);
    assert_eq!(s.freedom(&options()), 0);
    let mut last = None;
    for k in 1..=36 {
        let phi = TAU * f64::from(k) / 36.0;
        let done = s.follow(&[(command, phi)], 1.0, &mut last, &options());
        assert_eq!(done.reached, 1.0);
        for tip in 0..3 {
            let a = TAU * f64::from(tip) / 3.0;
            let p = s.bodies[rotor]
                .pose
                .point([big * a.cos(), big * a.sin(), 0.0]);
            let t = phi / 3.0 + a;
            let want = [
                e * (3.0 * t).cos() + big * t.cos(),
                e * (3.0 * t).sin() + big * t.sin(),
            ];
            assert!((p[0] - want[0]).hypot(p[1] - want[1]) < 1e-7, "at {phi}");
        }
    }
    let d = s.bodies[rotor].pose.direction(X);
    assert!(
        (d[1].atan2(d[0]) - TAU / 3.0).abs() < 1e-9,
        "a third of a turn"
    );
}
