// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the chain of sizes between bodies (rigid_chain.rs) against answers worked
//! out by hand.

use super::*;

const O: V3 = [0.0; 3];
const X: V3 = [1.0, 0.0, 0.0];
const Y: V3 = [0.0, 1.0, 0.0];
const Z: V3 = [0.0, 0.0, 1.0];

#[track_caller]
fn near(a: f64, b: f64, by: f64) {
    assert!((a - b).abs() <= by, "{a} is not {b}");
}

fn state(rigid: &Rigid, gauge: Gauge) -> State {
    State {
        relations: rigid.relations.clone(),
        gauge,
    }
}

/// The chain of the design `made` gives for its sizes, each varied by its tolerance.
fn chain(sizes: &[f64], by: &[f64], made: impl Fn(&[f64]) -> (Rigid, Gauge)) -> Chain {
    let options = RigidOptions::default();
    let (mut rigid, gauge) = made(sizes);
    assert!(rigid.solve(&options).converged);
    let vary = |i: usize| {
        let states = [-1.0, 1.0].map(|s| {
            let mut other = sizes.to_vec();
            other[i] += s * by[i];
            let (r, g) = made(&other);
            state(&r, g)
        });
        Varied {
            step: by[i],
            states,
        }
    };
    let varied: Vec<Varied> = (0..sizes.len()).map(vary).collect();
    Chain::new(rigid, gauge, &varied, &options).unwrap()
}

/// `a` flat on the plane at `d` before `b`, both along x.
fn stacked(r: &mut Rigid, a: usize, b: (usize, V3), tag: u32) {
    r.relate(
        Relation::Parallel {
            a: (a, X),
            b: (b.0, X),
            sign: Some(1.0),
        },
        tag,
    );
    r.relate(
        Relation::PointPlane {
            a: (a, O),
            b: (b.0, b.1, X),
            d: 0.0,
        },
        tag,
    );
}

/// A box 50 wide with blocks of 20 and 29 in it: what is left.
fn blocks(x: &[f64]) -> (Rigid, Gauge) {
    let mut r = Rigid::new();
    let case = r.body(Pose::IDENTITY, true);
    let at = |x: f64| Pose {
        t: [x, 0.0, 0.0],
        ..Pose::IDENTITY
    };
    let one = r.body(at(0.0), false);
    let two = r.body(at(x[1]), false);
    stacked(&mut r, one, (case, O), 0);
    stacked(&mut r, two, (one, [x[1], 0.0, 0.0]), 1);
    let gauge = Gauge::Along {
        from: (two, [x[2], 0.0, 0.0], X),
        to: (case, [x[0], 0.0, 0.0]),
    };
    (r, gauge)
}

#[test]
fn a_plain_chain_counts_each_size_once() {
    let c = chain(&[50.0, 20.0, 29.0], &[0.1; 3], blocks);
    near(c.value, 1.0, 1e-9);
    for (s, want) in c.slopes.iter().zip([1.0, -1.0, -1.0]) {
        near(*s, want, 1e-9);
    }
    near(c.solved(&[-0.1, 0.1, 0.1]).unwrap(), 0.7, 1e-9);
}

const CLUTCH: [f64; 3] = [27.645, 11.43, 50.8];
const CLUTCH_TOLERANCE: [f64; 3] = [0.05, 0.01, 0.0125];

/// A clutch with rollers (Wang, closed-loop analysis in semantic tolerance modeling,
/// Journal of Mechanical Design): a hub with a flat `x[0]` from the axis, a roller of
/// radius `x[1]` between it and a ring of radius `x[2]`. The place of the roller along
/// the flat, or the angle of its centre about the axis.
fn clutch(x: &[f64], angle: bool) -> (Rigid, Gauge) {
    let [a, r, e] = [x[0], x[1], x[2]];
    let mut rigid = Rigid::new();
    let hub = rigid.body(Pose::IDENTITY, true);
    let (cos, sin) = ((a + r) / (e - r), 4.8 / (e - r));
    let roller = rigid.body(
        Pose {
            t: [4.8, (e - r) * cos, 0.0],
            ..Pose::IDENTITY
        },
        false,
    );
    // An arm along its own y from the axis to the roller, turned about z.
    let turn = sin.atan2(cos);
    let arm = rigid.body(
        Pose {
            rot: crate::rigid::rotation([0.0, 0.0, -turn]),
            t: O,
        },
        false,
    );
    for (body, tag) in [(roller, 0), (arm, 1)] {
        rigid.relate(
            Relation::Parallel {
                a: (body, Z),
                b: (hub, Z),
                sign: Some(1.0),
            },
            tag,
        );
        rigid.relate(
            Relation::PointPlane {
                a: (body, O),
                b: (hub, O, Z),
                d: 0.0,
            },
            tag,
        );
    }
    rigid.relate(
        Relation::PointPlane {
            a: (roller, O),
            b: (hub, O, Y),
            d: a + r,
        },
        2,
    );
    rigid.relate(
        Relation::LineDistance {
            a: (roller, O),
            b: (hub, O, Z),
            d: e - r,
        },
        3,
    );
    rigid.relate(
        Relation::PointLine {
            a: (arm, O),
            b: (hub, O, Z),
        },
        4,
    );
    rigid.relate(
        Relation::PointPlane {
            a: (roller, O),
            b: (arm, O, X),
            d: 0.0,
        },
        5,
    );
    let gauge = match angle {
        true => Gauge::Angle {
            a: (hub, Y),
            b: (arm, Y),
        },
        false => Gauge::Along {
            from: (hub, O, X),
            to: (roller, O),
        },
    };
    (rigid, gauge)
}

/// The least and the greatest over every corner of the tolerances.
fn corners(c: &Chain, by: &[f64]) -> (f64, f64) {
    let all = (0..1u32 << by.len()).map(|bits| {
        let side = |(i, t): (usize, &f64)| if bits >> i & 1 == 1 { *t } else { -t };
        let off: Vec<f64> = by.iter().enumerate().map(side).collect();
        c.solved(&off).unwrap()
    });
    all.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, g), v| {
        (l.min(v), g.max(v))
    })
}

#[test]
fn a_clutch_with_rollers_is_bent() {
    let c = chain(&CLUTCH, &CLUTCH_TOLERANCE, |x| clutch(x, false));
    near(c.value, 4.8105, 5e-5);
    for (s, want) in c.slopes.iter().zip([-8.1228, -16.3069, 8.1841]) {
        // The slope between the ends of the tolerance, not in the middle.
        near(*s, want, 0.02);
    }
    let (least, greatest) = corners(&c, &CLUTCH_TOLERANCE);
    near(least, 4.0838, 1e-4);
    near(greatest, 5.4405, 1e-4);
}

#[test]
fn an_angle_is_a_chain_too() {
    let c = chain(&CLUTCH, &CLUTCH_TOLERANCE, |x| clutch(x, true));
    near(c.value.to_degrees(), 7.0184, 5e-5);
    for (s, want) in c.slopes.iter().zip([-11.9105, -23.7317, 11.8212]) {
        near(s.to_degrees(), want, 0.03);
    }
    let (least, greatest) = corners(&c, &CLUTCH_TOLERANCE);
    near(least.to_degrees(), 5.9574, 1e-4);
    near(greatest.to_degrees(), 7.9385, 1e-4);
}

/// The slopes with a small step are those of the formula of the clutch.
#[test]
fn slopes_against_the_formula() {
    let c = chain(&CLUTCH, &[1e-4; 3], |x| clutch(x, false));
    for (s, want) in c.slopes.iter().zip([-8.1228, -16.3069, 8.1841]) {
        near(*s, want, 1e-3);
    }
}

/// A part 120 tall on a face that leans by 0.05 over 40.
#[test]
fn a_leaning_face_moves_the_top() {
    let made = |x: &[f64]| {
        let mut r = Rigid::new();
        let plate = r.body(Pose::IDENTITY, true);
        let post = r.body(Pose::IDENTITY, false);
        let normal = [x[0].sin(), 0.0, x[0].cos()];
        r.relate(
            Relation::Parallel {
                a: (post, Z),
                b: (plate, normal),
                sign: Some(1.0),
            },
            0,
        );
        r.relate(
            Relation::PointPlane {
                a: (post, O),
                b: (plate, O, normal),
                d: 0.0,
            },
            0,
        );
        for way in [X, Y] {
            r.relate(
                Relation::PointPlane {
                    a: (post, O),
                    b: (plate, O, way),
                    d: 0.0,
                },
                1,
            );
        }
        let gauge = Gauge::Along {
            from: (plate, O, X),
            to: (post, [0.0, 0.0, 120.0]),
        };
        (r, gauge)
    };
    let lean = 0.05 / 40.0;
    let c = chain(&[0.0], &[lean], made);
    near(c.slopes[0] * lean, 0.15, 1e-6);
}

#[test]
fn what_nothing_holds_is_named() {
    let (mut r, gauge) = blocks(&[50.0, 20.0, 29.0]);
    r.relations.retain(|(_, tag)| *tag != 1);
    let found = Chain::new(r, gauge, &[], &RigidOptions::default());
    assert_eq!(found.err(), Some(NoChain::Free(2)));
}

/// The same held twice: with other sizes the first counts.
#[test]
fn of_two_that_say_the_same_the_first_counts() {
    let made = |x: &[f64]| {
        let (mut r, gauge) = blocks(x);
        r.relate(
            Relation::PointPlane {
                a: (2, O),
                b: (0, O, X),
                d: 20.0,
            },
            2,
        );
        (r, gauge)
    };
    let c = chain(&[50.0, 20.0, 29.0], &[0.1; 3], made);
    near(c.slopes[1], -1.0, 1e-9);
    near(c.solved(&[0.0, 0.1, 0.0]).unwrap(), 0.9, 1e-9);
}
