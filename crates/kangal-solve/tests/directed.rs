// SPDX-License-Identifier: AGPL-3.0-or-later
//! Distances measured along a direction (docs/design/solver.md §4): horizontal,
//! vertical and along a line. Exact positions, side keeping, drag, diagnosis.

use kangal_solve::{directed_value, Affine, Along, Equation, Kind, Options, Point, Status, System};

struct Sk {
    sys: System,
    tag: u32,
}

impl Sk {
    fn new() -> Sk {
        Sk {
            sys: System::new(),
            tag: 0,
        }
    }
    fn point(&mut self, x: f64, y: f64) -> Point {
        (self.sys.param(x), self.sys.param(y))
    }
    fn fixed(&mut self, x: f64, y: f64) -> Point {
        (self.sys.fixed(x), self.sys.fixed(y))
    }
    fn at(&self, p: Point) -> (f64, f64) {
        (self.sys.value(p.0), self.sys.value(p.1))
    }
    fn eq(&mut self, kind: Kind) -> u32 {
        self.tag += 1;
        self.sys.add(Equation::new(kind, self.tag));
        self.tag
    }
    /// `a.coord = b.coord` as a linear equation (horizontal: y, vertical: x).
    fn equal(&mut self, a: kangal_solve::ParamId, b: kangal_solve::ParamId) -> u32 {
        self.eq(Kind::Linear(Affine {
            terms: vec![(a, 1.0), (b, -1.0)],
            constant: 0.0,
        }))
    }
    /// A directed dimension of magnitude `d`, on the side the geometry is on.
    fn along(&mut self, p: Point, q: Point, along: Along, d: f64) -> u32 {
        let now = directed_value(self.sys.values(), &p, &q, &along);
        let side = if now < 0.0 { -1.0 } else { 1.0 };
        self.eq(Kind::DirectedDistance {
            p,
            q,
            along,
            d: Affine::value(side * d),
        })
    }
    fn set_value(&mut self, tag: u32, value: f64) {
        let e = self
            .sys
            .equations
            .iter_mut()
            .find(|e| e.tag == tag)
            .unwrap();
        if let Kind::DirectedDistance { d, .. } = &mut e.kind {
            *d = Affine::value(value);
        }
    }
    fn solve(&mut self) -> kangal_solve::Report {
        self.sys.solve(&Options::default())
    }
}

fn near(a: (f64, f64), b: (f64, f64)) {
    assert!(
        (a.0 - b.0).abs() < 1e-8 && (a.1 - b.1).abs() < 1e-8,
        "{a:?} != {b:?}"
    );
}

#[test]
fn h_and_v_distances_from_a_fixed_origin_land_on_the_expected_spot() {
    // The side of the start decides the sign; the magnitude is the same.
    let starts = [
        (3.0, 2.0, 1.0, 1.0),
        (-5.0, 4.0, -1.0, 1.0),
        (6.0, -7.0, 1.0, -1.0),
        (-2.0, -9.0, -1.0, -1.0),
    ];
    for (x, y, sx, sy) in starts {
        let mut sk = Sk::new();
        let o = sk.fixed(1.0, 2.0);
        let p = sk.point(1.0 + x, 2.0 + y);
        sk.along(p, o, Along::Horizontal, 12.0);
        sk.along(p, o, Along::Vertical, 7.0);
        let report = sk.solve();
        assert!(report.converged());
        assert_eq!(report.status(), Status::Iso);
        assert_eq!(report.dof(), 0);
        near(sk.at(p), (1.0 + sx * 12.0, 2.0 + sy * 7.0));
    }
}

#[test]
fn the_side_is_kept_over_repeated_solves_and_value_changes() {
    let mut sk = Sk::new();
    let o = sk.fixed(0.0, 0.0);
    let p = sk.point(-4.0, 3.0);
    let th = sk.along(p, o, Along::Horizontal, 10.0);
    sk.along(p, o, Along::Vertical, 5.0);
    for _ in 0..5 {
        assert!(sk.solve().converged());
        near(sk.at(p), (-10.0, 5.0));
    }
    // The stored value is signed; editing the magnitude keeps the sign.
    for m in [2.0, 30.0, 0.5] {
        sk.set_value(th, -m);
        assert!(sk.solve().converged());
        near(sk.at(p), (-m, 5.0));
    }
}

#[test]
fn zero_value_means_aligned_and_is_not_singular() {
    let mut sk = Sk::new();
    let o = sk.fixed(2.0, 2.0);
    let p = sk.point(5.0, 9.0);
    sk.along(p, o, Along::Horizontal, 0.0);
    let report = sk.solve();
    assert!(report.converged());
    assert_eq!(report.dof(), 1, "only y stays free");
    near(sk.at(p), (2.0, 9.0));
    sk.along(p, o, Along::Vertical, 0.0);
    let report = sk.solve();
    assert_eq!(report.dof(), 0);
    assert!(report.converged());
    near(sk.at(p), (2.0, 2.0));

    // A zero distance along a line, from a start that is exactly on it.
    let mut sk = Sk::new();
    let (a, b) = (sk.fixed(0.0, 0.0), sk.fixed(3.0, 4.0));
    let (p, q) = (sk.fixed(10.0, 0.0), sk.point(10.0, 0.0));
    sk.along(p, q, Along::Line { a, b }, 0.0);
    let report = sk.solve();
    assert!(report.converged());
    assert_eq!(report.dof(), 1);
    let (qx, qy) = sk.at(q);
    assert!(((10.0 - qx) * 0.6 + (0.0 - qy) * 0.8).abs() < 1e-9);
}

#[test]
fn along_a_moving_line() {
    // The line is horizontal and free to move: the projection is plain x.
    let mut sk = Sk::new();
    let a = sk.point(0.0, 0.0);
    let b = sk.point(4.0, 0.5);
    let p = sk.fixed(0.0, 0.0);
    let q = sk.point(7.0, 5.0);
    sk.equal(a.1, b.1);
    sk.eq(Kind::Distance {
        p: a,
        q: b,
        d: Affine::value(4.0),
    });
    sk.along(q, p, Along::Line { a, b }, 10.0);
    let report = sk.solve();
    assert!(report.converged());
    assert!((sk.at(q).0 - 10.0).abs() < 1e-7, "{:?}", sk.at(q));
    assert!((sk.at(b).1 - sk.at(a).1).abs() < 1e-9);

    // The line's end points are in the Jacobian: a fixed vector (6, 0) has
    // projection 6 on the unit line only when the line is parallel to it.
    let mut sk = Sk::new();
    let (a, b) = (sk.point(0.0, 0.0), sk.point(9.0, 4.0));
    let (p, q) = (sk.fixed(0.0, 0.0), sk.fixed(6.0, 0.0));
    sk.eq(Kind::Distance {
        p: a,
        q: b,
        d: Affine::value(10.0),
    });
    sk.along(q, p, Along::Line { a, b }, 6.0);
    let report = sk.solve();
    assert!(report.converged());
    let (ax, ay) = sk.at(a);
    let (bx, _) = sk.at(b);
    assert!(((bx - ax) / 10.0 - 1.0).abs() < 1e-7, "line now horizontal");
    assert!(ay.is_finite());
}

#[test]
fn a_rectangle_dimensioned_only_by_h_and_v_distances_is_fully_defined() {
    for (w, h) in [(30.0, 20.0), (7.5, 40.0)] {
        let mut sk = Sk::new();
        let o = sk.fixed(0.0, 0.0);
        let p1 = sk.point(w * 0.8, 0.3);
        let p2 = sk.point(w * 1.1, h * 0.9);
        let p3 = sk.point(-0.2, h * 1.2);
        sk.equal(o.1, p1.1);
        sk.equal(p1.0, p2.0);
        sk.equal(p2.1, p3.1);
        sk.equal(p3.0, o.0);
        sk.along(p1, o, Along::Horizontal, w);
        sk.along(p2, o, Along::Vertical, h);
        let report = sk.solve();
        assert!(report.converged());
        assert_eq!(report.status(), Status::Iso);
        assert_eq!(report.dof(), 0);
        near(sk.at(p1), (w, 0.0));
        near(sk.at(p2), (w, h));
        near(sk.at(p3), (0.0, h));
    }
}

#[test]
fn h_v_and_full_distance_together_are_redundant() {
    let mut sk = Sk::new();
    let o = sk.fixed(0.0, 0.0);
    let p = sk.point(2.0, 2.0);
    let th = sk.along(p, o, Along::Horizontal, 3.0);
    let tv = sk.along(p, o, Along::Vertical, 4.0);
    let td = sk.eq(Kind::Distance {
        p,
        q: o,
        d: Affine::value(5.0),
    });
    let report = sk.solve();
    assert!(report.converged());
    assert_eq!(report.status(), Status::Over);
    // The full distance, made last, is the one that adds nothing.
    assert_eq!(report.redundant(), vec![td]);
    let _ = (th, tv);
    near(sk.at(p), (3.0, 4.0));
}

#[test]
fn inconsistent_combinations_are_reported() {
    // A vertical constraint (equal x) against a non-zero horizontal distance.
    let mut sk = Sk::new();
    let o = sk.fixed(0.0, 0.0);
    let p = sk.point(2.0, 5.0);
    let tv = sk.equal(p.0, o.0);
    let th = sk.along(p, o, Along::Horizontal, 3.0);
    let report = sk.solve();
    assert_eq!(report.status(), Status::Inconsistent);
    // The vertical is merged by substitution; the dimension is the culprit named.
    let _ = tv;
    assert_eq!(report.conflicting(), vec![th]);
    // With a zero value the same pair is merely redundant.
    let mut sk = Sk::new();
    let o = sk.fixed(0.0, 0.0);
    let p = sk.point(2.0, 5.0);
    sk.equal(p.0, o.0);
    sk.along(p, o, Along::Horizontal, 0.0);
    let report = sk.solve();
    assert!(report.converged());
    assert_eq!(report.status(), Status::Over);
    // Two different horizontal distances for the same points.
    let mut sk = Sk::new();
    let o = sk.fixed(0.0, 0.0);
    let p = sk.point(2.0, 5.0);
    let t1 = sk.along(p, o, Along::Horizontal, 3.0);
    let t2 = sk.along(p, o, Along::Horizontal, 4.0);
    let report = sk.solve();
    assert_eq!(report.status(), Status::Inconsistent);
    assert_eq!(report.conflicting(), vec![t1, t2]);
    // A horizontal constraint (equal y) is compatible with a horizontal distance.
    let mut sk = Sk::new();
    let o = sk.fixed(0.0, 0.0);
    let p = sk.point(2.0, 5.0);
    sk.equal(p.1, o.1);
    sk.along(p, o, Along::Horizontal, 3.0);
    let report = sk.solve();
    assert_eq!(report.status(), Status::Iso);
    near(sk.at(p), (3.0, 0.0));
}

fn drag(sk: &mut Sk, p: Point, x: f64, y: f64) {
    for (u, v) in [(p.0, x), (p.1, y)] {
        sk.sys.add(Equation::soft(
            Kind::Linear(Affine {
                terms: vec![(u, 1.0)],
                constant: -v,
            }),
            u32::MAX,
            1e-3,
        ));
    }
}

#[test]
fn dragging_with_an_h_distance_keeps_it_and_frees_the_vertical_difference() {
    // Drag b: a comes along horizontally so the distance holds, y is free.
    let mut sk = Sk::new();
    let a = sk.point(0.0, 0.0);
    let b = sk.point(-8.0, 3.0);
    sk.along(b, a, Along::Horizontal, 8.0);
    assert!(sk.solve().converged());
    drag(&mut sk, b, -20.0, 11.0);
    assert!(sk.solve().converged());
    let (ax, ay) = sk.at(a);
    let (bx, by) = sk.at(b);
    assert!((bx - ax + 8.0).abs() < 1e-8, "H distance holds, same side");
    assert!(bx < -9.0 && by > 5.0, "b follows the cursor: {bx}, {by}");
    assert!(ax < -2.0, "a moved with it");
    assert!(ay.abs() < 5.0 + by, "the vertical difference is free");
    // Dragging far to the other side never flips the dimension.
    drag(&mut sk, b, 40.0, 0.0);
    assert!(sk.solve().converged());
    assert!(sk.at(b).0 < sk.at(a).0, "still on the left of a");
    assert!((sk.at(b).0 - sk.at(a).0 + 8.0).abs() < 1e-8);
}

#[test]
fn solving_is_deterministic() {
    let build = || {
        let mut sk = Sk::new();
        let o = sk.fixed(1.0, 1.0);
        let p = sk.point(-3.0, 4.0);
        sk.along(p, o, Along::Horizontal, 6.0);
        sk.solve();
        sk.sys.values().to_vec()
    };
    assert_eq!(build(), build());
}
