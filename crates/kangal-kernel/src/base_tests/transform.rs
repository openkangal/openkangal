// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of [`Transform`] and [`Solid::transformed`].

use crate::boolean::{self, BooleanError, BooleanResult};
use crate::brep::Solid;
use crate::check::{check_solid, check_solid_deep};
use crate::curve::Curve;
use crate::geom::Frame;
use crate::geom::Plane;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use crate::revolve::revolve;
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use crate::transform::*;
use crate::DVec2;
use crate::DVec3;
use glam::DMat3;
use std::f64::consts::PI;

pub(super) const N: usize = 64;

pub(super) fn v(x: f64, y: f64, z: f64) -> DVec3 {
    DVec3::new(x, y, z)
}

pub(super) fn frame_at(x: f64, y: f64, z: f64) -> Frame {
    Frame {
        origin: v(x, y, z),
        ..Frame::WORLD
    }
}

pub(super) fn rect(x0: f64, y0: f64, x1: f64, y1: f64) -> Vec<Curve2> {
    let p = [
        DVec2::new(x0, y0),
        DVec2::new(x1, y0),
        DVec2::new(x1, y1),
        DVec2::new(x0, y1),
    ];
    (0..4)
        .map(|i| Curve2::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect()
}

pub(super) fn prism_with_holes() -> Solid {
    let mut c = rect(0.0, 0.0, 20.0, 12.0);
    c.push(Curve2::Circle {
        center: DVec2::new(5.0, 6.0),
        radius: 2.5,
    });
    c.extend(rect(10.0, 3.0, 16.0, 9.0));
    let regs = regions(&find_loops(&c, 1e-6));
    prism(&Plane::XY, &regs, -1.0, 4.0).0
}

fn revolved(curves: &[Curve2], angle: f64) -> Solid {
    let regs = regions(&find_loops(curves, 1e-6));
    revolve(&Plane::XY, &regs, DVec2::ZERO, DVec2::new(0.0, 1.0), angle)
        .unwrap()
        .0
}

pub(super) fn crossing_cylinders() -> Solid {
    let fx = Frame {
        origin: v(-3.0, 0.0, 0.0),
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    };
    let fy = Frame {
        origin: v(0.0, -3.0, 0.0),
        x: DVec3::Z,
        y: DVec3::X,
        z: DVec3::Y,
    };
    let a = make_cylinder(&fx, 1.0, 6.0).unwrap();
    let b = make_cylinder(&fy, 0.6, 6.0).unwrap();
    let r = boolean::intersect(&a, &b).unwrap();
    r.solid().unwrap().clone()
}

fn crossing_cylinders_cut() -> Solid {
    let s = crossing_cylinders();
    let fx = Frame {
        origin: v(-3.0, 0.0, 0.0),
        x: DVec3::Y,
        y: DVec3::Z,
        z: DVec3::X,
    };
    let a = make_cylinder(&fx, 1.0, 6.0).unwrap();
    let r = boolean::subtract(
        &a,
        &s.transformed(&Transform::translation(v(0.0, 0.0, 0.3))),
    )
    .unwrap();
    r.solid().unwrap().clone()
}

pub(super) fn solids() -> Vec<(&'static str, Solid)> {
    let f = frame_at(1.0, -2.0, 3.0);
    let torus_profile = [Curve2::Circle {
        center: DVec2::new(5.0, 0.5),
        radius: 1.5,
    }];
    let ring_profile = rect(2.0, 0.0, 5.0, 4.0);
    vec![
        ("box", make_box(&f, 4.0, 5.0, 6.0).unwrap()),
        ("cylinder", make_cylinder(&f, 2.0, 5.0).unwrap()),
        ("cone", make_cone(&f, 2.0, 1.0, 4.0).unwrap()),
        ("apex cone", make_cone(&f, 2.0, 0.0, 4.0).unwrap()),
        ("sphere", make_sphere(&f, 3.0).unwrap()),
        ("torus", make_torus(&f, 4.0, 1.0).unwrap()),
        ("prism with holes", prism_with_holes()),
        ("revolved ring", revolved(&ring_profile, 2.0 * PI)),
        ("revolved part", revolved(&ring_profile, 4.0)),
        ("revolved torus", revolved(&torus_profile, 2.0 * PI)),
        ("marched", crossing_cylinders()),
        ("marched hole", crossing_cylinders_cut()),
    ]
}

fn transforms() -> Vec<(&'static str, Transform)> {
    let t = Transform::translation(v(10.0, -20.0, 30.0));
    let r = Transform::rotation(v(1.0, 2.0, 3.0), v(1.0, -2.0, 0.5), 0.7).unwrap();
    let r90 = Transform::rotation(v(0.0, 0.0, 0.0), DVec3::Z, PI / 2.0).unwrap();
    let mxy = Transform::mirror(&Plane::XY);
    let moblique = Transform::mirror(&Plane {
        origin: v(1.0, 1.0, 1.0),
        x: v(1.0, -1.0, 0.0).normalize(),
        y: v(1.0, 1.0, 1.0).cross(v(1.0, -1.0, 0.0)).normalize(),
    });
    vec![
        ("identity", Transform::identity()),
        ("translation", t),
        ("rotation", r),
        ("rotation 90", r90),
        ("mirror xy", mxy),
        ("mirror oblique", moblique),
        (
            "point symmetry",
            Transform::point_symmetry(v(2.0, 3.0, 4.0)),
        ),
        ("rotation then translation", r.then(&t)),
        ("mirror then rotation", moblique.then(&r)),
        ("translation, mirror, rotation", t.then(&mxy).then(&r)),
        ("two mirrors", mxy.then(&moblique)),
    ]
}

pub(super) fn close(a: DVec3, b: DVec3, eps: f64) -> bool {
    (a - b).length() <= eps
}

fn bounds(points: impl Iterator<Item = DVec3>) -> (DVec3, DVec3) {
    points.fold(
        (DVec3::splat(f64::MAX), DVec3::splat(f64::MIN)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    )
}

#[test]
fn constructors_and_algebra() {
    let p = v(1.0, 2.0, 3.0);
    assert_eq!(Transform::identity().point(p), p);
    assert_eq!(
        Transform::translation(v(1.0, 1.0, 1.0)).point(p),
        v(2.0, 3.0, 4.0)
    );
    // A quarter turn about the vertical line through (1, 1, 0).
    let r = Transform::rotation(v(1.0, 1.0, 0.0), DVec3::Z, PI / 2.0).unwrap();
    assert!(close(r.point(v(2.0, 1.0, 5.0)), v(1.0, 2.0, 5.0), 1e-12));
    assert!(close(r.direction(DVec3::X), DVec3::Y, 1e-12));
    assert!(!r.is_mirror());
    assert!(Transform::rotation(DVec3::ZERO, DVec3::ZERO, 1.0).is_none());
    let m = Transform::mirror(&Plane {
        origin: v(0.0, 0.0, 2.0),
        ..Plane::XY
    });
    assert!(m.is_mirror());
    assert!(close(m.point(v(1.0, 2.0, 5.0)), v(1.0, 2.0, -1.0), 1e-12));
    assert!(close(m.vector(v(1.0, 2.0, 5.0)), v(1.0, 2.0, -5.0), 1e-12));
    let s = Transform::point_symmetry(v(1.0, 1.0, 1.0));
    assert!(s.is_mirror());
    assert!(close(s.point(p), v(1.0, 0.0, -1.0), 1e-12));
    for (name, t) in transforms() {
        let id = t.then(&t.inverse());
        assert!(close(id.point(p), p, 1e-12), "{name}");
        assert_eq!(t.is_mirror(), t.inverse().is_mirror(), "{name}");
        assert!(
            Transform::from_parts(t.rot, t.translation).is_some(),
            "{name}"
        );
    }
    assert!(Transform::from_parts(DMat3::from_diagonal(v(1.0, 2.0, 1.0)), DVec3::ZERO).is_none());
    // Mirror twice is a motion; composition order is "self first".
    let mm = m.then(&m);
    assert!(!mm.is_mirror());
    assert!(close(mm.point(p), p, 1e-12));
    let tr = Transform::translation(v(1.0, 0.0, 0.0));
    assert!(close(
        tr.then(&m).point(DVec3::ZERO),
        v(1.0, 0.0, 4.0),
        1e-12
    ));
}

#[test]
fn every_solid_under_every_transform() {
    for (sname, s) in solids() {
        assert_eq!(check_solid(&s), Ok(()), "{sname}");
        let mesh = tessellate_with(&s, N);
        let vol = mesh.volume();
        assert!(vol > 0.0, "{sname}");
        let marched = sname.starts_with("marched");
        let veps = if marched { 1e-4 } else { 1e-9 } * vol;
        for (tname, t) in transforms() {
            let name = format!("{sname} / {tname}");
            let r = s.transformed(&t);
            assert_eq!(check_solid(&r), Ok(()), "{name}");
            assert_eq!(check_solid_deep(&r), Ok(()), "{name}");
            assert!(r.is_closed(), "{name}");
            assert_eq!(r.euler(), s.euler(), "{name}");
            // Tessellation: closed, same volume (and sign), bounds as the
            // moved mesh points.
            let rm = tessellate_with(&r, N);
            assert_watertight(&rm);
            assert!(
                (rm.volume() - vol).abs() <= veps,
                "{name}: {} {vol}",
                rm.volume()
            );
            let want = bounds(mesh.tris.iter().flat_map(|tr| tr.p).map(|p| t.point(p)));
            let got = bounds(rm.tris.iter().flat_map(|tr| tr.p));
            let eps = if marched { 1e-4 } else { 1e-7 };
            assert!(
                close(want.0, got.0, eps) && close(want.1, got.1, eps),
                "{name}"
            );
            // Naming rule: index i of the result is index i of the input.
            assert_eq!(r.vertices.len(), s.vertices.len(), "{name}");
            assert_eq!(r.edges.len(), s.edges.len(), "{name}");
            assert_eq!(r.faces.len(), s.faces.len(), "{name}");
            assert_eq!(r.shells, s.shells, "{name}");
            assert_eq!(r.lumps, s.lumps, "{name}");
            for (a, b) in s.vertices.iter().zip(&r.vertices) {
                assert!(close(t.point(*a), *b, 1e-9), "{name}");
            }
            for (a, b) in s.edges.iter().zip(&r.edges) {
                assert_eq!((a.start, a.end, a.seam), (b.start, b.end, b.seam), "{name}");
                assert_eq!((a.t0, a.t1), (b.t0, b.t1), "{name}");
                let tm = 0.5 * (a.t0 + a.t1);
                assert!(close(t.point(a.eval(tm)), b.eval(tm), 1e-7), "{name}");
            }
            for (a, b) in s.faces.iter().zip(&r.faces) {
                assert_eq!(a.reversed, b.reversed, "{name}");
                let sorted = |f: &crate::brep::Face| {
                    f.loops
                        .iter()
                        .map(|l| {
                            let mut e: Vec<usize> = l.iter().map(|c| c.edge).collect();
                            e.sort_unstable();
                            e
                        })
                        .collect::<Vec<_>>()
                };
                assert_eq!(sorted(a), sorted(b), "{name}");
                // The outward normal is the mirror image of the old one.
                for uv in [DVec2::new(0.3, 0.2), DVec2::new(1.1, -0.4)] {
                    let na = t.vector(a.normal(uv));
                    let nb = b.normal(t.map_uv(&a.surface, uv));
                    assert!(close(na, nb, 1e-9), "{name}");
                    let pa = t.point(a.surface.eval(uv));
                    let pb = b.surface.eval(t.map_uv(&a.surface, uv));
                    assert!(close(pa, pb, 1e-9), "{name}");
                }
            }
            // The inverse brings the original back.
            let back = r.transformed(&t.inverse());
            assert_eq!(check_solid(&back), Ok(()), "{name}");
            for (a, b) in s.vertices.iter().zip(&back.vertices) {
                assert!(close(*a, *b, 1e-8), "{name}");
            }
            for (a, b) in s.edges.iter().zip(&back.edges) {
                let tm = 0.5 * (a.t0 + a.t1);
                assert!(close(a.eval(tm), b.eval(tm), 1e-6), "{name}");
            }
            for (a, b) in s.faces.iter().zip(&back.faces) {
                let uv = DVec2::new(0.3, 0.2);
                assert!(
                    close(a.surface.eval(uv), b.surface.eval(uv), 1e-8),
                    "{name}"
                );
            }
            assert!(
                (tessellate_with(&back, N).volume() - vol).abs() <= veps,
                "{name}"
            );
        }
    }
}

#[test]
fn bounding_box_of_a_box_is_exact() {
    let s = make_box(&frame_at(1.0, 2.0, 3.0), 4.0, 5.0, 6.0).unwrap();
    let bb = |s: &Solid| bounds(tessellate_with(s, N).tris.iter().flat_map(|t| t.p));
    let (lo, hi) = bb(&s.transformed(&Transform::translation(v(1.0, 1.0, 1.0))));
    assert!(close(lo, v(2.0, 3.0, 4.0), 1e-12) && close(hi, v(6.0, 8.0, 10.0), 1e-12));
    // The mirror in x = 0 maps [1, 5] to [-5, -1].
    let m = Transform::mirror(&Plane::YZ);
    let (lo, hi) = bb(&s.transformed(&m));
    assert!(close(lo, v(-5.0, 2.0, 3.0), 1e-12) && close(hi, v(-1.0, 7.0, 9.0), 1e-12));
    // A quarter turn about z through the origin maps (x, y) to (-y, x).
    let r = Transform::rotation(DVec3::ZERO, DVec3::Z, PI / 2.0).unwrap();
    let (lo, hi) = bb(&s.transformed(&r));
    assert!(close(lo, v(-7.0, 1.0, 3.0), 1e-9) && close(hi, v(-2.0, 5.0, 9.0), 1e-9));
}

fn volume_of(r: Result<BooleanResult, BooleanError>) -> f64 {
    let r = r.unwrap();
    let s = r.solid().unwrap();
    assert_eq!(check_solid_deep(s), Ok(()));
    tessellate_with(s, N).volume()
}

#[test]
fn a_solid_and_its_moved_copy_take_part_in_booleans() {
    let b = make_box(&Frame::WORLD, 2.0, 2.0, 2.0).unwrap();
    // The mirror image in x = 1.5 spans x in [1, 3]: overlap 1 x 2 x 2.
    let plane = Plane {
        origin: v(1.5, 0.0, 0.0),
        ..Plane::YZ
    };
    let m = b.transformed(&Transform::mirror(&plane));
    assert!((volume_of(boolean::unite(&b, &m)) - 12.0).abs() < 1e-9);
    assert!((volume_of(boolean::intersect(&b, &m)) - 4.0).abs() < 1e-9);
    assert!((volume_of(boolean::subtract(&b, &m)) - 4.0).abs() < 1e-9);

    // A cylinder and its translated copy: curved faces on both sides.
    let c = make_cylinder(&frame_at(0.0, 0.0, 0.0), 2.0, 3.0).unwrap();
    let moved = c.transformed(&Transform::translation(v(2.0, 0.0, 1.0)));
    let u = volume_of(boolean::unite(&c, &moved));
    let i = volume_of(boolean::intersect(&c, &moved));
    let cv = PI * 4.0 * 3.0;
    assert!((u + i - 2.0 * cv).abs() < 1e-2 * cv, "{u} {i}");

    // A sphere and its point-symmetric copy.
    let sp = make_sphere(&frame_at(0.0, 0.0, 0.0), 2.0).unwrap();
    let sp2 = sp.transformed(&Transform::point_symmetry(v(1.0, 0.0, 0.0)));
    let u = volume_of(boolean::unite(&sp, &sp2));
    let i = volume_of(boolean::intersect(&sp, &sp2));
    let sv = 4.0 / 3.0 * PI * 8.0;
    assert!((u + i - 2.0 * sv).abs() < 1e-2 * sv, "{u} {i}");
}

#[test]
fn a_marched_boolean_result_can_be_moved_and_combined_again() {
    let s = crossing_cylinders();
    assert!(s
        .edges
        .iter()
        .any(|e| matches!(e.curve, Curve::Intersection(_))));
    let mirrored = s.transformed(&Transform::mirror(&Plane::XY));
    assert_eq!(check_solid_deep(&mirrored), Ok(()));
    // The body is symmetric in z = 0, so its mirror image is itself.
    let vol = tessellate_with(&s, N).volume();
    let u = volume_of(boolean::unite(&s, &mirrored));
    assert!((u - vol).abs() < 1e-3 * vol, "{u} {vol}");
}
