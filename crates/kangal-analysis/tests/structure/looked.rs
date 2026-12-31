// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joints looked at before a study is computed (docs/design/mesh-connections.md,
//! "Before the run"): two plates whose gaps are known from how they are drawn.

use crate::parts::*;
use kangal_analysis::structure::*;
use kangal_geom::brep::Solid;

const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// The second plate lies `gap` above the first and `aside` of it along x.
fn plates(gap: f64, aside: f64) -> [Solid; 2] {
    [
        cuboid([0.0; 3], [20.0, 20.0, 5.0]),
        cuboid([aside, 0.0, 5.0 + gap], [20.0 + aside, 20.0, 10.0 + gap]),
    ]
}

fn joined(solids: &[Solid; 2], gap: f64, how: FaceJoint, start: StartGap) -> Structure<'_> {
    let mut s = Structure {
        bodies: vec![
            body("Lower", &solids[0], STEEL, 5.0),
            body("Upper", &solids[1], STEEL, 4.0),
        ],
        ..Structure::default()
    };
    let a = flat(&s, 0, [15.0, 5.0, 5.0], UP);
    let b = flat(&s, 1, [15.0, 5.0, 5.0 + gap], DOWN);
    s.joints.push(started("Seat", vec![a], vec![b], how, start));
    s
}

fn looked(s: &Structure) -> StructureLook {
    let meshed = watched(|w| mesh_structure(s, w)).unwrap();
    let on: Vec<_> = meshed.iter().collect();
    look_at_joints(s, &on, &|| false).unwrap()
}

fn all_near(what: &str, got: [f64; 3], want: f64) {
    let off = got.iter().map(|g| (g - want).abs()).fold(0.0, f64::max);
    assert!(off < 1e-9, "error in {what}: {got:?} is not {want}");
}

/// The gap drawn is found at every node, and the start says what of it counts.
#[test]
fn a_gap_and_an_overlap_are_told_as_drawn() {
    for (drawn, start, gap, how) in [
        (0.05, StartGap::AsDrawn, 0.05, JointStart::Apart),
        (0.05, StartGap::Closed, 0.0, JointStart::Touching),
        (0.05, StartGap::Set(-0.01), -0.01, JointStart::Pressed),
        (-0.02, StartGap::AsDrawn, -0.02, JointStart::Pressed),
    ] {
        let solids = plates(drawn, 0.0);
        let look = looked(&joined(&solids, drawn, FaceJoint::Touching, start));
        let [pair] = &look.joints[..] else {
            panic!("{:?}", look.joints);
        };
        assert_eq!((pair.start, &pair.fault), (how, &None));
        all_near("the gap", pair.gap, gap);
        all_near("the gap drawn", pair.drawn, drawn);
        assert!((pair.area - 400.0).abs() < 1e-6, "error: {}", pair.area);
        let all = if how == JointStart::Apart {
            0
        } else {
            pair.nodes
        };
        assert_eq!(pair.touching, all);
        assert!(!pair.pieces.is_empty() && look.alone.is_empty());
    }
}

/// Half of either face lies over the other one.
#[test]
fn the_common_area_is_told_of_ties_too() {
    let solids = plates(0.0, 10.0);
    for (how, start) in [
        (FaceJoint::Bonded, JointStart::Tied),
        (FaceJoint::Touching, JointStart::Touching),
    ] {
        let look = looked(&joined(&solids, 0.0, how, StartGap::Closed));
        let pair = &look.joints[0];
        assert_eq!(pair.start, start);
        assert!((pair.area - 200.0).abs() < 1e-6, "error: {}", pair.area);
        for share in pair.shares {
            assert!((share - 0.5).abs() < 1e-6, "error: {share}");
        }
    }
}

/// Faces that do not lie over each other are told of their own pair; the other
/// one is still looked at. A body without a joint is named.
#[test]
fn a_pair_that_cannot_be_met_does_not_hide_the_others() {
    let both = plates(0.0, 0.0);
    let away = cuboid([100.0, 0.0, 5.0], [120.0, 20.0, 10.0]);
    let mut s = joined(&both, 0.0, FaceJoint::Touching, StartGap::Closed);
    s.bodies.push(body("Away", &away, STEEL, 5.0));
    assert_eq!(looked(&s).alone, [2]);
    let a = flat(&s, 0, [15.0, 5.0, 5.0], UP);
    let b = flat(&s, 2, [105.0, 5.0, 5.0], DOWN);
    let far = started(
        "Far",
        vec![a],
        vec![b],
        FaceJoint::Touching,
        StartGap::Closed,
    );
    s.joints.push(far);
    let look = looked(&s);
    let starts: Vec<JointStart> = look.joints.iter().map(|j| j.start).collect();
    assert_eq!(starts, [JointStart::Touching, JointStart::Fault]);
    assert!(look.joints[1].fault.is_some());
    assert_eq!(look.alone, Vec::<usize>::new());
}
