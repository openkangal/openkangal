// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two shafts bent by 30 degrees: with one cross between them the second runs
//! ahead and behind, with an even joint it does not (methods, Q53).

use super::{Along, Coordinate, Linked};
use crate::rigid::{Pose, Relation, Rigid, RigidOptions, V3};

const O: V3 = [0.0; 3];
const Z: V3 = [0.0, 0.0, 1.0];

/// The angles of the second shaft with the first at 0, 1, ... 360 degrees.
fn second(between: Relation) -> Vec<f64> {
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let axes = [[1.0, 0.0, 0.0], [cos, sin, 0.0]];
    let mut r = Rigid::new();
    r.body(Pose::IDENTITY, true);
    r.body(Pose::IDENTITY, false);
    r.body(Pose::IDENTITY, false);
    let turn = |body: usize| Coordinate {
        along: Along::Turn,
        a: (0, O),
        axis: axes[body - 1],
        b: (body, O),
        zero: (Z, Z),
        near: 0.0,
    };
    for body in [1, 2] {
        let (a, b) = ((0, O), (body, O));
        r.relate(Relation::PointPoint { a, b }, 0);
        let (a, b, sign) = ((0, axes[body - 1]), (body, axes[body - 1]), Some(1.0));
        r.relate(Relation::Parallel { a, b, sign }, 0);
    }
    r.relate(between, 0);
    r.relate(Relation::Linked(Linked::held(turn(1), 0.0)), 0);
    let driven = r.relations.len() - 1;
    let (mut last, mut out) = (None, turn(2));
    (0..=360)
        .map(|k| {
            let to = f64::from(k).to_radians();
            let options = RigidOptions::default();
            let gone = r.follow(&[(driven, to)], 1.0, &mut last, &options);
            assert_eq!(gone.reached, 1.0, "{k}");
            r.remember();
            let poses: Vec<Pose> = r.bodies.iter().map(|b| b.pose).collect();
            out.near = out.value(&poses);
            out.near.to_degrees()
        })
        .collect()
}

#[test]
fn an_even_joint_turns_evenly_and_a_cross_does_not() {
    let (sin, cos) = 30f64.to_radians().sin_cos();
    let even = Relation::Untwisted {
        a: (1, Z, [0.0, -1.0, 0.0]),
        b: (2, Z, [sin, -cos, 0.0]),
    };
    for (k, angle) in second(even).iter().enumerate() {
        assert!((angle - k as f64).abs() < 1e-6, "{k}: {angle}");
    }
    let cross = Relation::Cosine {
        a: (1, Z),
        b: (2, [-sin, cos, 0.0]),
        cos: 0.0,
    };
    let off = second(cross);
    let off = off.iter().enumerate().map(|(k, a)| (a - k as f64).abs());
    let most = off.fold(0.0, f64::max);
    // At the most `sin(off) = (1 - cos 30) / (1 + cos 30)`: 4.117194.
    assert!((most - 4.1172).abs() < 1e-4, "{most}");
}
