// SPDX-License-Identifier: AGPL-3.0-or-later
//! Speeds and accelerations against numbers worked out apart (methods, Q18): a
//! crank of 45 with a rod of 160 whose slide runs 12 above its axis, driven by
//! the crank or by the slide, and two shafts with a universal joint.

use super::{rates, Probe};
use crate::asm_constraint::{options, pose_of};
use glam::DVec3;
use kangal_kernel::transform::Transform;
use kangal_solve::joint::{Along, Coordinate, Linked};
use kangal_solve::rigid::{Pose, Relation, Rigid, V3};
use std::f64::consts::TAU;

const X: V3 = [1.0, 0.0, 0.0];
const Y: V3 = [0.0, 1.0, 0.0];
const Z: V3 = [0.0, 0.0, 1.0];
const CRANK: f64 = 45.0;
const ROD: f64 = 160.0;

fn turned(angle: f64, to: DVec3) -> Pose {
    let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, angle).unwrap();
    pose_of(&turn.then(&Transform::translation(to)))
}

fn parallel(a: usize, b: usize, d: V3) -> Relation {
    Relation::Parallel {
        a: (a, d),
        b: (b, d),
        sign: Some(1.0),
    }
}

/// A turn about `axis` through the origins of bodies `a` and `b`.
fn turn(a: usize, b: usize, axis: V3, zero: V3, near: f64) -> Coordinate {
    Coordinate {
        along: Along::Turn,
        a: (a, [0.0; 3]),
        axis,
        b: (b, [0.0; 3]),
        zero: (zero, zero),
        near,
    }
}

/// Ground, crank at `phi`, rod and slide; the last relation holds `driven`.
fn linkage(phi: f64, beside: f64, by_slide: bool) -> (Rigid, Coordinate) {
    let pin = DVec3::new(CRANK * phi.cos(), CRANK * phi.sin(), 0.0);
    let lean = ((beside - pin.y) / ROD).asin();
    let end = DVec3::new(pin.x + ROD * lean.cos(), beside, 0.0);
    let mut r = Rigid::new();
    r.body(Pose::IDENTITY, true);
    r.body(turned(phi, DVec3::ZERO), false);
    r.body(turned(lean, pin), false);
    r.body(turned(0.0, end), false);
    for (a, at, b) in [(0, 0.0, 1), (1, CRANK, 2), (2, ROD, 3)] {
        let (at, to) = ((a, [at, 0.0, 0.0]), (b, [0.0; 3]));
        r.relate(Relation::PointPoint { a: at, b: to }, 0);
        r.relate(parallel(a, b, Z), 0);
    }
    let line = (0, [0.0, beside, 0.0], X);
    r.relate(
        Relation::PointLine {
            a: (3, [0.0; 3]),
            b: line,
        },
        0,
    );
    r.relate(parallel(3, 0, X), 0);
    r.relate(parallel(3, 0, Z), 0);
    let angle = turn(0, 1, Z, X, phi);
    let driven = match by_slide {
        true => Coordinate {
            along: Along::Slide,
            ..turn(0, 3, X, Y, 0.0)
        },
        false => angle,
    };
    let poses: Vec<Pose> = r.bodies.iter().map(|b| b.pose).collect();
    let held = Linked::held(driven, driven.value(&poses));
    r.relate(Relation::Linked(held), 0);
    (r, angle)
}

fn read(r: &Rigid, probe: Probe, rate: [f64; 2]) -> [DVec3; 2] {
    rates(r, &probe, &[(r.relations.len() - 1, rate)]).expect("the joints tell it")
}

#[track_caller]
fn near(is: f64, want: f64, by: f64) {
    assert!((is - want).abs() <= by * want.abs(), "{is} is not {want}");
}

#[test]
fn a_slide_beside_the_crank_and_a_point_of_the_rod() {
    let even = [TAU / 0.4, 0.0];
    let slide = Probe::Point(3, DVec3::ZERO);
    let on_rod = Probe::Point(2, DVec3::X * 60.0);
    // Crank, place, speed mm/s, acceleration m/s2.
    for (at, x, speed, bend) in [
        (0.0, 204.549365, 53.164111, -14.252645),
        (40.0, 193.574261, -511.963442, -9.610110),
        (90.0, 156.559893, -706.858347, 2.340376),
        (300.0, 174.163913, 730.937611, -3.236636),
    ] {
        let (r, _) = linkage(f64::to_radians(at), 12.0, false);
        near(r.bodies[3].pose.t[0], x, 1e-8);
        let [v, a] = read(&r, slide.clone(), even);
        near(v.x, speed, 1e-6);
        near(a.x, 1e3 * bend, 1e-5);
    }
    // Of a point that goes along a bend the acceleration has a part across it.
    for (at, speed, bend) in [
        (0.0, 442.236077, 12.284307),
        (40.0, 584.014196, 9.972989),
        (90.0, 706.858347, 6.994843),
    ] {
        let (r, _) = linkage(f64::to_radians(at), 12.0, false);
        let [v, a] = read(&r, on_rod.clone(), even);
        near(v.length(), speed, 1e-6);
        near(a.length(), 1e3 * bend, 1e-5);
    }
}

/// The crank goes by 150 deg t + 40 deg t^2, at 1.2 s: what the law itself
/// speeds up by counts too.
#[test]
fn a_law_that_speeds_up() {
    let t = 1.2_f64;
    let (r, _) = linkage((150.0 * t + 40.0 * t * t).to_radians(), 12.0, false);
    let rate = [(150.0 + 80.0 * t).to_radians(), 80f64.to_radians()];
    near(rate[0] * 60.0 / TAU, 41.0, 1e-12);
    let slide = Probe::Point(3, DVec3::ZERO);
    let [v, a] = read(&r, slide.clone(), rate);
    near(r.bodies[3].pose.t[0], 127.876361, 1e-8);
    near(v.x.abs(), 129.077272, 1e-6);
    near(a.x.abs(), 638.710, 1e-5);
    let [_, without] = read(&r, slide, [rate[0], 0.0]);
    near(without.x.abs(), 596.733, 1e-5);
}

/// The slide drives: 205 to 150 in one second. In line nothing is told, and
/// just beside it the crank is quick.
#[test]
fn a_crank_driven_by_its_slide() {
    for (x, angle, turns, bend, by) in [
        (204.9, 3.375323, 154.774202, 4450.960, 1e-3),
        (200.0, 24.146848, 22.673219, 12.090858, 1e-5),
        (180.0, 56.992208, 12.022301, 0.705589, 1e-5),
        (150.0, 94.567277, 11.988247, 0.596955, 1e-5),
    ] {
        let phi = ((CRANK * CRANK + x * x - ROD * ROD) / (2.0 * CRANK * x)).acos();
        near(phi.to_degrees(), angle, 1e-6);
        let (r, crank) = linkage(phi, 0.0, true);
        let [v, a] = read(&r, Probe::Joint(crank, 1.0), [-55.0, 0.0]);
        near(v.x.abs() * 60.0 / TAU, turns, 1e-6);
        near(a.x.abs(), bend, by);
    }
    let (r, crank) = linkage(0.0, 0.0, true);
    let driven = [(r.relations.len() - 1, [-55.0, 0.0])];
    assert!(rates(&r, &Probe::Joint(crank, 1.0), &driven).is_none());
}

/// Two shafts that cross at 35 degrees: the second one is slower and quicker
/// than the 60 turns a minute of the first.
#[test]
fn a_universal_joint_does_not_turn_evenly() {
    let (s, c) = 35f64.to_radians().sin_cos();
    let axis = [c, s, 0.0];
    let mut r = Rigid::new();
    r.body(Pose::IDENTITY, true);
    r.body(Pose::IDENTITY, false);
    r.body(Pose::IDENTITY, false);
    for (body, axis) in [(1, X), (2, axis)] {
        let (a, b) = ((0, [0.0; 3]), (body, [0.0; 3]));
        r.relate(Relation::PointPoint { a, b }, 0);
        r.relate(parallel(0, body, axis), 0);
    }
    let cross = Relation::Cosine {
        a: (1, Z),
        b: (2, [-s, c, 0.0]),
        cos: 0.0,
    };
    r.relate(cross, 0);
    r.relate(
        Relation::Linked(Linked::held(turn(0, 1, X, Y, 0.0), 0.0)),
        0,
    );
    let driven = r.relations.len() - 1;
    let (mut least, mut most, mut bend) = (f64::INFINITY, 0.0_f64, 0.0_f64);
    let mut last = None;
    for k in 0..=360 {
        let to = f64::from(k).to_radians();
        assert_eq!(
            r.follow(&[(driven, to)], 1.0, &mut last, &options())
                .reached,
            1.0
        );
        r.remember();
        let out = Probe::Joint(turn(0, 2, axis, Z, to), 1.0);
        let [v, a] = read(&r, out, [TAU, 0.0]);
        let turns = v.x.abs() * 60.0 / TAU;
        (least, most) = (least.min(turns), most.max(turns));
        bend = bend.max(a.x.abs());
    }
    near(least, 49.149123, 1e-6);
    near(most, 73.246475, 1e-6);
    // Read at every degree: the greatest one lies between two of them.
    near(bend, 16.471679, 2e-3);
}
