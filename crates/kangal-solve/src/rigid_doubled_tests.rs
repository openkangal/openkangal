// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is held twice: equal relations, a door on two hinges, a linkage in
//! one plane.

use super::Doubled;
use crate::rigid::{Pose, Relation, Rigid, RigidOptions, V3};

const Z: V3 = [0.0, 0.0, 1.0];

fn at(t: V3) -> Pose {
    Pose {
        t,
        ..Pose::IDENTITY
    }
}

/// A hinge about z between `a` and `b`, at a point of each.
fn hinge(r: &mut Rigid, a: (usize, V3), b: (usize, V3), tag: u32) {
    r.relate(Relation::PointPoint { a, b }, tag);
    let sign = Some(1.0);
    r.relate(
        Relation::Parallel {
            a: (a.0, Z),
            b: (b.0, Z),
            sign,
        },
        tag,
    );
}

fn doubled(r: &Rigid) -> Doubled {
    r.doubled(|k| Some(r.relations[k].1), &RigidOptions::default())
}

#[test]
fn of_two_equal_relations_the_newer_one_is_spare() {
    let mut r = Rigid::new();
    let ground = r.body(Pose::IDENTITY, true);
    let pin = r.body(at([5.0, 6.0, 20.0]), false);
    for tag in [1, 2] {
        r.relate(
            Relation::PointLine {
                a: (pin, [0.0; 3]),
                b: (ground, [5.0, 6.0, 0.0], Z),
            },
            tag,
        );
    }
    let found = doubled(&r);
    assert_eq!(found.spare, [(2, vec![1])]);
    assert_eq!((found.partly.len(), found.directions), (0, 0));

    // One that does not hold is no double.
    r.relations.pop();
    r.relate(
        Relation::PointLine {
            a: (pin, [0.0; 3]),
            b: (ground, [5.0, 7.0, 0.0], Z),
        },
        2,
    );
    assert_eq!(doubled(&r), Doubled::default());
}

#[test]
fn one_hinge_of_a_door_is_spare() {
    let mut r = Rigid::new();
    let frame = r.body(Pose::IDENTITY, true);
    let door = r.body(at([10.0, 0.0, 0.0]), false);
    for (tag, z) in [(1, 200.0), (2, 1800.0)] {
        hinge(&mut r, (frame, [10.0, 0.0, z]), (door, [0.0, 0.0, z]), tag);
    }
    let found = doubled(&r);
    assert_eq!(found.spare, [(2, vec![1])]);
    assert_eq!((found.partly.len(), found.directions), (0, 0));
    // A relation without a group must stay, so the other goes.
    let held = r.doubled(
        |k| (r.relations[k].1 == 1).then_some(1),
        &RigidOptions::default(),
    );
    assert_eq!(held.spare, [(1, vec![])]);
}

#[test]
fn a_four_bar_in_one_plane_can_lose_no_hinge() {
    let mut r = Rigid::new();
    let pins: [V3; 4] = [
        [0.0, 0.0, 0.0],
        [10.0, 30.0, 0.0],
        [90.0, 50.0, 0.0],
        [70.0, 0.0, 0.0],
    ];
    let ground = r.body(Pose::IDENTITY, true);
    let bars: Vec<usize> = pins[..3].iter().map(|p| r.body(at(*p), false)).collect();
    let to = |i: usize, j: usize| -> V3 { std::array::from_fn(|k| pins[j][k] - pins[i][k]) };
    hinge(&mut r, (ground, pins[0]), (bars[0], [0.0; 3]), 1);
    hinge(&mut r, (bars[0], to(0, 1)), (bars[1], [0.0; 3]), 2);
    hinge(&mut r, (bars[1], to(1, 2)), (bars[2], [0.0; 3]), 3);
    hinge(&mut r, (bars[2], to(2, 3)), (ground, pins[3]), 4);
    let found = doubled(&r);
    assert_eq!(found.spare, []);
    assert_eq!(found.partly, [1, 2, 3, 4]);
    // 20 equations for 18 unknowns, and it still moves: 3 are doubled.
    assert_eq!(found.directions, 3);
}

#[test]
fn a_spare_one_and_a_part_doubled_elsewhere_are_told_apart() {
    let mut r = Rigid::new();
    let ground = r.body(Pose::IDENTITY, true);
    let (door, block) = (r.body(Pose::IDENTITY, false), r.body(Pose::IDENTITY, false));
    hinge(&mut r, (ground, [0.0; 3]), (door, [0.0; 3]), 1);
    hinge(&mut r, (ground, Z), (door, Z), 2);
    // An axis and a face square to it: two directions twice, both needed.
    for (tag, relation) in [
        (
            3,
            Relation::PointLine {
                a: (block, [0.0; 3]),
                b: (ground, [0.0; 3], Z),
            },
        ),
        (
            4,
            Relation::PointPlane {
                a: (block, [0.0; 3]),
                b: (ground, [0.0; 3], Z),
                d: 0.0,
            },
        ),
    ] {
        r.relate(relation, tag);
        r.relate(
            Relation::Parallel {
                a: (block, Z),
                b: (ground, Z),
                sign: Some(1.0),
            },
            tag,
        );
    }
    let found = doubled(&r);
    assert_eq!(found.spare, [(2, vec![1])]);
    assert_eq!((found.partly, found.directions), (vec![3, 4], 2));
}

/// Bodies that stand where they were drawn, all in the frame of the space, the
/// first one fixed.
fn drawn(bodies: usize) -> Rigid {
    let mut r = Rigid::new();
    for i in 0..bodies {
        r.body(Pose::IDENTITY, i == 0);
    }
    r
}

/// A hinge at `p` about `axis` of the space.
fn hinge_about(r: &mut Rigid, [a, b]: [usize; 2], p: V3, axis: V3, tag: u32) {
    let (one, two) = ((a, p), (b, p));
    r.relate(Relation::PointPoint { a: one, b: two }, tag);
    let sign = Some(1.0);
    let (a, b) = ((a, axis), (b, axis));
    r.relate(Relation::Parallel { a, b, sign }, tag);
}

/// How far it moves, and what is held twice.
fn counted(r: &Rigid) -> (usize, Vec<u32>, Vec<u32>, usize) {
    let found = doubled(r);
    let spare = found.spare.iter().map(|s| s.0).collect();
    let free = r.freedom(&RigidOptions::default());
    (free, spare, found.partly, found.directions)
}

/// Three points hold two bodies to each other with nine equations for six
/// directions: written so, but held once.
#[test]
fn what_a_group_repeats_of_itself_is_not_held_twice() {
    let corners = [[0.0; 3], [100.0, 0.0, 0.0], [0.0, 100.0, 0.0]];
    let weld = |r: &mut Rigid, tag| {
        for p in corners {
            let (a, b) = ((1, p), (0, p));
            r.relate(Relation::PointPoint { a, b }, tag);
        }
    };
    let mut r = drawn(2);
    weld(&mut r, 1);
    assert_eq!(doubled(&r), Doubled::default());
    // A second one is spare, and a hinge between the two as well.
    weld(&mut r, 2);
    hinge_about(&mut r, [0, 1], [5.0, 0.0, 0.0], Z, 3);
    assert_eq!(counted(&r), (0, vec![2, 3], vec![], 0));
}

/// Mechanisms counted by the rank of the motions their joints leave free
/// (methods, Q18): the freedom, the joints that may be left out, those that
/// repeat each other in part, and in how many directions.
#[test]
fn mechanisms_have_their_count_by_rank() {
    // A door on three hinges of one axis.
    let mut door = drawn(2);
    for (tag, z) in [(1, 0.0), (2, 900.0), (3, 1800.0)] {
        hinge_about(&mut door, [0, 1], [0.0, 0.0, z], Z, tag);
    }
    assert_eq!(counted(&door), (1, vec![2, 3], vec![], 0));

    // The second of two hinges 1 mm beside the axis: it moves no more, and
    // neither can go.
    let mut stuck = drawn(2);
    hinge_about(&mut stuck, [0, 1], [0.0; 3], Z, 1);
    hinge_about(&mut stuck, [0, 1], [1.0, 0.0, 900.0], Z, 2);
    assert_eq!(counted(&stuck), (0, vec![], vec![1, 2], 4));

    // Crank, rod and slide, 40 degrees off the dead place.
    let (s, c) = 40f64.to_radians().sin_cos();
    let pin = [45.0 * c, 45.0 * s, 0.0];
    let end = [
        pin[0] + (160f64.powi(2) - (pin[1] - 12.0).powi(2)).sqrt(),
        12.0,
        0.0,
    ];
    let mut crank = drawn(4);
    hinge_about(&mut crank, [0, 1], [0.0; 3], Z, 1);
    hinge_about(&mut crank, [1, 2], pin, Z, 2);
    hinge_about(&mut crank, [2, 3], end, Z, 3);
    let x = [1.0, 0.0, 0.0];
    let (a, b) = ((3, end), (0, end, x));
    crank.relate(Relation::PointLine { a, b }, 4);
    for d in [x, Z] {
        let (a, b, sign) = ((3, d), (0, d), Some(1.0));
        crank.relate(Relation::Parallel { a, b, sign }, 4);
    }
    assert_eq!(counted(&crank), (1, vec![], vec![1, 2, 3, 4], 3));

    // Three equal cranks under one bar move; with the third one longer they
    // do not.
    for (last, free, twice) in [(155.0, 1, 7), (150.0, 0, 6)] {
        let mut bar = drawn(5);
        for (i, (low, high)) in [(0.0, 15.0), (60.0, 75.0), (140.0, last)]
            .into_iter()
            .enumerate()
        {
            let tag = 2 * i as u32;
            hinge_about(&mut bar, [0, i + 1], [low, 0.0, 0.0], Z, tag + 1);
            hinge_about(&mut bar, [i + 1, 4], [high, 40.0, 0.0], Z, tag + 2);
        }
        assert_eq!(counted(&bar), (free, vec![], (1..=6).collect(), twice));
    }

    // Two shafts that cross at 35 degrees, a bearing on each and a universal
    // joint between them.
    let (s, c) = 35f64.to_radians().sin_cos();
    let mut shafts = drawn(3);
    hinge_about(&mut shafts, [0, 1], [-50.0, 0.0, 0.0], x, 1);
    hinge_about(
        &mut shafts,
        [0, 2],
        [50.0 * c, 50.0 * s, 0.0],
        [c, s, 0.0],
        2,
    );
    let (a, b) = ((1, [0.0; 3]), (2, [0.0; 3]));
    shafts.relate(Relation::PointPoint { a, b }, 3);
    let (a, b) = ((1, Z), (2, [-s, c, 0.0]));
    shafts.relate(Relation::Cosine { a, b, cos: 0.0 }, 3);
    assert_eq!(counted(&shafts), (1, vec![], vec![1, 2, 3], 3));
}
