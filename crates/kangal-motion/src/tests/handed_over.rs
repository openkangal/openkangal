// SPDX-License-Identifier: AGPL-3.0-or-later
//! The loads of one body, as an analysis of stresses takes them.

use super::*;
use crate::By;

/// A bar that turns evenly about its end: its joint pulls with the force that
/// keeps its mass on the circle, and in the body everything stands still.
#[test]
fn a_turning_bar_has_the_same_loads_all_the_way() {
    let (l, w, m) = (200.0, 50.0, 1e-3);
    let model = Model {
        bodies: vec![
            Body::ground("Frame"),
            bar("Bar", m, DVec3::ZERO, DVec3::X * l),
        ],
        joints: vec![hinge("Pivot", [0, 1], DVec3::ZERO)],
        drives: vec![turns(0, Law::even(0.0, w))],
        ..Model::default()
    };
    let out = go(&model, 0.1, 10);
    let pull = m * w * w * l / 2.0;
    for k in 0..=10 {
        let b = out.loads_on(&model, k, 1).unwrap();
        let joint = b.loads.iter().find(|l| l.by == By::Joint(0)).unwrap();
        assert!(joint.at.length() < 1e-9 && joint.force.distance(DVec3::NEG_X * pull) < 1e-6);
        // At the free end everything pulls outwards, at the pivot nothing.
        assert!(b.pull_at(DVec3::X * l).distance(DVec3::X * w * w * l) < 1e-6);
        assert!(b.pull_at(DVec3::ZERO).length() < 1e-6);
        assert!(b.left.iter().all(|v| *v < 1e-9), "{:?}", b.left);
    }
    assert!(out.loads_on(&model, 0, 0).is_none());
    assert_eq!(out.telling_moments(&model, 1).len(), 1);
}

/// With the weight across, the pivot carries most at the bottom and least at
/// the top.
#[test]
fn the_telling_moments_are_those_of_the_largest_loads() {
    let (l, m) = (200.0, 1e-3);
    let w = std::f64::consts::TAU;
    let model = Model {
        bodies: vec![
            Body::ground("Frame"),
            bar("Bar", m, DVec3::ZERO, DVec3::NEG_Y * l),
        ],
        joints: vec![hinge("Pivot", [0, 1], DVec3::ZERO)],
        drives: vec![turns(0, Law::even(0.0, w))],
        gravity: DVec3::NEG_Y * G,
        ..Model::default()
    };
    let out = go(&model, 1.0, 8);
    let telling = out.telling_moments(&model, 1);
    let telling: Vec<f64> = telling.iter().map(|m| 8.0 * m.time).collect();
    let near = |k: f64| telling.iter().any(|t| (t - k).abs() < 1e-9);
    // In the bar's own directions: along it at 0 and half a turn, across at
    // the quarters.
    for k in [2.0, 4.0, 6.0] {
        assert!(near(k), "{telling:?}");
    }
    assert!(near(0.0) || near(8.0));
    assert!(!near(1.0) && !near(3.0), "{telling:?}");
}
