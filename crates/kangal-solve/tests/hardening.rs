// SPDX-License-Identifier: AGPL-3.0-or-later
//! Degenerate and non-finite input: the solver reports failure as data, never
//! as NaN positions, and never calls NaN converged.

use kangal_solve::rigid::{Pose, Relation, Rigid, RigidOptions};
use kangal_solve::{Affine, Equation, Kind, Options, System};

fn solve(sys: &mut System) -> kangal_solve::Report {
    sys.solve(&Options::default())
}

/// A distance of a point from a line whose two ends coincide is the distance
/// to that point, also where `len * len` underflows.
#[test]
fn a_zero_length_line_measures_the_distance_to_its_point() {
    // 1e-160 squared underflows to a denormal and 1e-200 squared to 0; 1e-149
    // is still a line (its direction is the x axis, the distance 5 is the
    // one from that line).
    for gap in [0.0, 1e-200, 1e-160, 1e-149] {
        let mut sys = System::new();
        let a = (sys.fixed(0.0), sys.fixed(0.0));
        let b = (sys.fixed(gap), sys.fixed(0.0));
        let p = (sys.param(3.0), sys.param(4.5));
        sys.add(Equation::new(
            Kind::PointLine {
                p,
                a,
                b,
                d: Affine::value(5.0),
            },
            1,
        ));
        let report = solve(&mut sys);
        let (x, y) = (sys.value(p.0), sys.value(p.1));
        assert!(x.is_finite() && y.is_finite(), "gap {gap}: {x} {y}");
        assert!(report.converged(), "gap {gap}");
        if gap < 1e-150 {
            let dist = x.hypot(y);
            assert!((dist - 5.0).abs() < 1e-8, "gap {gap}: {dist}");
        } else {
            assert!((y - 5.0).abs() < 1e-8, "gap {gap}: {y}");
        }
    }
}

/// The free end of a line that has collapsed is pushed apart again by the
/// other constraints, with no NaN on the way.
#[test]
fn a_line_that_collapses_during_a_solve_stays_finite() {
    let mut sys = System::new();
    let a = (sys.fixed(0.0), sys.fixed(0.0));
    let b = (sys.param(0.0), sys.param(0.0));
    let p = (sys.fixed(3.0), sys.fixed(4.0));
    sys.add(Equation::new(
        Kind::PointLine {
            p,
            a,
            b,
            d: Affine::value(5.0),
        },
        1,
    ));
    let _ = solve(&mut sys);
    assert!(sys.value(b.0).is_finite() && sys.value(b.1).is_finite());
}

/// A NaN residual is a failure, not a converged system.
#[test]
fn a_nan_equation_is_never_converged() {
    let mut sys = System::new();
    let p = sys.param(1.0);
    sys.add(Equation::new(
        Kind::Linear(Affine {
            terms: vec![(p, 1.0)],
            constant: f64::NAN,
        }),
        1,
    ));
    let report = solve(&mut sys);
    assert!(!report.converged());
    // The value is still a number.
    assert!(sys.value(p).is_finite());

    // Without any unknown at all.
    let mut sys = System::new();
    let _ = sys.param(1.0);
    sys.add(Equation::new(Kind::Linear(Affine::value(f64::NAN)), 1));
    assert!(!solve(&mut sys).converged());

    // A NaN beside a healthy equation spoils the component that holds it.
    let mut sys = System::new();
    let (p, q) = (sys.param(1.0), sys.param(2.0));
    sys.add(Equation::new(
        Kind::Linear(Affine {
            terms: vec![(p, 1.0)],
            constant: -5.0,
        }),
        1,
    ));
    sys.add(Equation::new(
        Kind::Linear(Affine {
            terms: vec![(q, 1.0)],
            constant: f64::INFINITY,
        }),
        2,
    ));
    let report = solve(&mut sys);
    assert!(!report.converged());
}

/// A system the rigid solver cannot satisfy leaves the bodies where they
/// were, and a NaN relation is not converged.
#[test]
fn rigid_bodies_return_to_their_start_when_the_relations_conflict() {
    let ground = Pose::IDENTITY;
    let start = Pose {
        t: [3.0, -2.0, 7.0],
        ..Pose::IDENTITY
    };
    let mut s = Rigid::new();
    let g = s.body(ground, true);
    let b = s.body(start, false);
    let z = [0.0, 0.0, 1.0];
    // The same point 0 and 5 mm from the same plane.
    for (tag, d) in [(1, 0.0), (2, 5.0)] {
        s.relate(
            Relation::PointPlane {
                a: (b, [0.0; 3]),
                b: (g, [0.0; 3], z),
                d,
            },
            tag,
        );
    }
    let report = s.solve(&RigidOptions::default());
    assert!(!report.converged, "{report:?}");
    assert_eq!(s.bodies[b].pose, start);
    assert!(!report.conflicting.is_empty());

    // A NaN distance: not converged, pose untouched and finite.
    let mut s = Rigid::new();
    let g = s.body(ground, true);
    let b = s.body(start, false);
    s.relate(
        Relation::PointPlane {
            a: (b, [0.0; 3]),
            b: (g, [0.0; 3], z),
            d: f64::NAN,
        },
        1,
    );
    let report = s.solve(&RigidOptions::default());
    assert!(!report.converged, "{report:?}");
    assert_eq!(s.bodies[b].pose, start);
    assert_eq!(report.conflicting, vec![1]);
    assert!(s.analyse(&RigidOptions::default()).residual.is_nan());
    assert!(!s.analyse(&RigidOptions::default()).converged);
}

/// What does converge keeps moving.
#[test]
fn rigid_bodies_that_can_comply_still_move() {
    let mut s = Rigid::new();
    let g = s.body(Pose::IDENTITY, true);
    let b = s.body(
        Pose {
            t: [3.0, -2.0, 7.0],
            ..Pose::IDENTITY
        },
        false,
    );
    s.relate(
        Relation::PointPlane {
            a: (b, [0.0; 3]),
            b: (g, [0.0; 3], [0.0, 0.0, 1.0]),
            d: 5.0,
        },
        1,
    );
    let report = s.solve(&RigidOptions::default());
    assert!(report.converged, "{report:?}");
    assert!((s.bodies[b].pose.t[2] - 5.0).abs() < 1e-7);
}

/// `a = b`, the equality substitution merges.
fn equal(sys: &mut System, a: kangal_solve::ParamId, b: kangal_solve::ParamId, tag: u32) {
    sys.add(Equation::new(
        Kind::Linear(Affine {
            terms: vec![(a, 1.0), (b, -1.0)],
            constant: 0.0,
        }),
        tag,
    ));
}

/// An equality between two fixed values one of which is NaN is a clash (it
/// cannot hold), not a consistent cycle, though `|a - b| > tol` is false for
/// NaN.
#[test]
fn an_equality_with_a_nan_fixed_value_clashes() {
    for bad in [f64::NAN, f64::INFINITY] {
        let mut sys = System::new();
        let (a, b) = (sys.fixed(bad), sys.fixed(1.0));
        equal(&mut sys, a, b, 7);
        let report = solve(&mut sys);
        assert!(!report.converged(), "{bad}: {report:?}");
        assert_eq!(report.status(), kangal_solve::Status::Inconsistent);
        assert_eq!(report.conflicting(), vec![7]);
        assert!(report.redundant().is_empty(), "{report:?}");

        // A free unknown tied to it is not pinned to NaN: the equality
        // clashes and the unknown keeps its number.
        let mut sys = System::new();
        let (f, p) = (sys.fixed(bad), sys.param(2.0));
        equal(&mut sys, p, f, 3);
        let report = solve(&mut sys);
        assert!(!report.converged(), "{bad}: {report:?}");
        assert!(!report.determined(p));
        assert_eq!(sys.value(p), 2.0);
        assert_eq!(report.conflicting(), vec![3]);

        // The same with the free unknown first in the sum.
        let mut sys = System::new();
        let (p, f) = (sys.param(2.0), sys.fixed(bad));
        equal(&mut sys, f, p, 4);
        assert!(!solve(&mut sys).converged());
        assert_eq!(sys.value(p), 2.0);
    }
    // Two equal finite fixed values still make a redundant, consistent cycle.
    let mut sys = System::new();
    let (a, b) = (sys.fixed(1.0), sys.fixed(1.0));
    equal(&mut sys, a, b, 1);
    let report = solve(&mut sys);
    assert!(report.converged());
    assert_eq!(report.redundant(), vec![1]);
}

/// When a system of bodies fails, a relation between two fixed
/// bodies that holds is not blamed (nothing can move it, so it cannot be the
/// cause); one that does not hold is.
#[test]
fn a_sound_relation_between_fixed_bodies_is_not_blamed_for_a_failure() {
    let z = [0.0, 0.0, 1.0];
    let mut s = Rigid::new();
    let g = s.body(Pose::IDENTITY, true);
    let h = s.body(Pose::IDENTITY, true);
    let b = s.body(
        Pose {
            t: [3.0, -2.0, 7.0],
            ..Pose::IDENTITY
        },
        false,
    );
    // Holds: the two fixed bodies are where it says.
    s.relate(
        Relation::PointPlane {
            a: (h, [0.0; 3]),
            b: (g, [0.0; 3], z),
            d: 0.0,
        },
        1,
    );
    // Cannot hold together: 0 and 5 mm from the same plane.
    for (tag, d) in [(2, 0.0), (3, 5.0)] {
        s.relate(
            Relation::PointPlane {
                a: (b, [0.0; 3]),
                b: (g, [0.0; 3], z),
                d,
            },
            tag,
        );
    }
    let report = s.solve(&RigidOptions::default());
    assert!(!report.converged, "{report:?}");
    assert!(!report.conflicting.contains(&1), "{report:?}");
    assert!(
        report.conflicting.contains(&2) || report.conflicting.contains(&3),
        "{report:?}"
    );

    // A fixed pair that does not hold is in conflict.
    s.relate(
        Relation::PointPlane {
            a: (h, [0.0; 3]),
            b: (g, [0.0; 3], z),
            d: 4.0,
        },
        4,
    );
    let report = s.solve(&RigidOptions::default());
    assert!(report.conflicting.contains(&4), "{report:?}");
    assert!(!report.conflicting.contains(&1), "{report:?}");
}

/// Residuals by tag cost memory by the relations, not by the largest tag:
/// that would be 32 GiB for `u32::MAX`.
#[test]
fn residuals_by_tag_do_not_grow_with_the_tag_values() {
    let mut s = Rigid::new();
    let g = s.body(Pose::IDENTITY, true);
    let b = s.body(
        Pose {
            t: [0.0, 0.0, 2.0],
            ..Pose::IDENTITY
        },
        false,
    );
    for (tag, d) in [(u32::MAX, 2.0), (0, 5.0)] {
        s.relate(
            Relation::PointPlane {
                a: (b, [0.0; 3]),
                b: (g, [0.0; 3], [0.0, 0.0, 1.0]),
                d,
            },
            tag,
        );
    }
    let map = s.tag_residuals();
    assert_eq!(map.len(), 2);
    assert!(map[&u32::MAX].abs() < 1e-12);
    assert!((map[&0] - 3.0).abs() < 1e-12);
    let dense = s.residuals_by_tag();
    assert!(dense.len() <= s.relations.len(), "{}", dense.len());
    assert!((dense[0] - 3.0).abs() < 1e-12);
}
