// SPDX-License-Identifier: AGPL-3.0-or-later
//! The derivatives of the rigid relations against differences, and that
//! either body of a relation can be the one that moves.

use crate::joint::{Along, Coordinate, Linked};
use crate::rigid::{add, matmul, rotation, Pose, Relation, Rigid, RigidOptions, V3};

const Z: V3 = [0.0, 0.0, 1.0];

fn pose(w: V3, t: V3) -> Pose {
    Pose {
        rot: rotation(w),
        t,
    }
}

/// Every kind of relation between bodies 0 and 1 whose derivative is exact
/// away from its solution.
fn every() -> Vec<Relation> {
    let slide = Coordinate {
        along: Along::Slide,
        a: (0, [1.0, 2.0, 3.0]),
        axis: Z,
        b: (1, [4.0, -1.0, 2.0]),
        zero: ([1.0, 0.0, 0.0], [1.0, 0.0, 0.0]),
        near: 0.0,
    };
    vec![
        Relation::PointPoint {
            a: (0, [3.0, 1.0, -2.0]),
            b: (1, [0.5, 4.0, 1.0]),
        },
        Relation::PointLine {
            a: (0, [3.0, 1.0, -2.0]),
            b: (1, [0.5, 4.0, 1.0], [0.2, 0.3, 0.9]),
        },
        Relation::PointPlane {
            a: (0, [3.0, 1.0, -2.0]),
            b: (1, [0.5, 4.0, 1.0], [0.2, 0.3, 0.9]),
            d: 2.0,
        },
        Relation::LineDistance {
            a: (0, [3.0, 1.0, -2.0]),
            b: (1, [0.5, 4.0, 1.0], [0.2, 0.3, 0.9]),
            d: 2.5,
        },
        Relation::Parallel {
            a: (0, [0.1, 0.2, 0.9]),
            b: (1, [0.2, 0.3, 0.9]),
            sign: None,
        },
        Relation::Cosine {
            a: (0, [0.7, 0.2, 0.1]),
            b: (1, [0.2, 0.3, 0.9]),
            cos: 0.4,
        },
        Relation::Untwisted {
            a: (0, [0.6, 0.8, 0.0], [-0.8, 0.6, 0.0]),
            b: (1, [0.0, 0.6, 0.8], [1.0, 0.0, 0.0]),
        },
        Relation::Linked(Linked::held(slide, 1.0)),
    ]
}

/// The sum of the squares of the residuals: free of the choice of the two
/// directions across a line.
fn square(r: &Rigid) -> f64 {
    r.tag_norms().values().map(|v| v * v).sum()
}

#[test]
fn the_derivatives_agree_with_differences_for_both_bodies() {
    for relation in every() {
        let mut s = Rigid::new();
        s.body(pose([0.3, -0.2, 0.5], [10.0, 5.0, -3.0]), false);
        s.body(pose([-0.4, 0.6, 0.1], [-7.0, 2.0, 8.0]), false);
        s.relate(relation, 0);
        let (r, _, jt) = s.linearise(&s.bases(&s.poses()), 1.0);
        for j in 0..12 {
            // d(r.r)/dx = 2 r . dr/dx.
            let slope: f64 = r.iter().zip(&jt).map(|(v, row)| 2.0 * v * row[j]).sum();
            let at = |h: f64| {
                let mut q = s.clone();
                let mut step = [0.0; 6];
                step[j % 6] = h;
                let p = q.bodies[j / 6].pose;
                q.bodies[j / 6].pose = Pose {
                    rot: matmul(&rotation([step[3], step[4], step[5]]), &p.rot),
                    t: add(p.t, [step[0], step[1], step[2]]),
                };
                square(&q)
            };
            let h = 1e-5;
            let want = (at(h) - at(-h)) / (2.0 * h);
            assert!(
                (slope - want).abs() < 1e-5 * (1.0 + want.abs()),
                "{relation:?} unknown {j}: {slope} against {want}"
            );
        }
    }
}

#[test]
fn a_roller_comes_to_rest_against_a_drum() {
    let mut s = Rigid::new();
    let drum = s.body(Pose::IDENTITY, true);
    let roller = s.body(pose([0.1, -0.2, 0.0], [30.0, 40.0, 5.0]), false);
    let (axis_of_drum, axis_of_roller) = ((drum, [0.0; 3], Z), (roller, [0.0; 3]));
    let along = Relation::Parallel {
        a: (roller, Z),
        b: (drum, Z),
        sign: None,
    };
    s.relate(along, 0);
    let apart = Relation::LineDistance {
        a: axis_of_roller,
        b: axis_of_drum,
        d: 32.0,
    };
    s.relate(apart, 0);
    let report = s.solve(&RigidOptions::default());
    assert!(report.converged, "{report:?}");
    // Rolling about the drum, spinning and sliding are left.
    assert_eq!(report.dof, vec![0, 3]);
    let t = s.bodies[roller].pose.t;
    assert!((t[0].hypot(t[1]) - 32.0).abs() < 1e-8, "{t:?}");
    // It went straight to it: where it was seen from the drum it stays.
    assert!((t[1] / t[0] - 40.0 / 30.0).abs() < 0.05, "{t:?}");
}

#[test]
fn a_tilted_second_body_comes_onto_the_axis_of_a_fixed_first_one() {
    // The fixed part picked first, the free one second and a little askew.
    let mut s = Rigid::new();
    let bore = s.body(Pose::IDENTITY, true);
    let pin = s.body(pose([0.2, 0.1, 0.0], [3.0, -2.0, 5.0]), false);
    s.relate(
        Relation::Parallel {
            a: (bore, Z),
            b: (pin, Z),
            sign: None,
        },
        1,
    );
    s.relate(
        Relation::PointLine {
            a: (bore, [0.0; 3]),
            b: (pin, [0.0; 3], Z),
        },
        1,
    );
    let report = s.solve(&RigidOptions::default());
    assert!(report.converged, "{report:?}");
    // Turning in the bore and sliding along it are left.
    assert_eq!(report.dof, vec![0, 2]);
    let pose = s.bodies[pin].pose;
    assert!(pose.t[0].hypot(pose.t[1]) < 1e-8, "{pose:?}");
    assert!((pose.direction(Z)[2] - 1.0).abs() < 1e-12);
}
