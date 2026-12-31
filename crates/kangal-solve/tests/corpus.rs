// SPDX-License-Identifier: AGPL-3.0-or-later
//! The solver test corpus on raw equations (docs/design/solver.md §9). Families
//! are generated over sizes, positions and orientations; every test reports how
//! many cases it ran, and `corpus_size` checks that the total stays
//! large.

use kangal_solve::{Affine, Equation, Kind, Options, ParamId, Point, Status, System};
use std::f64::consts::{FRAC_PI_2, PI};
use std::sync::atomic::{AtomicUsize, Ordering};

static CASES: AtomicUsize = AtomicUsize::new(0);

fn case() {
    CASES.fetch_add(1, Ordering::Relaxed);
}

/// Deterministic pseudo-random numbers.
struct Rng(u64);

impl Rng {
    fn unit(&mut self) -> f64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (self.0 >> 11) as f64 / (1u64 << 53) as f64
    }

    fn range(&mut self, lo: f64, hi: f64) -> f64 {
        lo + (hi - lo) * self.unit()
    }
}

/// A tiny sketch-like builder over raw equations; one tag per constraint.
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

    fn fixed_point(&mut self, x: f64, y: f64) -> Point {
        (self.sys.fixed(x), self.sys.fixed(y))
    }

    fn at(&self, p: Point) -> (f64, f64) {
        (self.sys.value(p.0), self.sys.value(p.1))
    }

    fn next_tag(&mut self) -> u32 {
        self.tag += 1;
        self.tag
    }

    fn eq(&mut self, kind: Kind) -> u32 {
        let t = self.next_tag();
        self.sys.add(Equation::new(kind, t));
        t
    }

    fn linear(&mut self, terms: Vec<(ParamId, f64)>, constant: f64) -> u32 {
        self.eq(Kind::Linear(Affine { terms, constant }))
    }

    fn horizontal(&mut self, a: Point, b: Point) -> u32 {
        self.linear(vec![(a.1, 1.0), (b.1, -1.0)], 0.0)
    }

    fn vertical(&mut self, a: Point, b: Point) -> u32 {
        self.linear(vec![(a.0, 1.0), (b.0, -1.0)], 0.0)
    }

    fn coincident(&mut self, a: Point, b: Point) -> u32 {
        let t = self.next_tag();
        for (u, v) in [(a.0, b.0), (a.1, b.1)] {
            self.sys.add(Equation::new(
                Kind::Linear(Affine {
                    terms: vec![(u, 1.0), (v, -1.0)],
                    constant: 0.0,
                }),
                t,
            ));
        }
        t
    }

    fn distance(&mut self, p: Point, q: Point, d: f64) -> u32 {
        self.eq(Kind::Distance {
            p,
            q,
            d: Affine::value(d),
        })
    }

    fn current_angle(&self, a1: Point, b1: Point, a2: Point, b2: Point) -> f64 {
        let (pa1, pb1, pa2, pb2) = (self.at(a1), self.at(b1), self.at(a2), self.at(b2));
        let e1 = (pb1.0 - pa1.0, pb1.1 - pa1.1);
        let e2 = (pb2.0 - pa2.0, pb2.1 - pa2.1);
        (e1.0 * e2.1 - e1.1 * e2.0).atan2(e1.0 * e2.0 + e1.1 * e2.1)
    }

    fn angle(&mut self, a1: Point, b1: Point, a2: Point, b2: Point, angle: f64) -> u32 {
        self.eq(Kind::Angle {
            a1,
            b1,
            a2,
            b2,
            angle,
        })
    }

    /// Parallel, on the branch (same or opposite direction) the geometry is on.
    fn parallel(&mut self, a1: Point, b1: Point, a2: Point, b2: Point) -> u32 {
        let now = self.current_angle(a1, b1, a2, b2);
        let target = if now.abs() <= FRAC_PI_2 { 0.0 } else { PI };
        self.angle(a1, b1, a2, b2, target)
    }

    /// Perpendicular, on the side (±90°) the geometry is on.
    fn perpendicular(&mut self, a1: Point, b1: Point, a2: Point, b2: Point) -> u32 {
        let now = self.current_angle(a1, b1, a2, b2);
        self.angle(a1, b1, a2, b2, FRAC_PI_2.copysign(now))
    }

    /// Distance `d` of `p` from line `a b`, on the side `p` is on now.
    fn point_line(&mut self, p: Point, a: Point, b: Point, d: f64) -> u32 {
        let (pp, pa, pb) = (self.at(p), self.at(a), self.at(b));
        let side = ((pb.0 - pa.0) * (pp.1 - pa.1) - (pb.1 - pa.1) * (pp.0 - pa.0)).signum();
        self.eq(Kind::PointLine {
            p,
            a,
            b,
            d: Affine::value(side * d),
        })
    }

    fn solve(&mut self) -> kangal_solve::Report {
        self.sys.solve(&Options::default())
    }

    fn dist(&self, p: Point, q: Point) -> f64 {
        let (a, b) = (self.at(p), self.at(q));
        ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
    }
}

/// Every hard equation holds.
fn assert_satisfied(sk: &Sk) {
    for e in &sk.sys.equations {
        if !e.is_soft() {
            let r = e.eval(sk.sys.values()).0;
            assert!(r.abs() < 1e-8, "residual {r} of {e:?}");
        }
    }
}

/// A rectangle p0..p3 with p0 fixed at (x0, y0), sides horizontal / vertical,
/// width and height dimensioned. Returns the points and the tags of the two
/// dimensions.
fn rectangle(
    sk: &mut Sk,
    x0: f64,
    y0: f64,
    w: f64,
    h: f64,
    rng: &mut Rng,
) -> ([Point; 4], u32, u32) {
    let jitter = |rng: &mut Rng| rng.range(-0.2, 0.2) * w.min(h);
    let p0 = sk.fixed_point(x0, y0);
    let p1 = sk.point(x0 + w * 0.8 + jitter(rng), y0 + jitter(rng));
    let p2 = sk.point(x0 + w * 1.1 + jitter(rng), y0 + h * 0.9 + jitter(rng));
    let p3 = sk.point(x0 + jitter(rng), y0 + h * 1.2 + jitter(rng));
    sk.horizontal(p0, p1);
    sk.vertical(p1, p2);
    sk.horizontal(p2, p3);
    sk.vertical(p3, p0);
    let tw = sk.distance(p0, p1, w);
    let th = sk.distance(p1, p2, h);
    ([p0, p1, p2, p3], tw, th)
}

// ---- 1. single constraints on random geometry ------------------------------------

#[test]
fn single_constraints_converge_and_keep_their_branch() {
    let mut rng = Rng(1);
    for k in 0..12 {
        let r = |rng: &mut Rng| rng.range(-50.0, 50.0);
        // Distance.
        let mut sk = Sk::new();
        let (a, b) = (
            sk.point(r(&mut rng), r(&mut rng)),
            sk.point(r(&mut rng), r(&mut rng)),
        );
        let d = rng.range(1.0, 80.0);
        sk.distance(a, b, d);
        assert!(sk.solve().converged());
        assert!((sk.dist(a, b) - d).abs() < 1e-8);
        case();

        // Horizontal and vertical.
        let mut sk = Sk::new();
        let (a, b, c) = (
            sk.point(r(&mut rng), r(&mut rng)),
            sk.point(r(&mut rng), r(&mut rng)),
            sk.point(r(&mut rng), r(&mut rng)),
        );
        sk.horizontal(a, b);
        sk.vertical(b, c);
        assert!(sk.solve().converged());
        assert_satisfied(&sk);
        case();

        // Parallel and perpendicular keep the side they started on.
        let mut sk = Sk::new();
        let pts: Vec<Point> = (0..4).map(|_| sk.point(r(&mut rng), r(&mut rng))).collect();
        let before = sk.current_angle(pts[0], pts[1], pts[2], pts[3]);
        if k % 2 == 0 {
            sk.parallel(pts[0], pts[1], pts[2], pts[3]);
        } else {
            sk.perpendicular(pts[0], pts[1], pts[2], pts[3]);
        }
        assert!(sk.solve().converged());
        assert_satisfied(&sk);
        let after = sk.current_angle(pts[0], pts[1], pts[2], pts[3]);
        if k % 2 == 1 {
            assert_eq!(before.signum(), after.signum(), "perpendicular flipped");
        } else {
            assert_eq!(
                before.abs() <= FRAC_PI_2,
                after.abs() <= FRAC_PI_2,
                "parallel flipped"
            );
        }
        case();

        // Angle dimension.
        let mut sk = Sk::new();
        let pts: Vec<Point> = (0..4).map(|_| sk.point(r(&mut rng), r(&mut rng))).collect();
        let target = rng.range(-3.0, 3.0);
        sk.angle(pts[0], pts[1], pts[2], pts[3], target);
        assert!(sk.solve().converged());
        assert!((sk.current_angle(pts[0], pts[1], pts[2], pts[3]) - target).abs() < 1e-8);
        case();

        // Point–line distance stays on its side.
        let mut sk = Sk::new();
        let pts: Vec<Point> = (0..3).map(|_| sk.point(r(&mut rng), r(&mut rng))).collect();
        sk.point_line(pts[0], pts[1], pts[2], rng.range(0.5, 20.0));
        let side = |sk: &Sk| {
            let (p, a, b) = (sk.at(pts[0]), sk.at(pts[1]), sk.at(pts[2]));
            ((b.0 - a.0) * (p.1 - a.1) - (b.1 - a.1) * (p.0 - a.0)).signum()
        };
        let before = side(&sk);
        assert!(sk.solve().converged());
        assert_satisfied(&sk);
        assert_eq!(side(&sk), before);
        case();

        // Point on a circle with an unknown radius fixed by a value.
        let mut sk = Sk::new();
        let (p, c) = (
            sk.point(r(&mut rng), r(&mut rng)),
            sk.point(r(&mut rng), r(&mut rng)),
        );
        let radius = sk.sys.param(rng.range(1.0, 30.0));
        sk.eq(Kind::Distance {
            p,
            q: c,
            d: Affine::param(radius),
        });
        sk.linear(vec![(radius, 1.0)], -12.5);
        assert!(sk.solve().converged());
        assert!((sk.dist(p, c) - 12.5).abs() < 1e-8);
        case();

        // Equal lengths.
        let mut sk = Sk::new();
        let pts: Vec<Point> = (0..4).map(|_| sk.point(r(&mut rng), r(&mut rng))).collect();
        sk.eq(Kind::EqualDistance {
            p1: pts[0],
            q1: pts[1],
            p2: pts[2],
            q2: pts[3],
        });
        assert!(sk.solve().converged());
        assert!((sk.dist(pts[0], pts[1]) - sk.dist(pts[2], pts[3])).abs() < 1e-8);
        case();
    }
}

// ---- 2. fully constrained reference shapes ---------------------------------------

#[test]
fn dimensioned_rectangles_are_iso_constrained() {
    let mut rng = Rng(2);
    for k in 0..15 {
        let mut sk = Sk::new();
        let (w, h) = (rng.range(1.0, 500.0), rng.range(1.0, 500.0));
        let (x0, y0) = (rng.range(-1e3, 1e3), rng.range(-1e3, 1e3));
        let (pts, _, _) = rectangle(&mut sk, x0, y0, w, h, &mut rng);
        let report = sk.solve();
        assert!(report.converged(), "case {k}");
        assert_eq!(report.status(), Status::Iso, "case {k}");
        assert_eq!(report.dof(), 0);
        for p in pts.iter().skip(1) {
            assert!(report.determined(p.0) && report.determined(p.1));
        }
        let p2 = sk.at(pts[2]);
        assert!((p2.0 - (x0 + w)).abs() < 1e-7 && (p2.1 - (y0 + h)).abs() < 1e-7);
        case();
    }
}

#[test]
fn a_dimensioned_triangle_and_a_slot_are_iso_constrained() {
    let mut rng = Rng(3);
    for _ in 0..10 {
        // Triangle: fixed base start, base horizontal, three side lengths.
        let mut sk = Sk::new();
        let (a, b, c) = (5.0, rng.range(3.0, 7.0), rng.range(3.0, 7.0));
        let p0 = sk.fixed_point(0.0, 0.0);
        let p1 = sk.point(4.0, 0.3);
        let p2 = sk.point(2.0, 3.0);
        sk.horizontal(p0, p1);
        sk.distance(p0, p1, a);
        sk.distance(p1, p2, b);
        sk.distance(p2, p0, c);
        let report = sk.solve();
        assert_eq!(report.status(), Status::Iso);
        assert!(sk.at(p2).1 > 0.0, "the apex stays above the base");
        case();

        // Slot: two arcs (centre + two ends each) joined by two lines.
        let mut sk = Sk::new();
        let len = rng.range(10.0, 50.0);
        let r = rng.range(1.0, 5.0);
        let c1 = sk.fixed_point(0.0, 0.0);
        let c2 = sk.point(len * 1.1, 0.4);
        let (t1, t2) = (sk.point(0.2, r * 1.1), sk.point(len, r * 0.9));
        let (b1, b2) = (sk.point(-0.1, -r), sk.point(len * 0.9, -r * 1.2));
        let radius = sk.sys.param(r * 0.8);
        sk.horizontal(c1, c2);
        sk.distance(c1, c2, len);
        for (p, c) in [(t1, c1), (b1, c1), (t2, c2), (b2, c2)] {
            sk.eq(Kind::Distance {
                p,
                q: c,
                d: Affine::param(radius),
            });
        }
        sk.linear(vec![(radius, 1.0)], -r);
        sk.vertical(t1, c1);
        sk.vertical(b1, c1);
        sk.vertical(t2, c2);
        sk.vertical(b2, c2);
        let report = sk.solve();
        assert!(report.converged());
        assert_eq!(report.status(), Status::Iso, "{:?}", report.components);
        assert_satisfied(&sk);
        case();
    }
}

#[test]
fn separate_lines_joined_by_coincidences_are_iso_constrained() {
    // Each line has its own end points; corners are coincidences.
    let mut rng = Rng(12);
    for _ in 0..10 {
        let mut sk = Sk::new();
        let (w, h) = (rng.range(3.0, 60.0), rng.range(3.0, 60.0));
        let j = |rng: &mut Rng| rng.range(-0.5, 0.5);
        let origin = sk.fixed_point(0.0, 0.0);
        let corners = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)];
        let lines: Vec<(Point, Point)> = (0..4)
            .map(|i| {
                let (a, b) = (corners[i], corners[(i + 1) % 4]);
                let s = sk.point(a.0 + j(&mut rng), a.1 + j(&mut rng));
                let e = sk.point(b.0 + j(&mut rng), b.1 + j(&mut rng));
                (s, e)
            })
            .collect();
        for i in 0..4 {
            sk.coincident(lines[i].1, lines[(i + 1) % 4].0);
        }
        sk.coincident(origin, lines[0].0);
        sk.horizontal(lines[0].0, lines[0].1);
        sk.vertical(lines[1].0, lines[1].1);
        sk.horizontal(lines[2].0, lines[2].1);
        sk.vertical(lines[3].0, lines[3].1);
        sk.distance(lines[0].0, lines[0].1, w);
        sk.distance(lines[1].0, lines[1].1, h);
        let report = sk.solve();
        assert!(report.converged());
        assert_eq!(report.status(), Status::Iso);
        assert_satisfied(&sk);
        case();
    }
}

// ---- 3. under-constrained: DOF and minimum-norm moves ------------------------------

#[test]
fn degrees_of_freedom_are_counted_and_free_parts_do_not_move() {
    let mut rng = Rng(4);
    for _ in 0..15 {
        let mut sk = Sk::new();
        let w = rng.range(5.0, 100.0);
        let p0 = sk.fixed_point(0.0, 0.0);
        let p1 = sk.point(w * 0.9, 0.5);
        let p2 = sk.point(w, w * 0.4);
        let p3 = sk.point(0.3, w * 0.5);
        sk.horizontal(p0, p1);
        sk.vertical(p1, p2);
        sk.horizontal(p2, p3);
        sk.vertical(p3, p0);
        let tw = sk.distance(p0, p1, w);
        // Height not dimensioned: one degree of freedom.
        let report = sk.solve();
        assert_eq!(report.status(), Status::Under);
        assert_eq!(report.dof(), 1);
        assert!(report.determined(p1.0) && report.determined(p1.1));
        assert!(!report.determined(p2.1) && !report.determined(p3.1));
        // Changing the width moves the right side only; the height stays.
        let height = sk.at(p2).1;
        let e = sk.sys.equations.iter_mut().find(|e| e.tag == tw).unwrap();
        e.kind = Kind::Distance {
            p: p0,
            q: p1,
            d: Affine::value(w * 1.5),
        };
        assert!(sk.solve().converged());
        assert!((sk.at(p2).1 - height).abs() < 1e-9, "height kept");
        assert!((sk.at(p3).0).abs() < 1e-9 && (sk.at(p1).0 - w * 1.5).abs() < 1e-8);
        case();
    }
}

#[test]
fn unconstrained_unknowns_are_reported_free() {
    let mut sk = Sk::new();
    let a = sk.point(1.0, 2.0);
    let b = sk.point(3.0, 4.0);
    sk.horizontal(a, b);
    let report = sk.solve();
    // Two points, one equation: three degrees of freedom.
    assert_eq!(report.dof(), 3);
    assert!(!report.determined(a.0));
    case();
}

// ---- 4. redundant but consistent -------------------------------------------------

#[test]
fn redundant_constraints_are_reported_and_named() {
    let mut rng = Rng(5);
    for _ in 0..12 {
        let mut sk = Sk::new();
        let (w, h) = (rng.range(2.0, 80.0), rng.range(2.0, 80.0));
        let (pts, _, _) = rectangle(&mut sk, 0.0, 0.0, w, h, &mut rng);
        // Opposite sides parallel: implied by the horizontals and verticals.
        let extra = sk.parallel(pts[0], pts[1], pts[3], pts[2]);
        let report = sk.solve();
        assert!(report.converged());
        assert_eq!(report.status(), Status::Over);
        assert!(report.redundant().contains(&extra));
        assert_satisfied(&sk);
        case();
    }
    // The same dimension twice.
    let mut sk = Sk::new();
    let a = sk.fixed_point(0.0, 0.0);
    let b = sk.point(3.0, 1.0);
    let t1 = sk.distance(a, b, 10.0);
    let t2 = sk.distance(a, b, 10.0);
    let report = sk.solve();
    assert_eq!(report.status(), Status::Over);
    // Only the second one adds nothing.
    assert_eq!(report.redundant(), vec![t2]);
    let _ = t1;
    case();
    // Opposite sides parallel on a rectangle: the extra parallelism is the
    // one blamed, not the horizontals and verticals it repeats.
    let mut rng = Rng(7);
    let mut sk = Sk::new();
    let (pts, _, _) = rectangle(&mut sk, 0.0, 0.0, 30.0, 20.0, &mut rng);
    let extra = sk.parallel(pts[0], pts[1], pts[3], pts[2]);
    let report = sk.solve();
    assert_eq!(report.redundant(), vec![extra]);
    case();
}

#[test]
fn substituted_equalities_report_cycles_and_clashes() {
    // Three horizontals around a triangle of points: the third closes a cycle.
    for k in 0..5 {
        let mut sk = Sk::new();
        let (a, b, c) = (
            sk.point(0.0, k as f64),
            sk.point(5.0, 1.0),
            sk.point(9.0, -2.0),
        );
        sk.horizontal(a, b);
        sk.horizontal(b, c);
        let closing = sk.horizontal(c, a);
        let report = sk.solve();
        assert!(report.converged());
        assert_eq!(report.status(), Status::Over);
        assert!(report.redundant().contains(&closing));
        assert_satisfied(&sk);
        case();
    }
    // A point tied to a fixed point is determined (pinned) and moved there.
    let mut sk = Sk::new();
    let origin = sk.fixed_point(2.0, 3.0);
    let p = sk.point(7.0, -1.0);
    sk.coincident(origin, p);
    let report = sk.solve();
    assert!(report.determined(p.0) && report.determined(p.1));
    assert_eq!(sk.at(p), (2.0, 3.0));
    case();
    // Vertical between two fixed points at different x: a clash.
    let mut sk = Sk::new();
    let a = sk.fixed_point(0.0, 0.0);
    let b = sk.fixed_point(1.0, 5.0);
    let t = sk.vertical(a, b);
    let report = sk.solve();
    assert_eq!(report.status(), Status::Inconsistent);
    assert_eq!(report.conflicting(), vec![t]);
    case();
    // Through a chain: p equal to two fixed values that differ.
    let mut sk = Sk::new();
    let (f1, f2) = (sk.sys.fixed(1.0), sk.sys.fixed(2.0));
    let x = sk.sys.param(0.0);
    let t1 = sk.linear(vec![(x, 1.0), (f1, -1.0)], 0.0);
    let t2 = sk.linear(vec![(x, 1.0), (f2, -1.0)], 0.0);
    let report = sk.solve();
    assert_eq!(report.status(), Status::Inconsistent);
    assert_eq!(report.conflicting(), vec![t1, t2]);
    case();
}

// ---- 5. conflicting ----------------------------------------------------------------

#[test]
fn conflicting_constraints_fail_name_the_culprits_and_move_nothing() {
    let mut rng = Rng(6);
    for _ in 0..12 {
        let mut sk = Sk::new();
        let a = sk.fixed_point(0.0, 0.0);
        let b = sk.point(rng.range(1.0, 9.0), rng.range(-3.0, 3.0));
        let start = sk.at(b);
        let t1 = sk.distance(a, b, 40.0);
        let t2 = sk.distance(a, b, 50.0);
        let report = sk.solve();
        assert!(!report.converged());
        assert_eq!(report.status(), Status::Inconsistent);
        assert_eq!(report.conflicting(), vec![t1, t2]);
        assert_eq!(sk.at(b), start, "nothing moved");
        case();
    }
    // A triangle that violates the triangle inequality.
    for long in [25.0, 30.0, 100.0] {
        let mut sk = Sk::new();
        let p0 = sk.fixed_point(0.0, 0.0);
        let p1 = sk.point(9.0, 0.5);
        let p2 = sk.point(4.0, 3.0);
        sk.horizontal(p0, p1);
        let ta = sk.distance(p0, p1, 10.0);
        let tb = sk.distance(p1, p2, 10.0);
        let tc = sk.distance(p2, p0, long);
        let report = sk.solve();
        assert_eq!(report.status(), Status::Inconsistent);
        let culprits = report.conflicting();
        assert!(!culprits.is_empty());
        assert!(
            culprits.iter().all(|t| [ta, tb, tc].contains(t)),
            "{culprits:?}"
        );
        case();
    }
    // Two fixed points asked to be a different distance apart.
    let mut sk = Sk::new();
    let a = sk.fixed_point(0.0, 0.0);
    let b = sk.fixed_point(3.0, 4.0);
    let t = sk.distance(a, b, 6.0);
    let report = sk.solve();
    assert_eq!(report.status(), Status::Inconsistent);
    assert_eq!(report.conflicting(), vec![t]);
    case();
}

// ---- 6. degenerate input -----------------------------------------------------------

#[test]
fn degenerate_input_neither_panics_nor_produces_nan() {
    type Build = Box<dyn Fn(&mut Sk)>;
    let mut cases: Vec<Build> = Vec::new();
    // Zero-length line asked to be 5 long.
    cases.push(Box::new(|sk| {
        let a = sk.point(1.0, 1.0);
        let b = sk.point(1.0, 1.0);
        sk.distance(a, b, 5.0);
    }));
    // Parallel lines asked to be perpendicular.
    cases.push(Box::new(|sk| {
        let p: Vec<Point> = [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)]
            .iter()
            .map(|&(x, y)| sk.point(x, y))
            .collect();
        sk.angle(p[0], p[1], p[2], p[3], FRAC_PI_2);
    }));
    // Angle between zero-length directions.
    cases.push(Box::new(|sk| {
        let p: Vec<Point> = (0..4).map(|_| sk.point(2.0, 2.0)).collect();
        sk.angle(p[0], p[1], p[2], p[3], 0.5);
    }));
    // Point on a line whose ends coincide.
    cases.push(Box::new(|sk| {
        let p = sk.point(1.0, 0.0);
        let a = sk.point(0.0, 0.0);
        let b = sk.point(0.0, 0.0);
        sk.eq(Kind::PointLine {
            p,
            a,
            b,
            d: Affine::value(0.0),
        });
    }));
    // A circle of zero radius with a point on it.
    cases.push(Box::new(|sk| {
        let p = sk.point(3.0, 0.0);
        let c = sk.point(0.0, 0.0);
        sk.distance(p, c, 0.0);
    }));
    // Huge and tiny coordinates together.
    cases.push(Box::new(|sk| {
        let a = sk.fixed_point(1e6, 1e6);
        let b = sk.point(1e6 + 1e-3, 1e6);
        sk.distance(a, b, 2e-3);
    }));
    // An equation with nothing but fixed unknowns that holds.
    cases.push(Box::new(|sk| {
        let a = sk.fixed_point(0.0, 0.0);
        let b = sk.fixed_point(0.0, 5.0);
        sk.vertical(a, b);
    }));
    // No equations at all.
    cases.push(Box::new(|sk| {
        sk.point(1.0, 1.0);
    }));
    for (i, build) in cases.iter().enumerate() {
        let mut sk = Sk::new();
        build(&mut sk);
        let report = sk.solve();
        assert!(
            sk.sys.values().iter().all(|v| v.is_finite()),
            "case {i}: NaN"
        );
        // Whatever the status, a converged component satisfies its equations.
        if report.converged() {
            assert_satisfied(&sk);
        }
        case();
    }
}

// ---- 7. stability --------------------------------------------------------------------

#[test]
fn a_dimension_changed_in_small_steps_stays_on_its_branch() {
    for (seed, steps) in [(7u64, 100), (8, 100), (9, 100)] {
        let mut rng = Rng(seed);
        let mut sk = Sk::new();
        // A triangle with the apex above the base; grow one side 1 % at a time.
        let p0 = sk.fixed_point(0.0, 0.0);
        let p1 = sk.point(10.0, 0.0);
        let p2 = sk.point(5.0, rng.range(3.0, 8.0));
        sk.horizontal(p0, p1);
        sk.distance(p0, p1, 10.0);
        let tb = sk.distance(p1, p2, sk.dist(p1, p2));
        sk.distance(p2, p0, sk.dist(p2, p0));
        assert!(sk.solve().converged());
        let mut b = sk.dist(p1, p2);
        for _ in 0..steps {
            let next = b * 1.01;
            if next > 10.0 + sk.dist(p2, p0) - 1e-3 {
                break;
            }
            b = next;
            let e = sk.sys.equations.iter_mut().find(|e| e.tag == tb).unwrap();
            e.kind = Kind::Distance {
                p: p1,
                q: p2,
                d: Affine::value(b),
            };
            assert!(sk.solve().converged());
            assert!(sk.at(p2).1 > 0.0, "the apex never jumps below the base");
            case();
        }
    }
}

// ---- 8. dragging -----------------------------------------------------------------------

/// Soft equations pulling `p` towards `(x, y)`.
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
fn dragging_follows_freedom_and_respects_constraints() {
    let mut rng = Rng(10);
    for _ in 0..10 {
        // Fully constrained: the dragged corner does not move.
        let mut sk = Sk::new();
        let (w, h) = (rng.range(5.0, 50.0), rng.range(5.0, 50.0));
        let (pts, _, _) = rectangle(&mut sk, 0.0, 0.0, w, h, &mut rng);
        assert!(sk.solve().converged());
        let before = sk.at(pts[2]);
        drag(&mut sk, pts[2], w + 30.0, h + 30.0);
        let report = sk.solve();
        assert!(report.converged());
        assert_eq!(
            report.status(),
            Status::Iso,
            "soft equations are not diagnosed"
        );
        let after = sk.at(pts[2]);
        assert!((after.0 - before.0).abs() < 1e-8 && (after.1 - before.1).abs() < 1e-8);
        case();

        // Height free: the corner follows the cursor vertically only.
        let mut sk = Sk::new();
        let p0 = sk.fixed_point(0.0, 0.0);
        let p1 = sk.point(w, 0.0);
        let p2 = sk.point(w, h);
        let p3 = sk.point(0.0, h);
        sk.horizontal(p0, p1);
        sk.vertical(p1, p2);
        sk.horizontal(p2, p3);
        sk.vertical(p3, p0);
        sk.distance(p0, p1, w);
        drag(&mut sk, p2, w + 7.0, h + 11.0);
        assert!(sk.solve().converged());
        assert_satisfied(&sk);
        assert!((sk.at(p2).0 - w).abs() < 1e-8, "x is held by the width");
        assert!(
            (sk.at(p2).1 - (h + 11.0)).abs() < 1e-6,
            "y follows the cursor"
        );
        assert!(
            (sk.at(p3).1 - (h + 11.0)).abs() < 1e-6,
            "the top side comes along"
        );
        case();
    }
}

// ---- 9. determinism ------------------------------------------------------------------

#[test]
fn the_same_solve_twice_is_bit_identical() {
    for seed in 11..21 {
        let build = || {
            let mut rng = Rng(seed);
            let mut sk = Sk::new();
            let (w, h) = (rng.range(1.0, 100.0), rng.range(1.0, 100.0));
            rectangle(&mut sk, 3.0, -2.0, w, h, &mut rng);
            sk.solve();
            sk.sys.values().to_vec()
        };
        assert_eq!(build(), build());
        case();
    }
}

// ---- size of the corpus ------------------------------------------------------------

/// Runs the whole corpus once more in one thread and counts it.
#[test]
fn corpus_size() {
    CASES.store(0, Ordering::Relaxed);
    single_constraints_converge_and_keep_their_branch();
    dimensioned_rectangles_are_iso_constrained();
    a_dimensioned_triangle_and_a_slot_are_iso_constrained();
    separate_lines_joined_by_coincidences_are_iso_constrained();
    degrees_of_freedom_are_counted_and_free_parts_do_not_move();
    unconstrained_unknowns_are_reported_free();
    redundant_constraints_are_reported_and_named();
    substituted_equalities_report_cycles_and_clashes();
    conflicting_constraints_fail_name_the_culprits_and_move_nothing();
    degenerate_input_neither_panics_nor_produces_nan();
    a_dimension_changed_in_small_steps_stays_on_its_branch();
    dragging_follows_freedom_and_respects_constraints();
    the_same_solve_twice_is_bit_identical();
    let n = CASES.load(Ordering::Relaxed);
    println!("solver corpus: {n} cases");
    assert!(n >= 150, "only {n} cases");
}

/// Drag benchmark: one component (nothing to
/// decompose) of about 300 constraints, a strip of rectangles sharing sides.
/// The only height dimension is removed, so dragging the last top corner moves
/// the whole top row (about 100 unknowns). Run with
/// `cargo test -p kangal-solve --release --test corpus -- --ignored --nocapture drag_benchmark`.
#[test]
#[ignore = "benchmark; run explicitly"]
fn drag_benchmark() {
    use std::time::Instant;
    let mut sk = Sk::new();
    let base = sk.fixed_point(0.0, 0.0);
    let mut bottom = vec![sk.point(0.1, 0.0)];
    let mut top = vec![sk.point(0.0, 10.2)];
    sk.coincident(base, bottom[0]);
    sk.vertical(bottom[0], top[0]);
    let height = sk.distance(bottom[0], top[0], 10.0);
    let mut count = 3;
    let mut i = 0;
    while count + 6 <= 300 {
        i += 1;
        let b = sk.point(i as f64 * 10.0 + 0.3, 0.2);
        let t = sk.point(i as f64 * 10.0 - 0.2, 9.7);
        sk.horizontal(bottom[i - 1], b);
        sk.horizontal(top[i - 1], t);
        sk.vertical(b, t);
        sk.distance(bottom[i - 1], b, 10.0);
        sk.parallel(bottom[i - 1], top[i - 1], b, t);
        sk.eq(Kind::EqualDistance {
            p1: bottom[i - 1],
            q1: top[i - 1],
            p2: b,
            q2: t,
        });
        bottom.push(b);
        top.push(t);
        count += 6;
    }
    let report = sk.solve();
    assert!(report.converged());
    assert_eq!(
        report.status(),
        Status::Over,
        "parallels and equal heights are implied"
    );
    let params = sk.sys.values().len();
    let last = *top.last().unwrap();
    sk.sys.equations.retain(|e| e.tag != height);
    let constraints = count - 1;
    let frames = 60;
    let mut iterations = 0;
    let start = Instant::now();
    for k in 0..frames {
        let mut s = sk.sys.clone();
        let (x, y) = (sk.at(last).0, 12.0 + k as f64 * 0.25);
        for (u, v) in [(last.0, x), (last.1, y)] {
            s.add(Equation::soft(
                Kind::Linear(Affine {
                    terms: vec![(u, 1.0)],
                    constant: -v,
                }),
                u32::MAX,
                1e-3,
            ));
        }
        let r = s.solve(&Options {
            diagnose: false,
            ..Options::default()
        });
        assert!(r.converged());
        iterations += r.components.iter().map(|c| c.iterations).max().unwrap_or(0);
        s.equations.truncate(sk.sys.equations.len());
        sk.sys = s;
        assert!(
            (sk.at(top[0]).1 - y).abs() < 1e-6,
            "the whole top row follows"
        );
    }
    let ms = start.elapsed().as_secs_f64() * 1000.0 / frames as f64;
    let start = Instant::now();
    let report = sk.solve();
    let diagnose_ms = start.elapsed().as_secs_f64() * 1000.0;
    assert_eq!(report.dof(), 1);
    println!(
        "drag benchmark: {constraints} constraints, {params} unknowns, one component: {ms:.2} ms per drag step ({:.1} Newton iterations); full solve with diagnosis {diagnose_ms:.2} ms",
        iterations as f64 / frames as f64
    );
}
