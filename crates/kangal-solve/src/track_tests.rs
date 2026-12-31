// SPDX-License-Identifier: AGPL-3.0-or-later
//! Round curves, whose places are known: a point led along one, a disc that
//! rolls round another, and the derivatives against differences.

use super::*;
use crate::joint::{Along, Coordinate, Linked};
use crate::rigid::{rotation, Relation, RigidOptions};
use std::f64::consts::TAU;

const Z: V3 = [0.0, 0.0, 1.0];
const O: V3 = [0.0; 3];

/// A circle about the origin of its body, left-handed for a radius below 0.
#[derive(Debug)]
struct Round(f64);

impl Track for Round {
    fn at(&self, s: f64) -> Spot {
        let r = self.0.abs();
        let (sin, cos) = (s / self.0).sin_cos();
        let way = self.0.signum();
        Spot {
            point: [r * cos, r * sin, 0.0],
            tangent: [-way * sin, way * cos, 0.0],
            bend: [-cos / r, -sin / r, 0.0],
        }
    }
    fn length(&self) -> f64 {
        TAU * self.0.abs()
    }
    fn closed(&self) -> bool {
        true
    }
}

fn at(t: V3, turn: f64) -> Pose {
    Pose {
        rot: rotation(scale(Z, turn)),
        t,
    }
}

fn poses(r: &Rigid) -> Vec<Pose> {
    r.bodies.iter().map(|b| b.pose).collect()
}

fn turn(a: usize, b: usize) -> Coordinate {
    Coordinate {
        along: Along::Turn,
        a: (a, O),
        axis: Z,
        b: (b, O),
        zero: ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
        near: 0.0,
    }
}

/// A disc of 10 that rolls round one of 30, its middle on an arm that is
/// driven (methods, Q53): 4 turns a round, and it is back at its place. With
/// the curves of the two discs run against each other as well.
#[test]
fn a_disc_rolls_round_another_four_times() {
    for radius in [10.0, -10.0] {
        let mut r = Rigid::new();
        let ground = r.body(Pose::IDENTITY, true);
        let arm = r.body(Pose::IDENTITY, false);
        // Too far out: the touching brings it in.
        let disc = r.body(at([41.0, 0.0, 0.0], 0.0), false);
        let z = |a: usize, b: usize| Relation::Parallel {
            a: (a, Z),
            b: (b, Z),
            sign: Some(1.0),
        };
        r.relate(
            Relation::PointPoint {
                a: (arm, O),
                b: (ground, O),
            },
            0,
        );
        r.relate(z(arm, ground), 1);
        r.relate(z(disc, ground), 2);
        // The middle of the disc on the line of the arm.
        let line = (arm, O, [1.0, 0.0, 0.0]);
        r.relate(
            Relation::PointLine {
                a: (disc, O),
                b: line,
            },
            3,
        );
        let tracks: [Arc<dyn Track>; 2] = [Arc::new(Round(radius)), Arc::new(Round(30.0))];
        let k = Touching::new([disc, ground], tracks, Z, &poses(&r)).unwrap();
        r.curves.touching.push(k);
        r.relate(Relation::Curved(Curved::Touch(0)), 4);
        let o = RigidOptions::default();
        assert!(r.solve(&o).converged);
        assert!((r.bodies[disc].pose.t[0] - 40.0).abs() < 1e-8);
        assert_eq!(r.freedom(&o), 2, "the arm, and the disc about its middle");
        let start = r.curves.touching[0].rolled(&poses(&r));
        r.relate(Relation::Curved(Curved::Roll(0, start)), 5);
        assert_eq!(r.freedom(&o), 1);
        r.relate(Relation::Linked(Linked::held(turn(ground, arm), 0.0)), 6);
        let drive = r.relations.len() - 1;
        let first = r.bodies[disc].pose;
        let mut spun = turn(ground, disc);
        for step in 1..=120 {
            let to = TAU * f64::from(step) / 120.0;
            let done = r.follow(&[(drive, to)], 1.0, &mut None, &o);
            assert!((done.reached - 1.0).abs() < 1e-12, "{step}");
            spun.near = spun.value(&poses(&r));
        }
        assert!((spun.near / TAU - 4.0).abs() < 1e-7, "{}", spun.near / TAU);
        let last = r.bodies[disc].pose;
        assert!(norm_of(sub(last.t, first.t)) < 1e-7);
        assert!(norm_of(last.turned_from(&first)) < 1e-6);
    }
}

fn norm_of(v: V3) -> f64 {
    dot(v, v).sqrt()
}

/// A point led along a circle of 50 by its length: a quarter of the way round
/// it is at the top, and goes as fast as the length grows.
#[test]
fn a_point_is_led_along_a_curve_by_its_length() {
    let mut r = Rigid::new();
    let ground = r.body(at([3.0, 4.0, 0.0], 0.0), true);
    let pin = r.body(at([54.0, 5.0, 1.0], 0.3), false);
    let on = OnTrack::new((pin, O), ground, Arc::new(Round(50.0)), &poses(&r));
    r.curves.on.push(on);
    r.relate(Relation::Curved(Curved::On(0)), 0);
    let o = RigidOptions::default();
    assert!(r.solve(&o).converged);
    assert_eq!(r.freedom(&o), 4, "along it, and three turns");
    r.remember();
    let now = r.curves.on[0].value(&poses(&r));
    r.relate(Relation::Curved(Curved::At(0, now)), 1);
    let quarter = 50.0 * TAU / 4.0;
    let done = r.follow(&[(1, quarter)], 0.05, &mut None, &o);
    assert!((done.reached - 1.0).abs() < 1e-12);
    let p = r.bodies[pin].pose.t;
    assert!(norm_of(sub(p, [3.0, 54.0, 0.0])) < 1e-7, "{p:?}");
    // Two rounds on the length has not been wound back.
    r.follow(&[(1, quarter + 2.0 * 50.0 * TAU)], 0.01, &mut None, &o);
    let s = r.curves.on[0].value(&poses(&r));
    assert!((s - 2.25 * 50.0 * TAU).abs() < 1e-7, "{s}");
    // The turns are free: held, the rates are told.
    let held = Relation::PointPoint {
        a: (pin, O),
        b: (pin, O),
    };
    assert_eq!(held.bodies(), Some([pin, pin]));
    r.relate(
        Relation::Parallel {
            a: (pin, Z),
            b: (ground, Z),
            sign: None,
        },
        2,
    );
    r.solve(&o);
    r.relate(Relation::Linked(Linked::held(turn(ground, pin), 0.0)), 3);
    r.solve(&o);
    let rates = r.rates(&[(1, 2.0)], &o).unwrap();
    let on = &r.curves.on[0];
    assert!((on.rate(&poses(&r), &rates) - 2.0).abs() < 1e-7);
}

/// Where the relations hold, their rows are how the residuals change with
/// small motions of either body.
#[test]
fn rows_are_the_change_of_the_residuals() {
    let discs = [at([24.0, 32.0, 0.0], 0.4), at(O, -0.7)];
    let tracks: [Arc<dyn Track>; 2] = [Arc::new(Round(10.0)), Arc::new(Round(30.0))];
    let touching = Touching::new([0, 1], tracks, Z, &discs).unwrap();
    let c = touching.contact(&discs).unwrap();
    assert!(norm_of(c.apart) < 1e-9);
    // The point of the first disc that is at the contact.
    let q = discs[1].point(touching.tracks[1].at(c.at[1]).point);
    let on = OnTrack::new(
        (0, discs[0].local(q)),
        1,
        touching.tracks[1].clone(),
        &discs,
    );
    let (rolled, s) = (touching.rolled(&discs), on.value(&discs));
    let curves = Curves {
        on: vec![on],
        touching: vec![touching],
    };
    for r in [
        Curved::On(0),
        Curved::At(0, s),
        Curved::Touch(0),
        Curved::Roll(0, rolled),
    ] {
        let mut rows = Vec::new();
        r.rows(&curves, &discs, r.basis(&curves, &discs), &mut rows);
        assert_eq!(rows.len(), r.count());
        let values = |p: &[Pose]| {
            let mut out = Vec::new();
            r.residuals(&curves, p, r.basis(&curves, &discs), &mut |v| out.push(v));
            out
        };
        assert!(values(&discs).iter().all(|v| v.abs() < 1e-8), "{r:?}");
        // In the plane; out of it these curves say nothing or are not told.
        for body in 0..2 {
            for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], Z] {
                let turns = axis == Z;
                let h = 1e-5;
                let moved = |h: f64| {
                    let mut p = discs.to_vec();
                    p[body] = match turns {
                        true => Pose {
                            rot: crate::rigid::matmul(&rotation(scale(Z, h)), &p[body].rot),
                            t: p[body].t,
                        },
                        false => Pose {
                            t: add(p[body].t, scale(axis, h)),
                            ..p[body]
                        },
                    };
                    values(&p)
                };
                let (plus, minus) = (moved(h), moved(-h));
                for (i, row) in rows.iter().enumerate() {
                    let told: f64 = (row.iter().filter(|k| k.0 == body))
                        .map(|k| dot(if turns { k.2 } else { k.1 }, axis))
                        .sum();
                    let is = (plus[i] - minus[i]) / (2.0 * h);
                    assert!(
                        (told - is).abs() < 1e-5,
                        "{r:?} {body} {axis:?} {told} {is}"
                    );
                }
            }
        }
    }
}

/// Curves without one place where they touch are refused.
#[test]
fn what_never_touches_at_one_place_is_refused() {
    let same: [Arc<dyn Track>; 2] = [Arc::new(Round(10.0)), Arc::new(Round(10.0))];
    let there = [Pose::IDENTITY, Pose::IDENTITY];
    assert!(Touching::new([0, 1], same, Z, &there).is_none());
}
