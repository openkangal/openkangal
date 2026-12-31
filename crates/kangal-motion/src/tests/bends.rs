// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that bend: every speed and gain against differences first, then
//! energy, moment of momentum and a motion known in closed form.

use super::*;
use crate::equation::{Measure, On};
use crate::integrate::Free;
use crate::peaks::Peaks;
use crate::run::Counted;
use crate::state::{Speed, State};
use crate::system::System;
use crate::{sums, BendNode, Bending, Effort, MassPoint, MotionError, Push};
use std::sync::Arc;

/// How the shapes of [`body`] go: the squares of their frequencies.
const SQUARES: [f64; 3] = [4.0, 9.0, 16.0];

/// Six masses on three axes and three shapes: all outwards, two axes against
/// each other, and a shear. None moves the whole or turns it.
fn masses() -> Vec<MassPoint> {
    let (m, far) = (0.5, DVec3::new(1.0, 1.5, 2.0));
    let one = |v: DVec3| v / (2.0 * m * v.length_squared()).sqrt();
    let out = one(DVec3::ONE);
    let against = one(DVec3::new(1.0, -1.0, 0.0));
    let shear = one(DVec3::new(far.y, far.x, 0.0));
    let mut all = Vec::new();
    for axis in 0..3 {
        for side in [1.0, -1.0] {
            let along = DVec3::AXES[axis] * side;
            let across = match axis {
                0 => DVec3::Y * side,
                1 => DVec3::X * side,
                _ => DVec3::ZERO,
            };
            all.push(MassPoint {
                mass: m,
                at: along * far[axis],
                ways: vec![
                    along * out[axis],
                    along * against[axis],
                    across * shear[axis],
                ],
            });
        }
    }
    all
}

/// A table that is the same both ways, of any numbers.
fn table(seed: f64) -> Vec<f64> {
    let of = |k: usize| {
        let (a, b) = ((k / 3).min(k % 3), (k / 3).max(k % 3));
        0.05 * (seed + 2.3 * a as f64 + 5.1 * b as f64).sin()
    };
    (0..9).map(of).collect()
}

fn bending(stiffens: bool) -> Bending {
    let [first, second] = sums(&masses(), 3);
    let some = |count: usize, seed: f64| -> Vec<Vec<f64>> {
        let all = (0..if stiffens { count } else { 0 }).map(|k| table(seed + k as f64));
        all.collect()
    };
    Bending {
        squares: SQUARES.to_vec(),
        damping: vec![0.0; 3],
        first,
        second,
        pulls: some(6, 0.4),
        nodes: vec![BendNode {
            at: DVec3::new(0.7, -0.2, 0.9),
            ways: vec![
                DVec3::new(0.3, -0.1, 0.2),
                DVec3::new(-0.2, 0.4, 0.1),
                DVec3::new(0.1, 0.2, -0.3),
            ],
            turns: vec![
                DVec3::new(0.2, 0.3, -0.1),
                DVec3::new(-0.3, 0.1, 0.2),
                DVec3::new(0.1, -0.2, 0.3),
            ],
            nearer: some(3, 1.7),
        }],
    }
}

/// The body with a place that rides on it, and a ball beside.
fn body(stiffens: bool) -> Model {
    let bends = Arc::new(bending(stiffens));
    let mut inertia = DMat3::ZERO;
    for m in masses() {
        let x = m.at;
        let own = DMat3::from_cols(x * x.x, x * x.y, x * x.z);
        inertia += m.mass * (x.length_squared() * DMat3::IDENTITY - own);
    }
    let centre = DVec3::new(0.1, 0.2, 0.3);
    let mut own = Body::new("Bends", 3.0, centre, inertia);
    let place = Body::riding("Place", [0, 0], centre, &bends);
    own.bends = Some(bends);
    Model {
        bodies: vec![
            own,
            place,
            ball("Ball", 1.0, 1.0, DVec3::new(2.0, 1.0, -1.0)),
        ],
        ..Model::default()
    }
}

/// `sys` as it is told, turned, bent and moving.
fn moving(sys: &System) -> State {
    let mut s = sys.as_told();
    s.stiff = false;
    s.places[0] = s.places[0].moved(DVec3::new(0.3, -0.4, 0.2), DVec3::new(0.5, 0.2, -0.7));
    s.places[2] = s.places[2].moved(DVec3::ZERO, DVec3::new(-0.2, 0.6, 0.3));
    s.speeds[0] = Speed {
        along: DVec3::new(0.5, 0.3, -0.2),
        turning: DVec3::new(0.6, 1.0, -0.4),
    };
    s.speeds[2] = Speed {
        along: DVec3::new(-0.1, 0.4, 0.2),
        turning: DVec3::new(0.3, -0.5, 0.8),
    };
    s.bent = vec![0.8, -0.5, 0.4];
    s.bending = vec![0.3, 1.1, -0.7];
    sys.carry(&mut s);
    s
}

/// [`moving`] with the ball turned from the place about the axis of the angle in
/// [`measures`] alone. A joint keeps this axis common to both bodies; without it
/// the slopes of an angle are not those of the axis.
fn hinged(sys: &System) -> State {
    let mut s = moving(sys);
    let about = glam::DQuat::from_axis_angle(AXIS, 0.9);
    s.places[2].turn = (s.places[1].turn * about).normalize();
    s
}

const AXIS: DVec3 = DVec3::new(0.6, 0.0, 0.8);

/// What stands between the place and the ball, both ways.
fn measures() -> Vec<Measure> {
    let on = |body: usize, point: [f64; 3]| On {
        body,
        point: DVec3::from(point),
    };
    let (a, b) = (on(1, [0.2, 0.1, -0.3]), on(2, [-0.4, 0.3, 0.2]));
    let axis = AXIS;
    let side = DVec3::Y;
    let mut out = Vec::new();
    for (from, to) in [(a, b), (b, a)] {
        let bodies = [from.body, to.body];
        out.push(Measure::Along { from, to, axis });
        out.push(Measure::Square {
            bodies,
            directions: [axis, side],
        });
        out.push(Measure::Turn {
            bodies,
            axis,
            zero: [side, side],
            counter: 0,
        });
    }
    out
}

/// `s` with every free motion gone on by `h` times `by`.
fn gone(sys: &System, s: &State, by: &[f64], h: f64) -> State {
    let mut out = s.clone();
    // Angles are read near where they were.
    out.turned = vec![0.0];
    for (body, c) in [0, 2].into_iter().zip(by.chunks_exact(6)) {
        let (along, turning) = (DVec3::from_slice(c), DVec3::from_slice(&c[3..]));
        out.places[body] = s.places[body].moved(h * along, h * turning);
    }
    for (y, c) in out.bent.iter_mut().zip(&by[12..]) {
        *y += h * c;
    }
    sys.carry(&mut out);
    out
}

#[test]
fn the_slopes_through_a_place_are_those_of_differences() {
    for stiffens in [false, true] {
        let model = body(stiffens);
        let sys = System::new(&model).unwrap();
        let s = hinged(&sys);
        for m in measures() {
            let reach = sys.reach(&s, &m.slopes(&s.places));
            let told = |k: usize| {
                let own = |b: usize| reach.slopes.iter().find(|g| g.body == b).unwrap();
                match k {
                    0..=11 => {
                        let g = own([0, 2][k / 6]);
                        [g.along, g.turning][k % 6 / 3][k % 3]
                    }
                    _ => reach.bent[k - 12],
                }
            };
            for k in 0..15 {
                let mut by = [0.0; 15];
                by[k] = 1.0;
                let h = 1e-5;
                let ends = [h, -h].map(|h| m.value(&gone(&sys, &s, &by, h)));
                assert_near(told(k), (ends[0] - ends[1]) / (2.0 * h), 1e-8);
            }
        }
    }
}

#[test]
fn the_speeds_and_gains_through_a_place_are_those_of_differences() {
    for stiffens in [false, true] {
        let model = body(stiffens);
        let sys = System::new(&model).unwrap();
        let s = hinged(&sys);
        let mut by = Vec::new();
        for i in [0, 2] {
            by.extend(s.speeds[i].along.to_array());
            by.extend(s.speeds[i].turning.to_array());
        }
        by.extend(&s.bending);
        let carried = sys.carried_faster(&s);
        for m in measures() {
            let h = 1e-5;
            let ends = [h, -h].map(|h| gone(&sys, &s, &by, h));
            let rate = (m.value(&ends[0]) - m.value(&ends[1])) / (2.0 * h);
            assert_near(m.rate(&s), rate, 1e-8);
            let slopes = m.slopes(&s.places);
            let own: f64 = slopes.iter().map(|g| g.times(&carried[g.body])).sum();
            let gain = (m.rate(&ends[0]) - m.rate(&ends[1])) / (2.0 * h);
            assert_near(m.drift(&s) + own, gain, 1e-7);
        }
    }
}

/// The energy and the moment of momentum about the centre, mass by mass.
fn by_masses(s: &State) -> (f64, DVec3) {
    let (place, w) = (&s.places[0], s.speeds[0].turning);
    let (mut energy, mut turning) = (0.0, DVec3::ZERO);
    for m in masses() {
        let mixed = |by: &[f64]| -> DVec3 { m.ways.iter().zip(by).map(|(w, y)| *w * *y).sum() };
        let arm = place.direction(m.at + mixed(&s.bent));
        let v = w.cross(arm) + place.direction(mixed(&s.bending));
        energy += 0.5 * m.mass * v.length_squared();
        turning += m.mass * arm.cross(v);
    }
    let bent = SQUARES.iter().zip(&s.bent).map(|(k, y)| 0.5 * k * y * y);
    (energy + bent.sum::<f64>(), turning)
}

#[test]
fn a_free_body_that_bends_far_keeps_its_energy_and_momentum() {
    for stiffens in [false, true] {
        let model = body(stiffens);
        let sys = System::new(&model).unwrap();
        let mut s = moving(&sys);
        s.bent = vec![2.0, -1.0, 0.5];
        s.bending = vec![0.0, 3.0, 1.0];
        sys.carry(&mut s);
        let energy = |s: &State| {
            let [moving, stored, lost] = sys.bending_energy(s);
            assert_near(lost, 0.0, 0.0);
            moving + stored
        };
        let before = (energy(&s), by_masses(&s).1);
        if !stiffens {
            assert_near(before.0, by_masses(&s).0, 1e-12 * before.0);
        }
        let mut a = sys.answer(&s, 0.0, &[]);
        let mut free = Free::new(&sys, &s, 1e-12, 5.0);
        let mut counted = Counted {
            most: 1_000_000,
            ..Counted::default()
        };
        let mut given = [0.0; 2];
        let mut peaks = Peaks::new(&sys, &s, &a);
        let seen = (&mut counted, &mut peaks);
        free.go(&sys, &mut s, &mut a, (0.0, 5.0), &mut given, seen)
            .unwrap();
        assert_near(energy(&s), before.0, 1e-9 * before.0);
        if !stiffens {
            let off = (by_masses(&s).1 - before.1).length();
            assert_near(off, 0.0, 1e-9 * before.1.length());
        }
        // The centre goes straight on.
        assert_near(
            (s.speeds[0].along - DVec3::new(0.5, 0.3, -0.2)).length(),
            0.0,
            1e-12,
        );
    }
}

/// Two masses on a spring along x as one body that bends.
fn two_masses([m, n]: [f64; 2], stiffness: f64, damping: f64) -> Bending {
    let all = m + n;
    let ways = [(n / (m * all)).sqrt(), -(m / (n * all)).sqrt()].map(|w| DVec3::X * w);
    let at = [-n / all, m / all].map(|x| DVec3::X * 100.0 * x);
    let points = [0, 1].map(|k| MassPoint {
        mass: [m, n][k],
        at: at[k],
        ways: vec![ways[k]],
    });
    let [first, second] = sums(&points, 1);
    let nodes = [0, 1].map(|k| BendNode {
        at: at[k],
        ways: vec![ways[k]],
        turns: vec![DVec3::ZERO],
        nearer: Vec::new(),
    });
    Bending {
        squares: vec![stiffness * all / (m * n)],
        damping: vec![damping],
        first,
        second,
        pulls: Vec::new(),
        nodes: nodes.to_vec(),
    }
}

/// The first of two masses held, the second pulled with an even force: it
/// swings about where the spring holds the force, as if alone.
fn held_and_pulled(damping: f64) -> Model {
    let bends = Arc::new(two_masses([2.0, 1.0], 100.0, damping));
    let mut own = Body::new(
        "Pair",
        3.0,
        DVec3::ZERO,
        DMat3::from_diagonal(DVec3::splat(1e4)),
    );
    let ends = [0, 1].map(|k| Body::riding(format!("End {k}"), [1, k], DVec3::ZERO, &bends));
    own.bends = Some(bends);
    let mut bodies = vec![Body::ground("Frame"), own];
    bodies.extend(ends);
    let at = bodies[2].centre;
    let pulled = bodies[3].centre;
    Model {
        joints: vec![Joint::new("Hold", JointKind::Rigid, [0, 2], at, DVec3::Z)],
        pushes: vec![Push {
            name: "Pull".into(),
            body: 3,
            at: pulled,
            force: DVec3::X * 50.0,
            moment: DVec3::ZERO,
            turns: false,
            course: Effort::even(1.0),
            by: None,
        }],
        bodies,
        ..Model::default()
    }
}

#[test]
fn a_held_body_swings_as_its_spring_and_free_mass() {
    let model = held_and_pulled(0.0);
    let out = go(&model, 1.0, 20);
    // It bends about its place, not as a whole.
    assert_eq!(out.freedom.left, 0);
    let start = model.bodies[3].centre.x;
    for m in &out.moments {
        let want = 0.5 * (1.0 - (10.0 * m.time).cos());
        assert_near(m.places[3].at.x - start, want, 1e-5);
        assert_near(m.places[2].at.x, model.bodies[2].centre.x, 1e-6);
    }
    assert!(out.quality.imbalance < 1e-6, "{:?}", out.quality);
}

#[test]
fn damping_of_the_shapes_brings_it_to_rest_and_is_counted() {
    let model = held_and_pulled(8.0);
    let out = go(&model, 20.0, 10);
    let last = out.moments.last().unwrap();
    assert_near(last.places[3].at.x - model.bodies[3].centre.x, 0.5, 1e-4);
    assert!(out.quality.imbalance < 1e-5, "{:?}", out.quality);
    assert_near(last.energy.stored, 12.5, 1e-2);
}

#[test]
fn what_a_bending_body_cannot_do_is_named() {
    let asked = |model: &Model, from_rest: bool| {
        let settings = Settings {
            kept: 2,
            from_rest,
            ..Settings::default()
        };
        run(model, &settings, &mut |_| true)
    };
    let good = held_and_pulled(0.0);
    assert!(asked(&good, false).is_ok());
    assert!(matches!(asked(&good, true), Err(MotionError::BadValue(_))));
    // A joint and a force on the body itself, not on a place of it.
    let mut model = good.clone();
    model.joints[0].bodies = [0, 1];
    assert!(matches!(
        asked(&model, false),
        Err(MotionError::BadValue(_))
    ));
    let mut model = good.clone();
    model.pushes[0].body = 1;
    assert!(matches!(
        asked(&model, false),
        Err(MotionError::BadValue(_))
    ));
    // A place somewhere else, and one that is not there.
    let mut model = good.clone();
    model.bodies[3].centre.x += 1.0;
    assert!(matches!(
        asked(&model, false),
        Err(MotionError::BadValue(_))
    ));
    let mut model = good;
    model.bodies[3].rides = Some([1, 2]);
    assert!(matches!(
        asked(&model, false),
        Err(MotionError::BadValue(_))
    ));
}
