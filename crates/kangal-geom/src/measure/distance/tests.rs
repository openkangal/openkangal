// SPDX-License-Identifier: AGPL-3.0-or-later
//! Closest points against closed forms.

use super::*;
use crate::boolean::subtract;
use crate::curve::tests::Lcg;
use crate::curve::{Circle, Line};
use crate::geom::Frame;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};
use crate::surface::{Cone, Cylinder, Sphere, Torus};
use std::f64::consts::PI;

#[track_caller]
fn near(a: f64, b: f64, tol: f64) {
    assert!((a - b).abs() <= tol, "{a} vs {b}");
}

fn at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: DVec3::new(x, y, z),
        ..Frame::WORLD
    }
}

/// The face of `s` whose outward plane has normal `n` and contains `p`.
fn plane_face(s: &Solid, n: DVec3, p: DVec3) -> usize {
    (0..s.faces.len())
        .find(|&f| {
            s.faces[f].plane().is_some_and(|pl| {
                pl.normal().dot(n) > 0.999 && pl.normal().dot(p - pl.origin).abs() < 1e-9
            })
        })
        .unwrap_or_else(|| panic!("no face {n} at {p}"))
}

fn kind_face(s: &Solid, f: fn(&Surface) -> bool) -> Vec<usize> {
    (0..s.faces.len())
        .filter(|&i| f(&s.faces[i].surface))
        .collect()
}

fn face(s: &Solid, f: usize) -> Target<'_> {
    Target::Face { solid: s, face: f }
}

#[test]
fn surface_candidates_contain_the_nearest_point() {
    let mut rng = Lcg(7);
    let f = Frame::new(
        DVec3::new(1.0, -2.0, 0.5),
        DVec3::new(0.2, 0.3, 0.9).normalize(),
        DVec3::X,
    )
    .unwrap();
    let surfaces = [
        Surface::Plane(crate::geom::Plane {
            origin: f.origin,
            x: f.x,
            y: f.y,
        }),
        Surface::Cylinder(Cylinder {
            frame: f,
            radius: 2.0,
        }),
        Surface::Cone(Cone {
            frame: f,
            radius: 1.5,
            half_angle: 0.4,
        }),
        Surface::Sphere(Sphere {
            frame: f,
            radius: 2.5,
        }),
        Surface::Torus(Torus {
            frame: f,
            major: 3.0,
            minor: 1.0,
        }),
    ];
    for s in &surfaces {
        let dom = s.domain();
        // Brute force over a parameter grid (bounded parts of the domain).
        let clamp = |r: [f64; 2]| [r[0].max(-12.0), r[1].min(12.0)];
        let (ur, vr) = (clamp(dom.u), clamp(dom.v));
        let n = 400;
        for _ in 0..20 {
            let p = f.origin + rng.vec(6.0);
            let cands = surface_candidates(s, p);
            for q in &cands {
                assert!(s.distance(*q) < 1e-9, "{s:?}: candidate off the surface");
            }
            let best = cands
                .iter()
                .map(|q| q.distance(p))
                .fold(f64::INFINITY, f64::min);
            let mut brute = f64::INFINITY;
            for i in 0..=n {
                for j in 0..=n {
                    let uv = DVec2::new(
                        ur[0] + (ur[1] - ur[0]) * i as f64 / n as f64,
                        vr[0] + (vr[1] - vr[0]) * j as f64 / n as f64,
                    );
                    brute = brute.min(s.eval(uv).distance(p));
                }
            }
            assert!(best <= brute + 1e-12, "{s:?} at {p}: {best} > {brute}");
            assert!(
                best >= brute - 0.1,
                "{s:?} at {p}: {best} far below {brute}"
            );
        }
    }
    // A point on a cylinder's axis: every point of the circle is nearest.
    let c = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: 2.0,
    });
    for q in surface_candidates(&c, DVec3::new(0.0, 0.0, 3.0)) {
        near(q.distance(DVec3::new(0.0, 0.0, 3.0)), 2.0, 1e-12);
    }
}

#[test]
fn points_curves_and_faces_of_a_box() {
    let s = make_box(&Frame::WORLD, 80.0, 50.0, 20.0).unwrap();
    let top = plane_face(&s, DVec3::Z, DVec3::new(0.0, 0.0, 20.0));
    let bottom = plane_face(&s, -DVec3::Z, DVec3::ZERO);
    let left = plane_face(&s, -DVec3::X, DVec3::ZERO);
    let right = plane_face(&s, DVec3::X, DVec3::new(80.0, 0.0, 0.0));
    // Point over the face: straight down.
    let c = closest(&Target::Point(DVec3::new(30.0, 20.0, 27.0)), &face(&s, top)).unwrap();
    assert!(c.exact);
    near(c.distance, 7.0, 1e-12);
    assert!(c.b.distance(DVec3::new(30.0, 20.0, 20.0)) < 1e-12);
    // Beside the face: to its edge.
    let c = closest(&Target::Point(DVec3::new(90.0, 20.0, 24.0)), &face(&s, top)).unwrap();
    near(c.distance, (100.0f64 + 16.0).sqrt(), 1e-12);
    // Opposite faces: the thickness, anywhere (one pair is shown).
    let c = closest(&face(&s, top), &face(&s, bottom)).unwrap();
    assert!(c.exact);
    near(c.distance, 20.0, 1e-12);
    near((c.a - c.b).z, 20.0, 1e-12);
    let c = closest(&face(&s, left), &face(&s, right)).unwrap();
    near(c.distance, 80.0, 1e-12);
    // Adjacent faces touch.
    let c = closest(&face(&s, left), &face(&s, top)).unwrap();
    near(c.distance, 0.0, 1e-12);
    // Edge to edge: two skew edges of the box.
    let edge = |a: DVec3, b: DVec3| {
        let e = s
            .edges
            .iter()
            .find(|e| {
                let (p, q) = (s.vertices[e.start], s.vertices[e.end]);
                (p.distance(a) < 1e-9 && q.distance(b) < 1e-9)
                    || (p.distance(b) < 1e-9 && q.distance(a) < 1e-9)
            })
            .unwrap();
        Target::Curve {
            curve: e.curve.clone(),
            range: [e.t0, e.t1],
        }
    };
    let e1 = edge(DVec3::ZERO, DVec3::new(80.0, 0.0, 0.0));
    let e2 = edge(DVec3::new(0.0, 50.0, 20.0), DVec3::new(0.0, 0.0, 20.0));
    let c = closest(&e1, &e2).unwrap();
    assert!(c.exact);
    near(c.distance, 20.0, 1e-12);
    // Edge to a face it does not touch.
    let c = closest(&e1, &face(&s, top)).unwrap();
    near(c.distance, 20.0, 1e-12);
}

#[test]
fn holes_and_faces_of_a_plate() {
    let plate = make_box(&Frame::WORLD, 80.0, 50.0, 20.0).unwrap();
    let hole = |x: f64| make_cylinder(&at(x, 25.0, -5.0), 10.0 / 2.0, 30.0).unwrap();
    let s = subtract(&plate, &hole(20.0))
        .unwrap()
        .solid()
        .unwrap()
        .clone();
    let s = subtract(&s, &hole(55.0)).unwrap().solid().unwrap().clone();
    let holes = kind_face(&s, |s| matches!(s, Surface::Cylinder(_)));
    assert_eq!(holes.len(), 2);
    // Hole to hole: centre distance minus both radii.
    let c = closest(&face(&s, holes[0]), &face(&s, holes[1])).unwrap();
    assert!(c.exact, "{c:?}");
    near(c.distance, 35.0 - 10.0, 1e-9);
    // Hole to the left side: 20 − 5 from the nearer one.
    let left = plane_face(&s, -DVec3::X, DVec3::ZERO);
    let near_hole = holes
        .iter()
        .copied()
        .find(|&h| {
            let Surface::Cylinder(c) = s.faces[h].surface else {
                unreachable!()
            };
            c.frame.origin.x < 30.0
        })
        .unwrap();
    let c = closest(&face(&s, near_hole), &face(&s, left)).unwrap();
    assert!(c.exact);
    near(c.distance, 15.0, 1e-9);
    near(c.a.x, 15.0, 1e-9);
    near(c.b.x, 0.0, 1e-12);
}

#[test]
fn curved_faces_against_planes_and_points() {
    // A sphere above a tilted plate: centre distance minus radius.
    let sphere = make_sphere(&at(10.0, 10.0, 30.0), 4.0).unwrap();
    let n = DVec3::new(0.2, 0.1, 1.0).normalize();
    let plane = crate::geom::Plane {
        origin: DVec3::new(10.0, 10.0, 0.0),
        x: n.any_orthonormal_vector(),
        y: n.cross(n.any_orthonormal_vector()),
    };
    let sf = kind_face(&sphere, |s| matches!(s, Surface::Sphere(_)))[0];
    let c = closest(&face(&sphere, sf), &Target::Plane(plane)).unwrap();
    let centre = DVec3::new(10.0, 10.0, 30.0);
    near(c.distance, n.dot(centre - plane.origin).abs() - 4.0, 1e-9);
    assert!(c.exact);
    // A point inside a cone face's axis, a torus and its centre.
    let cone = make_cone(&Frame::WORLD, 3.0, 1.0, 4.0).unwrap();
    let side = kind_face(&cone, |s| matches!(s, Surface::Cone(_)))[0];
    let p = DVec3::new(0.0, 0.0, 2.0);
    let c = closest(&Target::Point(p), &face(&cone, side)).unwrap();
    // Distance from the axis point to the generator through (3, 0) and (1, 4).
    let d = {
        let (a, b) = (glam::DVec2::new(3.0, 0.0), glam::DVec2::new(1.0, 4.0));
        let q = glam::DVec2::new(0.0, 2.0);
        (b - a).perp_dot(q - a).abs() / (b - a).length()
    };
    near(c.distance, d, 1e-12);
    let torus = make_torus(&Frame::WORLD, 5.0, 1.0).unwrap();
    let tf = kind_face(&torus, |s| matches!(s, Surface::Torus(_)))[0];
    let c = closest(&Target::Point(DVec3::ZERO), &face(&torus, tf)).unwrap();
    near(c.distance, 4.0, 1e-12);
    // A circle edge and a point on its axis.
    let cyl = make_cylinder(&Frame::WORLD, 2.0, 3.0).unwrap();
    let e = cyl
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve::Circle(_)))
        .unwrap();
    let c = closest(
        &Target::Curve {
            curve: e.curve.clone(),
            range: [e.t0, e.t1],
        },
        &Target::Point(DVec3::new(0.0, 0.0, 10.0)),
    )
    .unwrap();
    let z = e.eval(e.t0).z;
    near(c.distance, (4.0 + (10.0 - z).powi(2)).sqrt(), 1e-12);
    assert!(c.exact);
}

#[test]
fn planes_and_lines() {
    let p = |o: DVec3, n: DVec3| crate::geom::Plane {
        origin: o,
        x: n.any_orthonormal_vector(),
        y: n.cross(n.any_orthonormal_vector()),
    };
    let a = Target::Plane(p(DVec3::ZERO, DVec3::Z));
    let b = Target::Plane(p(DVec3::new(3.0, 4.0, 7.0), -DVec3::Z));
    let c = closest(&a, &b).unwrap();
    near(c.distance, 7.0, 1e-12);
    let b = Target::Plane(p(
        DVec3::new(3.0, 4.0, 7.0),
        DVec3::new(1.0, 0.0, 1.0).normalize(),
    ));
    let c = closest(&a, &b).unwrap();
    near(c.distance, 0.0, 1e-12);
    assert!(c.a.z.abs() < 1e-12);
    // A segment above a plane, tilted: its lower end.
    let seg = Target::Curve {
        curve: Curve::Line(Line::through(
            DVec3::new(0.0, 0.0, 2.0),
            DVec3::new(5.0, 0.0, 9.0),
        )),
        range: [0.0, (25.0f64 + 49.0).sqrt()],
    };
    let c = closest(&seg, &a).unwrap();
    near(c.distance, 2.0, 1e-12);
    // A circle crossing the plane: distance 0.
    let circle = Target::Curve {
        curve: Curve::Circle(Circle {
            center: DVec3::new(0.0, 0.0, 1.0),
            x: DVec3::X,
            y: DVec3::Z,
            radius: 3.0,
        }),
        range: [0.0, 2.0 * PI],
    };
    let c = closest(&circle, &a).unwrap();
    near(c.distance, 0.0, 1e-12);
    assert!(c.exact);
}

#[test]
fn circles_arcs_and_segments() {
    let circle = |c: DVec3, r: f64, range: [f64; 2]| Target::Curve {
        curve: Curve::Circle(Circle {
            center: c,
            x: DVec3::X,
            y: DVec3::Y,
            radius: r,
        }),
        range,
    };
    let full = [0.0, 2.0 * PI];
    let seg = |a: DVec3, b: DVec3| Target::Curve {
        curve: Curve::Line(Line::through(a, b)),
        range: [0.0, a.distance(b)],
    };
    // Two coplanar circles apart: centre distance minus the radii.
    let c = closest(
        &circle(DVec3::ZERO, 5.0, full),
        &circle(DVec3::new(20.0, 0.0, 0.0), 3.0, full),
    )
    .unwrap();
    assert!(c.exact);
    near(c.distance, 12.0, 1e-12);
    near(c.a.x, 5.0, 1e-9);
    // Coaxial circles: the same distance everywhere.
    let c = closest(
        &circle(DVec3::ZERO, 5.0, full),
        &circle(DVec3::new(0.0, 0.0, 4.0), 5.0, full),
    )
    .unwrap();
    near(c.distance, 4.0, 1e-12);
    // A segment along Z beside a circle, and beside the left half of it.
    let line = seg(DVec3::new(8.0, 0.0, -3.0), DVec3::new(8.0, 0.0, 3.0));
    let c = closest(&circle(DVec3::ZERO, 5.0, full), &line).unwrap();
    near(c.distance, 3.0, 1e-12);
    let c = closest(&circle(DVec3::ZERO, 5.0, [0.5 * PI, 1.5 * PI]), &line).unwrap();
    near(c.distance, 89f64.sqrt(), 1e-12);
    // Skew segments: closed form.
    let c = closest(
        &seg(DVec3::new(-5.0, 0.0, 0.0), DVec3::new(5.0, 0.0, 0.0)),
        &seg(DVec3::new(0.0, -5.0, 7.0), DVec3::new(0.0, 5.0, 7.0)),
    )
    .unwrap();
    near(c.distance, 7.0, 1e-12);
    assert!(c.a.distance(DVec3::ZERO) < 1e-12);
}

/// Two balls of 100 beside each other, 1 mm into one another, their poles
/// askew: they meet in a ring of 10 about the line of the centres, which the
/// box of a few points of theirs does not reach.
#[test]
fn large_rounds_that_cross_by_little_have_no_distance() {
    let turned = |origin: DVec3| {
        let z = DVec3::new(2.0, 6.0, 3.0) / 7.0;
        let x = DVec3::new(6.0, -3.0, 2.0) / 7.0;
        Frame {
            origin,
            x,
            y: z.cross(x),
            z,
        }
    };
    let one = make_sphere(&turned(DVec3::ZERO), 100.0).unwrap();
    let other = make_sphere(&turned(DVec3::X * 199.0), 100.0).unwrap();
    let face = |s: &Solid| {
        closest(
            &Target::Face { solid: s, face: 0 },
            &Target::Face {
                solid: &other,
                face: 0,
            },
        )
    };
    near(face(&one).unwrap().distance, 0.0, 1e-6);
    // Drawn back by 101 they are 100 apart.
    let back = make_sphere(&turned(DVec3::X * -101.0), 100.0).unwrap();
    near(face(&back).unwrap().distance, 100.0, 1e-6);
}

/// Round bodies with little room between them: the nearest points are found,
/// not only approached.
#[test]
fn round_faces_that_nearly_touch() {
    let ball = |c: DVec3, r: f64| {
        let f = Frame {
            origin: c,
            ..Frame::WORLD
        };
        make_sphere(&f, r).unwrap()
    };
    let c = DVec3::new(
        12.087_542_280_405_103,
        2.245_783_462_408_956,
        -1.798_019_458_290_626_8,
    );
    let (r, q) = (7.890_942_884_286_49, 4.533_447_928_090_508);
    let near = |a: &Solid, b: &Solid, want: f64| {
        let got = solids_within(a, b, 1.0).unwrap();
        assert!((got.distance - want).abs() < 1e-9, "{got:?} {want}");
        let back = solids_within(b, a, 1.0).unwrap();
        assert!((back.distance - want).abs() < 1e-9, "{back:?} {want}");
    };
    near(&ball(DVec3::ZERO, r), &ball(c, q), c.length() - r - q);
    let block = make_box(&Frame::WORLD, 30.0, 30.0, 30.0).unwrap();
    let rod = make_cylinder(&Frame::WORLD, 6.0, 40.0).unwrap();
    for gap in [1e-2, 1e-3, 1e-4, 1e-5] {
        near(&block, &ball(DVec3::new(13.0, 12.0, 34.0 + gap), 4.0), gap);
        let d = DVec3::new(0.6, 0.8, 0.0) * (9.0 + gap);
        near(&rod, &ball(d + DVec3::Z * 17.0, 3.0), gap);
    }
}
