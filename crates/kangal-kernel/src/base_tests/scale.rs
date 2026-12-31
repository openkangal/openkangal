// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of [`Scaling`] and [`Solid::scaled`].

use super::transform::{close, crossing_cylinders, frame_at, prism_with_holes, solids, v, N};
use crate::boolean;
use crate::brep::Solid;
use crate::check::{check_solid, check_solid_deep};
use crate::curve::Circle;
use crate::curve::Curve;
use crate::curve::Ellipse;
use crate::geom::Frame;
use crate::geom::Plane;
use crate::measure::solid_properties;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};
use crate::surface::Surface;
use crate::tess::tessellate_with;
use crate::testing::assert_watertight;
use crate::transform::scale::{ParamMap, NOT_AXIAL, NOT_UNIFORM};
use crate::transform::Transform;
use crate::transform::*;
use crate::DVec2;
use crate::DVec3;
use std::f64::consts::PI;

fn exact_volume(s: &Solid) -> f64 {
    let p = solid_properties(s).unwrap();
    p.volume
}

fn mesh_volume(s: &Solid) -> f64 {
    tessellate_with(s, N).volume()
}

/// The invariants of a scaled solid: valid (deep), closed, same topology and
/// indices, vertices and edge midpoints are the images, face points lie on
/// the new surfaces with the outward normal of the image.
fn assert_scaled(name: &str, s: &Solid, r: &Solid, sc: &Scaling, eps: f64) {
    assert_eq!(check_solid(r), Ok(()), "{name}");
    assert_eq!(check_solid_deep(r), Ok(()), "{name}");
    assert!(r.is_closed(), "{name}");
    assert_eq!(r.euler(), s.euler(), "{name}");
    assert_watertight(&tessellate_with(r, N));
    assert_eq!(r.vertices.len(), s.vertices.len(), "{name}");
    assert_eq!(r.edges.len(), s.edges.len(), "{name}");
    assert_eq!(r.faces.len(), s.faces.len(), "{name}");
    assert_eq!(r.shells, s.shells, "{name}");
    assert_eq!(r.lumps, s.lumps, "{name}");
    for (a, b) in s.vertices.iter().zip(&r.vertices) {
        assert!(close(sc.point(*a), *b, 1e-9), "{name}");
    }
    for (a, b) in s.edges.iter().zip(&r.edges) {
        assert_eq!((a.start, a.end, a.seam), (b.start, b.end, b.seam), "{name}");
        let pa = sc.point(a.eval(0.5 * (a.t0 + a.t1)));
        // Parameter maps are affine except for intersection curves under an
        // affinity, where the image of the middle is still on the edge.
        let affine = sc.is_similarity() || !matches!(a.curve, Curve::Intersection(_));
        let tb = if affine {
            0.5 * (b.t0 + b.t1)
        } else {
            b.curve.project_in(pa, b.t0, b.t1)
        };
        let pb = b.eval(tb);
        assert!(close(pa, pb, eps), "{name}: {pa} {pb}");
        assert!(b.t0 < tb && tb < b.t1, "{name}");
    }
    // The image of the outward normal n is along L⁻ᵀ n.
    let k = sc.factor();
    let inv_t = |n: DVec3| match sc.direction() {
        None => n,
        Some(d) => n + d * ((1.0 / k - 1.0) * n.dot(d)),
    };
    for (a, b) in s.faces.iter().zip(&r.faces) {
        assert_eq!(a.reversed, b.reversed, "{name}");
        assert_eq!(a.loops, b.loops, "{name}");
        for uv in [DVec2::new(0.3, 0.2), DVec2::new(1.1, -0.4)] {
            let p = sc.point(a.surface.eval(uv));
            let q = sc.map_uv(&a.surface, uv).unwrap();
            assert!(close(p, b.surface.eval(q), 1e-9), "{name}");
            let want = inv_t(a.normal(uv)).normalize();
            assert!(close(want, b.normal(q), 1e-9), "{name}");
        }
    }
}

#[test]
fn constructors_refuse_non_positive_factors() {
    let c = v(1.0, 2.0, 3.0);
    assert!(Scaling::uniform(c, 2.0).is_some());
    for k in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(Scaling::uniform(c, k).is_none(), "{k}");
        assert!(Scaling::along(c, DVec3::Z, k).is_none(), "{k}");
    }
    assert!(Scaling::along(c, DVec3::ZERO, 2.0).is_none());
    assert!(Scaling::uniform(DVec3::splat(f64::NAN), 2.0).is_none());
    let s = Scaling::about_plane(&Plane::ZX, 3.0).unwrap();
    assert_eq!(s.direction(), Some(DVec3::Y));
    // The plane stays fixed, distances from it triple.
    assert!(close(s.point(v(1.0, 0.0, 2.0)), v(1.0, 0.0, 2.0), 0.0));
    assert!(close(s.point(v(1.0, 2.0, 2.0)), v(1.0, 6.0, 2.0), 1e-15));
    let u = Scaling::uniform(c, 2.0).unwrap();
    assert!(close(u.point(v(2.0, 2.0, 3.0)), v(3.0, 2.0, 3.0), 1e-15));
    assert_eq!(u.vector(DVec3::X), v(2.0, 0.0, 0.0));
    assert!(u.is_similarity() && !s.is_similarity());
    assert!(Scaling::along(c, DVec3::X, 1.0).unwrap().is_similarity());
}

#[test]
fn uniform_scaling_of_every_solid() {
    let scalings = [
        ("x2.5", Scaling::uniform(v(1.0, -2.0, 3.0), 2.5).unwrap()),
        ("x0.4", Scaling::uniform(v(-3.0, 2.0, 1.0), 0.4).unwrap()),
        ("x1", Scaling::uniform(v(7.0, 0.0, 0.0), 1.0).unwrap()),
    ];
    for (sname, s) in solids() {
        let marched = sname.starts_with("marched");
        let vol = mesh_volume(&s);
        for (kname, sc) in &scalings {
            let name = format!("{sname} / {kname}");
            let k = sc.factor();
            let r = s.scaled(sc).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_scaled(&name, &s, &r, sc, 1e-7 * k.max(1.0));
            let want = vol * k.powi(3);
            let eps = if marched { 1e-4 } else { 1e-9 } * want;
            assert!((mesh_volume(&r) - want).abs() <= eps, "{name}");
            // Every curve and surface keeps its class.
            for (a, b) in s.edges.iter().zip(&r.edges) {
                assert_eq!(
                    std::mem::discriminant(&a.curve),
                    std::mem::discriminant(&b.curve),
                    "{name}"
                );
            }
            for (a, b) in s.faces.iter().zip(&r.faces) {
                assert_eq!(
                    std::mem::discriminant(&a.surface),
                    std::mem::discriminant(&b.surface),
                    "{name}"
                );
            }
            // Scaling back restores the original.
            let back = r
                .scaled(&Scaling::uniform(sc.center(), 1.0 / k).unwrap())
                .unwrap();
            for (a, b) in s.vertices.iter().zip(&back.vertices) {
                assert!(close(*a, *b, 1e-9), "{name}");
            }
        }
    }
}

#[test]
fn uniform_volumes_match_closed_forms() {
    let f = frame_at(1.0, -2.0, 3.0);
    let sc = Scaling::uniform(v(4.0, 4.0, -1.0), 1.5).unwrap();
    let k3 = 1.5f64.powi(3);
    let cases = [
        (make_box(&f, 4.0, 5.0, 6.0).unwrap(), 120.0),
        (make_cylinder(&f, 2.0, 5.0).unwrap(), PI * 4.0 * 5.0),
        (
            make_cone(&f, 2.0, 1.0, 4.0).unwrap(),
            PI * 4.0 / 3.0 * (4.0 + 2.0 + 1.0),
        ),
        (make_sphere(&f, 3.0).unwrap(), 4.0 / 3.0 * PI * 27.0),
        (make_torus(&f, 4.0, 1.0).unwrap(), 2.0 * PI * PI * 4.0),
    ];
    for (i, (s, vol)) in cases.iter().enumerate() {
        let r = s.scaled(&sc).unwrap();
        let got = exact_volume(&r);
        assert!((got - vol * k3).abs() <= 1e-9 * vol * k3, "{i}: {got}");
    }
}

#[test]
fn directional_scaling_of_planar_solids() {
    // A box turned out of every axis, scaled along an oblique direction:
    // its faces stay planes, the volume is multiplied by the factor.
    let r = Transform::rotation(v(1.0, 2.0, 3.0), v(1.0, -2.0, 0.5), 0.7).unwrap();
    let b = make_box(&frame_at(1.0, 2.0, 3.0), 4.0, 5.0, 6.0)
        .unwrap()
        .transformed(&r);
    for k in [2.0, 0.3] {
        let sc = Scaling::along(v(0.5, -1.0, 2.0), v(1.0, 1.0, 2.0), k).unwrap();
        let name = format!("box x{k}");
        let s = b.scaled(&sc).unwrap();
        assert_scaled(&name, &b, &s, &sc, 1e-9);
        assert!(
            (exact_volume(&s) - 120.0 * k).abs() <= 1e-9 * 120.0 * k,
            "{name}"
        );
    }
}

#[test]
fn directional_scaling_along_the_axis_of_cylinders_and_cones() {
    let f = frame_at(1.0, -2.0, 3.0);
    let cases = [
        ("prism with holes", prism_with_holes()),
        ("cylinder", make_cylinder(&f, 2.0, 5.0).unwrap()),
        ("cone", make_cone(&f, 2.0, 1.0, 4.0).unwrap()),
        ("apex cone", make_cone(&f, 2.0, 0.0, 4.0).unwrap()),
        ("growing cone", make_cone(&f, 0.5, 2.0, 3.0).unwrap()),
    ];
    for (sname, s) in cases {
        let vol = exact_volume(&s);
        for (k, dir) in [(1.8, DVec3::Z), (0.5, -DVec3::Z)] {
            let name = format!("{sname} x{k}");
            let sc = Scaling::along(v(0.0, 0.0, 1.0), dir, k).unwrap();
            let r = s.scaled(&sc).unwrap_or_else(|e| panic!("{name}: {e}"));
            assert_scaled(&name, &s, &r, &sc, 1e-9);
            assert!((exact_volume(&r) - k * vol).abs() <= 1e-9 * vol, "{name}");
            for (a, b) in s.faces.iter().zip(&r.faces) {
                match (a.surface.clone(), b.surface.clone()) {
                    (Surface::Cylinder(x), Surface::Cylinder(y)) => {
                        assert!((x.radius - y.radius).abs() < 1e-12, "{name}")
                    }
                    (Surface::Cone(x), Surface::Cone(y)) => {
                        let t = x.half_angle.tan() / k;
                        assert!((y.half_angle.tan() - t).abs() < 1e-12, "{name}");
                        assert!((x.radius - y.radius).abs() < 1e-12, "{name}");
                    }
                    (Surface::Plane(_), Surface::Plane(_)) => {}
                    _ => panic!("{name}: the surface changed its class"),
                }
            }
        }
    }
}

/// A cylinder along z cut by an oblique plane: ellipse edges on the
/// cylinder, scaled along its axis.
#[test]
fn directional_scaling_of_ellipse_edges() {
    let c = make_cylinder(&Frame::WORLD, 2.0, 10.0).unwrap();
    let tilt = Transform::rotation(v(0.0, 0.0, 5.0), v(1.0, 1.0, 0.0), 0.5).unwrap();
    let cut = make_box(&frame_at(-5.0, -5.0, 5.0), 10.0, 10.0, 10.0)
        .unwrap()
        .transformed(&tilt);
    let s = boolean::subtract(&c, &cut)
        .unwrap()
        .solid()
        .unwrap()
        .clone();
    assert!(s.edges.iter().any(|e| matches!(e.curve, Curve::Ellipse(_))));
    let vol = exact_volume(&s);
    for k in [2.0, 0.6] {
        let sc = Scaling::along(DVec3::ZERO, DVec3::Z, k).unwrap();
        let r = s.scaled(&sc).unwrap();
        assert_scaled("cut cylinder", &s, &r, &sc, 1e-9);
        assert!(r.edges.iter().any(|e| matches!(e.curve, Curve::Ellipse(_))));
        assert!((exact_volume(&r) - k * vol).abs() <= 1e-8 * vol, "x{k}");
    }
}

/// A circle or ellipse whose plane is oblique to the direction becomes an
/// ellipse with new principal axes; the parameter is shifted.
#[test]
fn conics_become_ellipses_with_shifted_parameters() {
    let n = v(0.3, -0.5, 1.0).normalize();
    let x = n.any_orthonormal_vector();
    let y = n.cross(x);
    let circle = Curve::Circle(Circle {
        center: v(1.0, 2.0, 3.0),
        x,
        y,
        radius: 2.0,
    });
    let ellipse = Curve::Ellipse(Ellipse {
        center: v(-1.0, 0.0, 2.0),
        x,
        y,
        a: 3.0,
        b: 1.0,
    });
    let flat = Curve::Circle(Circle {
        center: v(1.0, 2.0, 3.0),
        x: DVec3::X,
        y: DVec3::Y,
        radius: 2.0,
    });
    for k in [2.5, 0.4] {
        let sc = Scaling::along(v(0.0, 1.0, -1.0), DVec3::Z, k).unwrap();
        for (name, c) in [("circle", &circle), ("ellipse", &ellipse), ("flat", &flat)] {
            let (new, map) = sc.curve(c).unwrap();
            let ParamMap::Affine(a, b) = map else {
                panic!("{name}");
            };
            assert_eq!(a, 1.0, "{name}");
            assert_eq!(new.validate(), Ok(()), "{name}");
            match (name, &new) {
                ("flat", Curve::Circle(ci)) => {
                    assert!((ci.radius - 2.0).abs() < 1e-12);
                    assert_eq!(b, 0.0);
                }
                ("flat", _) => panic!("a circle normal to the direction stays a circle"),
                (_, Curve::Ellipse(_)) => assert!(b != 0.0, "{name}"),
                _ => panic!("{name}: {new:?}"),
            }
            for i in 0..16 {
                let t = i as f64 * 0.4;
                let want = sc.point(c.eval(t));
                assert!(close(want, new.eval(t + b), 1e-12), "{name} x{k} {t}");
            }
        }
    }
}

/// An intersection curve of a cylinder and a cone with parallel axes,
/// scaled along those axes.
#[test]
fn directional_scaling_of_a_marched_body() {
    let cyl = make_cylinder(&frame_at(0.0, 0.0, -1.0), 2.0, 6.0).unwrap();
    let cone = make_cone(&frame_at(1.5, 0.0, -2.0), 2.5, 0.8, 8.0).unwrap();
    let s = boolean::intersect(&cyl, &cone)
        .unwrap()
        .solid()
        .unwrap()
        .clone();
    assert!(s
        .edges
        .iter()
        .any(|e| matches!(e.curve, Curve::Intersection(_))));
    let vol = mesh_volume(&s);
    for k in [1.7, 0.6] {
        let sc = Scaling::along(v(0.0, 0.0, 0.5), DVec3::Z, k).unwrap();
        let r = s.scaled(&sc).unwrap();
        assert_scaled("marched", &s, &r, &sc, 1e-6);
        let got = mesh_volume(&r);
        assert!(
            (got - k * vol).abs() <= 1e-3 * vol,
            "x{k}: {got} {}",
            k * vol
        );
        // The scaled body combines with a box again.
        let b = make_box(&frame_at(-3.0, -3.0, 0.0), 6.0, 3.0, 2.0).unwrap();
        let cut = boolean::subtract(&r, &b).unwrap();
        assert_eq!(check_solid_deep(cut.solid().unwrap()), Ok(()), "x{k}");
    }
}

#[test]
fn mirrored_and_scaled() {
    let mirror = Transform::mirror(&Plane {
        origin: v(1.0, 1.0, 1.0),
        x: v(1.0, -1.0, 0.0).normalize(),
        y: v(1.0, 1.0, 1.0).cross(v(1.0, -1.0, 0.0)).normalize(),
    });
    // Uniform scaling of a mirrored part with holes and a mirrored marched
    // body.
    let sc = Scaling::uniform(v(2.0, 0.0, -1.0), 1.7).unwrap();
    for (name, s) in [
        ("prism with holes", prism_with_holes()),
        ("marched", crossing_cylinders()),
    ] {
        let m = s.transformed(&mirror);
        let r = m.scaled(&sc).unwrap();
        assert_scaled(name, &m, &r, &sc, 1e-7);
        let want = mesh_volume(&s) * 1.7f64.powi(3);
        let eps = if name == "marched" { 1e-4 } else { 1e-9 };
        assert!((mesh_volume(&r) - want).abs() <= eps * want, "{name}");
    }
    // A mirrored part scaled along the axis of its holes (the mirror in
    // z = 0 keeps the axes along z).
    let m = prism_with_holes().transformed(&Transform::mirror(&Plane::XY));
    let sc = Scaling::along(DVec3::ZERO, DVec3::Z, 2.5).unwrap();
    let r = m.scaled(&sc).unwrap();
    assert_scaled("mirrored prism", &m, &r, &sc, 1e-9);
    let want = exact_volume(&prism_with_holes()) * 2.5;
    assert!((exact_volume(&r) - want).abs() <= 1e-9 * want);
}

#[test]
fn refusals() {
    let f = frame_at(1.0, -2.0, 3.0);
    let along_z = Scaling::along(DVec3::ZERO, DVec3::Z, 2.0).unwrap();
    let along_x = Scaling::along(DVec3::ZERO, DVec3::X, 2.0).unwrap();
    let oblique = Scaling::along(DVec3::ZERO, v(1.0, 0.0, 1.0), 2.0).unwrap();
    let surface = |s: &Solid, sc: &Scaling| match s.scaled(sc) {
        Err(ScaleError::Surface { what, .. }) => what,
        other => panic!("{other:?}"),
    };
    let cyl = make_cylinder(&f, 2.0, 5.0).unwrap();
    assert_eq!(surface(&cyl, &along_x), NOT_AXIAL);
    assert_eq!(surface(&cyl, &oblique), NOT_AXIAL);
    let cone = make_cone(&f, 2.0, 1.0, 4.0).unwrap();
    assert_eq!(surface(&cone, &along_x), NOT_AXIAL);
    let sphere = make_sphere(&f, 3.0).unwrap();
    for sc in [&along_z, &along_x, &oblique] {
        assert_eq!(surface(&sphere, sc), NOT_UNIFORM);
    }
    let torus = make_torus(&f, 4.0, 1.0).unwrap();
    assert_eq!(surface(&torus, &along_z), NOT_UNIFORM);
    assert_eq!(surface(&torus, &along_x), NOT_UNIFORM);
    // Crossing cylinders: one of them is never along the direction.
    for sc in [&along_z, &along_x] {
        assert_eq!(surface(&crossing_cylinders(), sc), NOT_AXIAL);
    }
    // A factor of exactly 1 along a direction is the identity: allowed.
    let one = Scaling::along(DVec3::ZERO, DVec3::X, 1.0).unwrap();
    let r = sphere.scaled(&one).unwrap();
    assert_scaled("sphere x1", &sphere, &r, &one, 1e-12);
    // Scaled below the tolerance, or out of the model space.
    let b = make_box(&f, 4.0, 5.0, 6.0).unwrap();
    let tiny = Scaling::uniform(DVec3::ZERO, 1e-8).unwrap();
    assert!(matches!(b.scaled(&tiny), Err(ScaleError::InvalidResult(_))));
    let flat = Scaling::along(DVec3::ZERO, DVec3::Z, 1e-9).unwrap();
    assert!(matches!(b.scaled(&flat), Err(ScaleError::InvalidResult(_))));
    let huge = Scaling::uniform(DVec3::ZERO, 1e6).unwrap();
    assert_eq!(b.scaled(&huge), Err(ScaleError::OutsideModel));
    // Errors say what went wrong.
    let e = cyl.scaled(&along_x).unwrap_err().to_string();
    assert!(e.contains("along its axis"), "{e}");
}
