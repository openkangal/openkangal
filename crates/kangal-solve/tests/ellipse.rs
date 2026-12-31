// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ellipse equations (docs/design/sketch-ellipse.md): a point on the
//! ellipse, a line tangent to it, the tangent direction at a point. Exact
//! positions, degrees of freedom and diagnosis on small sketches.

use kangal_solve::{Affine, Ellipse, Equation, Kind, Options, ParamId, Point, Status, System};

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
    fn value(&mut self, p: ParamId, v: f64) -> u32 {
        self.eq(Kind::Linear(Affine {
            terms: vec![(p, 1.0)],
            constant: -v,
        }))
    }
    fn fix_point(&mut self, p: Point, x: f64, y: f64) {
        self.value(p.0, x);
        self.value(p.1, y);
    }
    fn solve(&mut self) -> kangal_solve::Report {
        self.sys.solve(&Options {
            diagnose: true,
            ..Options::default()
        })
    }
}

fn near(a: (f64, f64), b: (f64, f64)) {
    assert!(
        (a.0 - b.0).abs() < 1e-8 && (a.1 - b.1).abs() < 1e-8,
        "{a:?} != {b:?}"
    );
}

/// An ellipse centred at (10, 5), first semi-axis 30 along x, second 12,
/// all of it fixed by plain values.
fn fixed_ellipse(sk: &mut Sk) -> Ellipse {
    let center = sk.point(9.0, 4.0);
    let major = sk.point(41.0, 6.0);
    let minor = sk.sys.param(10.0);
    sk.fix_point(center, 10.0, 5.0);
    sk.fix_point(major, 40.0, 5.0);
    sk.value(minor, 12.0);
    Ellipse {
        center,
        major,
        minor,
    }
}

fn level(sk: &Sk, p: Point) -> f64 {
    let (x, y) = sk.at(p);
    ((x - 10.0) / 30.0).powi(2) + ((y - 5.0) / 12.0).powi(2)
}

#[test]
fn a_point_pulled_onto_a_fixed_ellipse_lands_on_it_with_one_freedom_left() {
    let mut sk = Sk::new();
    let e = fixed_ellipse(&mut sk);
    let p = sk.point(35.0, 15.0);
    sk.eq(Kind::PointEllipse { p, e });
    let r = sk.solve();
    assert!(r.converged());
    assert!((level(&sk, p) - 1.0).abs() < 1e-9, "{}", level(&sk, p));
    assert_eq!(r.dof(), 1);
    // Its x fixed too: one point of the upper half.
    sk.value(p.0, 25.0);
    let r = sk.solve();
    assert!(r.converged());
    assert_eq!(r.status(), Status::Iso);
    let y = 5.0 + 12.0 * (1.0 - 0.25_f64).sqrt();
    near(sk.at(p), (25.0, y));
}

#[test]
fn a_point_on_a_tilted_ellipse_follows_its_axis() {
    // First semi-axis 20 at 30 degrees from the centre (0, 0), second 8.
    let mut sk = Sk::new();
    let center = sk.fixed(0.0, 0.0);
    let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let major = sk.fixed(20.0 * c, 20.0 * s);
    let minor = sk.sys.fixed(8.0);
    let e = Ellipse {
        center,
        major,
        minor,
    };
    // The point at eccentric angle 90 degrees is 8 along the axis normal.
    let p = sk.point(-3.0, 9.0);
    sk.eq(Kind::PointEllipse { p, e });
    // On the line through the centre along the second axis.
    let q = sk.fixed(-s, c);
    sk.eq(Kind::PointLine {
        p,
        a: center,
        b: q,
        d: Affine::value(0.0),
    });
    assert!(sk.solve().converged());
    near(sk.at(p), (-8.0 * s, 8.0 * c));
}

#[test]
fn a_line_held_tangent_to_an_ellipse_touches_it_on_the_kept_side() {
    for side in [1.0, -1.0] {
        let mut sk = Sk::new();
        let e = fixed_ellipse(&mut sk);
        // A horizontal line, its start's x fixed: tangency sets its height.
        let a = sk.point(0.0, 20.0 * side);
        let b = sk.point(30.0, 21.0 * side);
        sk.value(a.0, 0.0);
        sk.value(b.0, 30.0);
        sk.eq(Kind::Linear(Affine {
            terms: vec![(a.1, 1.0), (b.1, -1.0)],
            constant: 0.0,
        }));
        // Line a → b runs +x: the ellipse is on its right when above it.
        sk.eq(Kind::LineEllipse {
            a,
            b,
            e,
            side: -side,
        });
        let r = sk.solve();
        assert!(r.converged());
        assert_eq!(r.status(), Status::Iso);
        near(sk.at(a), (0.0, 5.0 + 12.0 * side));
    }
}

#[test]
fn a_slanted_tangent_line_touches_at_the_point_of_equal_slope() {
    let mut sk = Sk::new();
    let e = fixed_ellipse(&mut sk);
    // Slope 1 line through a point whose x is free, tangent below-right.
    let a = sk.point(0.0, -40.0);
    let b = sk.point(10.0, -30.0);
    sk.value(a.0, 0.0);
    sk.value(b.0, 10.0);
    sk.eq(Kind::Linear(Affine {
        terms: vec![(b.1, 1.0), (a.1, -1.0)],
        constant: -10.0,
    }));
    sk.eq(Kind::LineEllipse { a, b, e, side: 1.0 });
    assert!(sk.solve().converged());
    // Support distance along the normal (-1, 1)/√2: √(900 + 144)/√2·√2.
    let support = (900.0f64 + 144.0).sqrt() / 2f64.sqrt();
    let (x, y) = sk.at(a);
    let dist = (-(10.0 - x) + (5.0 - y)) / 2f64.sqrt();
    assert!((dist - support).abs() < 1e-9, "{dist} vs {support}");
}

#[test]
fn a_line_drawn_from_a_point_of_the_ellipse_turns_tangent_there() {
    let mut sk = Sk::new();
    let e = fixed_ellipse(&mut sk);
    // A line from the point at x = 25 on the upper half, its end free.
    let a = sk.point(25.0, 15.0);
    let b = sk.point(45.0, 20.0);
    sk.eq(Kind::PointEllipse { p: a, e });
    sk.value(a.0, 25.0);
    sk.eq(Kind::EllipseAngle {
        p: a,
        e,
        a,
        b,
        angle: std::f64::consts::PI,
    });
    // Its length 10.
    sk.eq(Kind::Distance {
        p: a,
        q: b,
        d: Affine::value(10.0),
    });
    let r = sk.solve();
    assert!(r.converged());
    assert_eq!(r.status(), Status::Iso);
    // Tangent at (x, y): direction (-a² (y - yc), b² (x - xc)) reversed.
    let (x, y) = sk.at(a);
    let (bx, by) = sk.at(b);
    let t = (-(900.0) * (y - 5.0), 144.0 * (x - 10.0));
    let cross = t.0 * (by - y) - t.1 * (bx - x);
    let dot = t.0 * (bx - x) + t.1 * (by - y);
    assert!(cross.abs() < 1e-6 * dot.abs(), "{cross} {dot}");
    assert!(dot < 0.0, "reversed tangent");
}

#[test]
fn a_free_ellipse_has_five_freedoms_and_a_second_semi_axis_conflict_is_named() {
    let mut sk = Sk::new();
    let center = sk.point(0.0, 0.0);
    let major = sk.point(10.0, 0.0);
    let minor = sk.sys.param(4.0);
    let e = Ellipse {
        center,
        major,
        minor,
    };
    let p = sk.point(0.0, 4.0);
    sk.eq(Kind::PointEllipse { p, e });
    let r = sk.solve();
    assert!(r.converged());
    // Ellipse 5 + point 2 - 1 equation.
    assert_eq!(r.dof(), 6);
    // Point fixed at (0, 4) and the second semi-axis asked to be 6 with
    // the axis horizontal through the origin: inconsistent.
    sk.fix_point(center, 0.0, 0.0);
    sk.eq(Kind::Linear(Affine {
        terms: vec![(major.1, 1.0)],
        constant: 0.0,
    }));
    sk.fix_point(p, 0.0, 4.0);
    let t = sk.value(minor, 6.0);
    let r = sk.solve();
    assert_eq!(r.status(), Status::Inconsistent);
    assert!(r.conflicting().contains(&t), "{:?}", r.conflicting());
}
