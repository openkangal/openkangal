// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lengths, areas, volumes and centres against closed forms.

use super::*;
use crate::boolean::{intersect, subtract};
use crate::check::check_solid;
use crate::curve::{Circle, Ellipse, Line};
use crate::geom::Frame;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};
use crate::surface::Surface;
use crate::tess::tests::{cut_cylinder, sphere_cut};
use glam::{DVec2, DVec3};
use std::f64::consts::{PI, TAU};

fn close(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * (1.0 + b.abs())
}

#[track_caller]
fn near(a: f64, b: f64, rel: f64) {
    assert!(close(a, b, rel), "{a} vs {b} (relative {rel})");
}

#[track_caller]
fn near3(a: DVec3, b: DVec3, tol: f64) {
    assert!(a.distance(b) <= tol, "{a} vs {b}");
}

/// A frame tilted and moved away from the origin, so nothing depends on the
/// world axes.
fn tilted() -> Frame {
    Frame::new(
        DVec3::new(12.0, -7.0, 31.0),
        DVec3::new(0.3, -0.5, 0.8).normalize(),
        DVec3::new(1.0, 0.2, 0.0),
    )
    .unwrap()
}

fn faces_of(s: &Solid, kind: fn(&Surface) -> bool) -> Vec<usize> {
    (0..s.faces.len())
        .filter(|&f| kind(&s.faces[f].surface))
        .collect()
}

#[test]
fn lines_and_circles_have_exact_lengths_and_ellipses_numeric_ones() {
    let l = Curve::Line(Line {
        origin: DVec3::new(1.0, 2.0, 3.0),
        dir: DVec3::new(0.0, 0.6, 0.8),
    });
    assert_eq!(curve_length(&l, -2.0, 5.5), Measured::exact(7.5));
    let c = Curve::Circle(Circle {
        center: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        radius: 4.0,
    });
    let m = curve_length(&c, 0.5, 2.0);
    assert!(m.exact);
    near(m.value, 6.0, 1e-15);
    // The perimeter of an ellipse, against a fine independent sum.
    let e = Curve::Ellipse(Ellipse {
        center: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
        a: 3.0,
        b: 2.0,
    });
    let m = curve_length(&e, 0.0, TAU);
    assert!(!m.exact);
    let n = 2_000_000;
    let reference: f64 = (0..n)
        .map(|k| {
            let t = TAU * (k as f64 + 0.5) / n as f64;
            (9.0 * t.sin().powi(2) + 4.0 * t.cos().powi(2)).sqrt()
        })
        .sum::<f64>()
        * TAU
        / n as f64;
    near(m.value, reference, 1e-12);
    // 15.865439589290589... (the complete elliptic integral).
    near(m.value, 15.865_439_589_290_59, 1e-13);
}

#[test]
fn a_box_measures_exactly() {
    let s = make_box(&tilted(), 80.0, 50.0, 20.0).unwrap();
    let p = solid_properties(&s).unwrap();
    assert!(p.exact);
    near(p.volume, 80_000.0, 1e-13);
    near(
        p.area,
        2.0 * (80.0 * 50.0 + 80.0 * 20.0 + 50.0 * 20.0),
        1e-13,
    );
    let centre = tilted().to_world(DVec3::new(40.0, 25.0, 10.0));
    near3(p.centroid, centre, 1e-10);
    for f in 0..s.faces.len() {
        let fp = face_properties(&s, f).unwrap();
        assert!(fp.exact && fp.perimeter_exact);
        let ok = [80.0 * 50.0, 80.0 * 20.0, 50.0 * 20.0]
            .iter()
            .any(|a| close(fp.area, *a, 1e-13));
        assert!(ok, "face {f}: {}", fp.area);
        // The centre of a rectangle is the mean of its corners.
        let corners: DVec3 = s.faces[f].loops[0]
            .iter()
            .map(|ce| s.vertices[s.coedge_start(*ce)])
            .sum::<DVec3>()
            / 4.0;
        near3(fp.centroid, corners, 1e-10);
    }
}

#[test]
fn a_cylinder_measures_exactly() {
    let (r, h) = (3.0, 5.0);
    let s = make_cylinder(&tilted(), r, h).unwrap();
    let p = solid_properties(&s).unwrap();
    assert!(p.exact);
    near(p.volume, PI * r * r * h, 1e-13);
    near(p.area, TAU * r * r + TAU * r * h, 1e-13);
    near3(p.centroid, tilted().to_world(DVec3::Z * h / 2.0), 1e-10);
    let side = faces_of(&s, |s| matches!(s, Surface::Cylinder(_)))[0];
    let fp = face_properties(&s, side).unwrap();
    assert!(fp.exact);
    near(fp.area, TAU * r * h, 1e-13);
    near(fp.perimeter, 2.0 * TAU * r, 1e-13);
    // The centre of area of the side lies on the axis.
    near3(fp.centroid, tilted().to_world(DVec3::Z * h / 2.0), 1e-10);
}

#[test]
fn cones_spheres_and_tori_measure_exactly() {
    let f = tilted();
    let (r0, r1, h) = (3.0, 1.0, 4.0);
    let cone = make_cone(&f, r0, r1, h).unwrap();
    let p = solid_properties(&cone).unwrap();
    assert!(p.exact);
    near(
        p.volume,
        PI * h / 3.0 * (r0 * r0 + r0 * r1 + r1 * r1),
        1e-13,
    );
    let lateral = PI * (r0 + r1) * ((r0 - r1).powi(2) + h * h).sqrt();
    near(p.area, lateral + PI * (r0 * r0 + r1 * r1), 1e-13);
    // Centre of gravity of a frustum: h (r0² + 2 r0 r1 + 3 r1²) / 4 (r0² + r0 r1 + r1²).
    let zc = h * (r0 * r0 + 2.0 * r0 * r1 + 3.0 * r1 * r1) / (4.0 * (r0 * r0 + r0 * r1 + r1 * r1));
    near3(p.centroid, f.to_world(DVec3::Z * zc), 1e-10);
    let side = faces_of(&cone, |s| matches!(s, Surface::Cone(_)))[0];
    near(face_properties(&cone, side).unwrap().area, lateral, 1e-13);

    // A cone with an apex.
    let point = make_cone(&f, 2.0, 0.0, 3.0).unwrap();
    let p = solid_properties(&point).unwrap();
    assert!(p.exact);
    near(p.volume, PI * 4.0 * 3.0 / 3.0, 1e-13);
    near(p.area, PI * 2.0 * 13f64.sqrt() + PI * 4.0, 1e-13);

    let sphere = make_sphere(&f, 2.0).unwrap();
    let p = solid_properties(&sphere).unwrap();
    assert!(p.exact);
    near(p.volume, 4.0 / 3.0 * PI * 8.0, 1e-13);
    near(p.area, 4.0 * PI * 4.0, 1e-13);
    near3(p.centroid, f.origin, 1e-10);

    let torus = make_torus(&f, 5.0, 1.0).unwrap();
    let p = solid_properties(&torus).unwrap();
    assert!(p.exact);
    near(p.volume, 2.0 * PI * PI * 5.0, 1e-13);
    near(p.area, 4.0 * PI * PI * 5.0, 1e-13);
    near3(p.centroid, f.origin, 1e-10);
}

#[test]
fn a_plate_with_a_hole_measures_exactly() {
    // The reference part: 80 x 50 x 20 with a hole of diameter 20.
    let plate = make_box(&Frame::WORLD, 80.0, 50.0, 20.0).unwrap();
    let tool = make_cylinder(
        &Frame {
            origin: DVec3::new(40.0, 25.0, -5.0),
            ..Frame::WORLD
        },
        10.0,
        30.0,
    )
    .unwrap();
    let s = subtract(&plate, &tool).unwrap().solid().unwrap().clone();
    assert_eq!(check_solid(&s), Ok(()));
    let p = solid_properties(&s).unwrap();
    assert!(p.exact);
    near(p.volume, 80_000.0 - PI * 100.0 * 20.0, 1e-13);
    let area = 2.0 * (80.0 * 50.0 - PI * 100.0) + 2.0 * (80.0 + 50.0) * 20.0 + TAU * 10.0 * 20.0;
    near(p.area, area, 1e-13);
    near3(p.centroid, DVec3::new(40.0, 25.0, 10.0), 1e-9);
    let hole = faces_of(&s, |s| matches!(s, Surface::Cylinder(_)))[0];
    let fp = face_properties(&s, hole).unwrap();
    assert!(fp.exact);
    near(fp.area, TAU * 10.0 * 20.0, 1e-13);
    // The top face: a rectangle with a round hole.
    let top = (0..s.faces.len())
        .find(|&f| {
            s.faces[f]
                .plane()
                .is_some_and(|pl| pl.normal().z > 0.5 && pl.origin.z > 10.0)
        })
        .unwrap();
    let fp = face_properties(&s, top).unwrap();
    assert!(fp.exact && fp.perimeter_exact);
    near(fp.area, 4000.0 - PI * 100.0, 1e-13);
    near(fp.perimeter, 260.0 + TAU * 10.0, 1e-13);
    near3(fp.centroid, DVec3::new(40.0, 25.0, 20.0), 1e-9);
}

#[test]
fn plane_sections_of_a_cylinder_are_exact_and_of_a_sphere_numeric() {
    let (s, volume, area) = cut_cylinder(2.0, 3.0, 0.4);
    let p = solid_properties(&s).unwrap();
    assert!(p.exact);
    near(p.volume, volume, 1e-13);
    near(p.area, area, 1e-13);
    // The ellipse edge's length is numeric: the perimeter of the top face.
    let fp = face_properties(&s, 1).unwrap();
    assert!(fp.exact && !fp.perimeter_exact);

    // A tilted cut of a sphere: the cap is bounded by a circle that is no
    // iso-parameter curve of the sphere.
    for upper in [true, false] {
        let (s, volume, area) = sphere_cut(3.0, 1.2, 0.7, upper);
        let p = solid_properties(&s).unwrap();
        assert!(!p.exact);
        near(p.volume, volume, 1e-11);
        near(p.area, area, 1e-11);
    }
}

#[test]
fn intersection_curves_give_numeric_values() {
    // Two crossing cylinders of unequal radii meet in marched curves.
    let f = Frame::new(DVec3::new(-3.0, 0.0, 0.0), DVec3::X, DVec3::Y).unwrap();
    let a = make_cylinder(&f, 1.0, 6.0).unwrap();
    let g = Frame::new(DVec3::new(0.0, -3.0, 0.0), DVec3::Y, DVec3::Z).unwrap();
    let b = make_cylinder(&g, 0.6, 6.0).unwrap();
    let i = intersect(&a, &b).unwrap().solid().unwrap().clone();
    assert!(i
        .edges
        .iter()
        .any(|e| matches!(e.curve, Curve::Intersection(_))));
    let p = solid_properties(&i).unwrap();
    assert!(!p.exact);
    // ∫ 4 √(r² − z²) √(R² − z²) dz over [−r, r], by Gauss pieces (smooth
    // after z = r sin θ).
    let (big, r) = (1.0f64, 0.6f64);
    let reference = gauss_pieces(-PI / 2.0, PI / 2.0, 400, |th| {
        let z = r * th.sin();
        [4.0 * r * th.cos() * (big * big - z * z).sqrt() * r * th.cos()]
    })[0];
    near(p.volume, reference, 1e-9);
    let mesh = crate::tess::tessellate_with(&i, 512).volume();
    near(p.volume, mesh, 1e-4);
    // Its marched edges have numeric lengths, close to a fine polyline.
    let e = i
        .edges
        .iter()
        .find(|e| matches!(e.curve, Curve::Intersection(_)))
        .unwrap();
    let m = edge_length(e);
    assert!(!m.exact);
    let n = 20_000;
    let poly: f64 = (0..n)
        .map(|k| {
            let t = |k: usize| e.t0 + (e.t1 - e.t0) * k as f64 / n as f64;
            e.eval(t(k)).distance(e.eval(t(k + 1)))
        })
        .sum();
    near(m.value, poly, 1e-7);
}

#[test]
fn a_nurbs_block_measures_numerically() {
    use crate::bspline::tests_surf::{sample_block, SAMPLE_BLOCK_VOLUME};
    let block = sample_block();
    let p = solid_properties(&block).unwrap();
    assert!(!p.exact);
    near(p.volume, SAMPLE_BLOCK_VOLUME, 1e-7);
    // `∫ u B_i(u) du` of the quadratic Bernstein polynomials, `∫ B_i = 1/3`:
    // the first moments of the volume under the biquadratic top.
    let h = [[6.0, 8.0, 7.0], [8.0, 11.0, 6.5], [7.0, 9.0, 8.0]];
    let a = [1.0 / 12.0, 1.0 / 6.0, 1.0 / 4.0];
    let (mut mx, mut my) = (0.0, 0.0);
    for i in 0..3 {
        for j in 0..3 {
            mx += 20.0 * 16.0 * h[i][j] * (20.0 * a[i]) / 3.0;
            my += 20.0 * 16.0 * h[i][j] * (16.0 * a[j]) / 3.0;
        }
    }
    near3(
        DVec3::new(
            mx / SAMPLE_BLOCK_VOLUME,
            my / SAMPLE_BLOCK_VOLUME,
            p.centroid.z,
        ),
        p.centroid,
        1e-6,
    );
    // The area against a fine mesh of the top face.
    let top = face_properties(&block, 5).unwrap();
    assert!(!top.exact);
    let surface = &block.faces[5].surface;
    let n = 400;
    let direct: f64 = (0..n * n)
        .map(|k| {
            let uv = DVec2::new(
                ((k % n) as f64 + 0.5) / n as f64,
                ((k / n) as f64 + 0.5) / n as f64,
            );
            let [su, sv] = surface.d1(uv);
            su.cross(sv).length() / (n * n) as f64
        })
        .sum();
    near(top.area, direct, 1e-6);
    // The sides are planar, under the top's boundary curves: their areas are
    // the integrals of the edge heights.
    let sides = (20.0 * (21.0 + 21.5) + 16.0 * (21.0 + 24.0)) / 3.0;
    near(p.area, 320.0 + sides + direct, 1e-6);
}

#[test]
fn a_periodic_nurbs_tube_measures_numerically() {
    use crate::bspline::tests_surf::{tube_section_area, tube_solid};
    let tube = tube_solid();
    let p = solid_properties(&tube).unwrap();
    near(p.volume, tube_section_area() * 10.0, 1e-6);
    near3(
        p.centroid,
        DVec3::new(p.centroid.x, p.centroid.y, 5.0),
        1e-6,
    );
}

/// A prism over an oblique quadrilateral whose bottom face lies on a flat
/// B-spline surface parametrised with a kink (a knot at `x = 47` where the
/// `u` lines turn and change speed). Along the slanted edges the face
/// parameters have a corner where they cross the knot line: the loop
/// integrals are split there, so the result agrees with the closed form to
/// rounding (Gauss pieces across the corner converge only like `1/n²`).
#[test]
fn edges_across_a_knot_of_a_free_form_face_measure_to_rounding() {
    use crate::bspline::BsplineSurface;
    use crate::geom::Plane;
    use crate::profile::{find_loops, regions, Curve2};
    let q = [
        DVec2::new(10.0, 0.0),
        DVec2::new(90.0, 10.0),
        DVec2::new(80.0, 60.0),
        DVec2::new(0.0, 40.0),
    ];
    let curves: Vec<Curve2> = (0..4)
        .map(|i| Curve2::Line {
            a: q[i],
            b: q[(i + 1) % 4],
        })
        .collect();
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let (mut s, _) = crate::prism::prism(&plane, &regions(&find_loops(&curves, 1e-9)), 0.0, 30.0);
    let bottom = (0..s.faces.len())
        .find(|&f| {
            s.faces[f]
                .plane()
                .is_some_and(|p| p.normal().z.abs() > 0.5 && p.origin.z.abs() < 1e-9)
        })
        .unwrap();
    let pl = s.faces[bottom].plane().unwrap();
    let outward = if s.faces[bottom].reversed {
        -pl.normal()
    } else {
        pl.normal()
    };
    // Degree 1 in both directions: the rows u = 0, 0.2, 1 at x = −10, 47,
    // 110, the middle one 20 lower, so `Su` turns at the knot and `v` along
    // a slanted edge has a corner there (at no simple fraction of the edge,
    // where some piece boundary would fall on it). The normal is +z.
    let pts: Vec<DVec3> = [(-10.0, 0.0), (47.0, -20.0), (110.0, 0.0)]
        .iter()
        .flat_map(|&(x, dy)| [-40.0, 100.0].map(|y| DVec3::new(x, y + dy, 0.0)))
        .collect();
    let b = BsplineSurface::new(
        [1, 1],
        [vec![0.0, 0.0, 0.2, 1.0, 1.0], vec![0.0, 0.0, 1.0, 1.0]],
        [3, 2],
        pts,
        None,
    )
    .unwrap();
    s.faces[bottom].surface = Surface::Bspline(std::sync::Arc::new(b));
    s.faces[bottom].reversed = outward.z < 0.0;
    assert_eq!(check_solid(&s), Ok(()));
    // Shoelace: 3750; times the height 30.
    let p = solid_properties(&s).unwrap();
    assert!(!p.exact);
    near(p.volume, 112_500.0, 1e-12);
    let fp = face_properties(&s, bottom).unwrap();
    near(fp.area, 3750.0, 1e-12);
    // Already the first two levels agree: no refinement to the limit.
    for pieces in [1, 2] {
        let (m, _) = face_moments_with(&s, bottom, p.centroid, pieces).unwrap();
        near(m[0].abs(), 3750.0, 1e-12);
    }
}

/// A free-form face dense along one direction (the fitted offset of a fillet
/// along a long chain has some 2000 rows along `u`) is integrated along the
/// other: every point of the loop integral integrates across all knot spans of
/// the inner direction, so integrating across the dense one would cost the
/// square of its rows. Refined (the same geometry with 60 rows) and transposed,
/// the block measures the same.
#[test]
fn a_face_dense_along_one_direction_is_integrated_along_the_other() {
    use crate::bspline::tests_surf::{sample_block, SAMPLE_BLOCK_VOLUME};
    let block = sample_block();
    let Surface::Bspline(top) = &block.faces[5].surface else {
        panic!("the top is free-form");
    };
    let mut dense = (**top).clone();
    for k in 1..60 {
        dense = dense.insert_knot(0, k as f64 / 60.0, 1).unwrap();
    }
    assert_eq!(dense.count()[0], 62);
    for (surface, flip, dir) in [(dense.clone(), false, 1), (dense.transposed(), true, 0)] {
        let mut s = block.clone();
        s.faces[5].surface = Surface::Bspline(std::sync::Arc::new(surface));
        s.faces[5].reversed ^= flip;
        assert_eq!(check_solid(&s), Ok(()));
        assert_eq!(FacePlan::new(&s, 5).unwrap().dir, dir);
        let p = solid_properties(&s).unwrap();
        near(p.volume, SAMPLE_BLOCK_VOLUME, 1e-9);
        let top = face_properties(&s, 5).unwrap();
        let coarse = face_properties(&block, 5).unwrap();
        near(top.area, coarse.area, 1e-9);
        near3(top.centroid, coarse.centroid, 1e-9);
    }
}

/// The second moments `diag` of a body in the local axes of `f`, as world
/// moments.
fn in_frame(f: &Frame, diag: DVec3) -> glam::DMat3 {
    let r = glam::DMat3::from_cols(f.x, f.y, f.z);
    r * glam::DMat3::from_diagonal(diag) * r.transpose()
}

#[track_caller]
fn near_mat(a: glam::DMat3, b: glam::DMat3, rel: f64) {
    let scale = b.to_cols_array().iter().fold(0.0f64, |s, x| s.max(x.abs()));
    for (x, y) in a.to_cols_array().iter().zip(b.to_cols_array()) {
        assert!((x - y).abs() <= rel * scale, "{a} vs {b}");
    }
}

#[test]
fn a_tilted_box_has_the_closed_form_second_moments() {
    let (a, b, c) = (80.0, 50.0, 20.0);
    let f = tilted();
    let s = make_box(&f, a, b, c).unwrap();
    let m = solid_mass_properties(&s).unwrap();
    assert!(m.exact);
    let v = a * b * c;
    near(m.volume, v, 1e-13);
    near3(m.centroid, f.to_world(DVec3::new(a, b, c) / 2.0), 1e-10);
    // ∫x² over a box about its centre: V a² / 12.
    let want = in_frame(&f, DVec3::new(a * a, b * b, c * c) * (v / 12.0));
    near_mat(m.second, want, 1e-12);
    // The inertia tensor, principal moments and axes.
    let rho = 7.85e-6;
    let (moments, axes) = principal_axes(&m.inertia(rho));
    let mass = rho * v;
    let expected = [
        mass * (b * b + c * c) / 12.0,
        mass * (a * a + c * c) / 12.0,
        mass * (a * a + b * b) / 12.0,
    ];
    for (got, want) in moments.iter().zip(expected) {
        near(*got, want, 1e-12);
    }
    // The least moment is about the longest side, the largest about the
    // normal of the largest face.
    assert!(axes[0].dot(f.x).abs() > 1.0 - 1e-12);
    assert!(axes[2].dot(f.z).abs() > 1.0 - 1e-12);
}

#[test]
fn a_tilted_cylinder_has_the_closed_form_second_moments() {
    let (r, h) = (12.0, 30.0);
    let f = tilted();
    let s = make_cylinder(&f, r, h).unwrap();
    let m = solid_mass_properties(&s).unwrap();
    assert!(m.exact);
    let v = PI * r * r * h;
    near(m.volume, v, 1e-13);
    near3(m.centroid, f.to_world(DVec3::Z * h / 2.0), 1e-10);
    // ∫x² = V r²/4 across the axis, ∫z² = V h²/12 along it.
    let want = in_frame(
        &f,
        DVec3::new(v * r * r / 4.0, v * r * r / 4.0, v * h * h / 12.0),
    );
    near_mat(m.second, want, 1e-12);
}

#[test]
fn a_plate_with_a_hole_and_a_sphere_have_exact_second_moments() {
    // A sphere: ∫x² = V r²/5 about its centre.
    let f = tilted();
    let sphere = make_sphere(&f, 7.0).unwrap();
    let m = solid_mass_properties(&sphere).unwrap();
    assert!(m.exact);
    let v = 4.0 / 3.0 * PI * 343.0;
    near_mat(
        m.second,
        glam::DMat3::from_diagonal(DVec3::splat(v * 49.0 / 5.0)),
        1e-12,
    );
    // A box with a through hole off centre: the box minus the cylinder.
    let plate = make_box(&Frame::WORLD, 60.0, 40.0, 10.0).unwrap();
    let hole_at = Frame::new(DVec3::new(20.0, 15.0, -5.0), DVec3::Z, DVec3::X).unwrap();
    let hole = make_cylinder(&hole_at, 6.0, 20.0).unwrap();
    let holed = subtract(&plate, &hole).unwrap().solid().unwrap().clone();
    let m = solid_mass_properties(&holed).unwrap();
    let (vb, vh) = (24_000.0, PI * 36.0 * 10.0);
    near(m.volume, vb - vh, 1e-12);
    // ∫x² about the origin: box minus hole, then moved to the centroid.
    let box_xx = vb * 60.0 * 60.0 / 3.0;
    let hole_xx = vh * (36.0 / 4.0 + 400.0);
    let gx = (vb * 30.0 - vh * 20.0) / (vb - vh);
    near(m.centroid.x, gx, 1e-12);
    near(
        m.second.x_axis.x,
        box_xx - hole_xx - (vb - vh) * gx * gx,
        1e-11,
    );
}

/// A face with a marched edge is known to be numeric without its integral,
/// and none that has an exact area is taken for one.
#[test]
fn a_numeric_face_is_known_before_it_is_integrated() {
    let across = Frame::new(DVec3::new(-9.0, 0.0, 0.0), DVec3::X, DVec3::Y).unwrap();
    let along = Frame {
        origin: DVec3::new(0.0, 0.0, -9.0),
        ..Frame::WORLD
    };
    let (a, b) = (
        make_cylinder(&along, 3.0, 18.0),
        make_cylinder(&across, 2.0, 18.0),
    );
    let holed = subtract(&a.unwrap(), &b.unwrap()).unwrap();
    let solid = holed.solid().unwrap();
    let numeric = |f: &usize| is_numeric(solid, *f);
    assert!((0..solid.faces.len()).any(|f| numeric(&f)));
    assert!(!(0..solid.faces.len()).all(|f| numeric(&f)));
    for f in 0..solid.faces.len() {
        let exact = face_moments_with(solid, f, DVec3::ZERO, 1).unwrap().1;
        assert_eq!(exact, face_area_if_exact(solid, f).is_some(), "face {f}");
        assert!(!(exact && is_numeric(solid, f)), "face {f}");
    }
}

/// Prisms under a parabola y = k x² between x = -1 and 1, 3 high: the side goes
/// with the length of the curve, sqrt(1 + 4k²) + asinh(2k) / 2k.
#[test]
fn the_side_of_a_prism_with_a_parabola_is_as_long_as_the_curve() {
    use crate::profile::{find_loops, regions, Curve2};
    use crate::spline_shape::{SplineForm, SplineShape};
    for k in [0.5, 1.0, 4.0, 40.0, 1000.0] {
        let points = vec![DVec2::new(-1.0, k), DVec2::new(0.0, -k), DVec2::new(1.0, k)];
        let sides = [
            Curve2::Line {
                a: points[2],
                b: points[0],
            },
            Curve2::Spline {
                points,
                closed: false,
                start_tangent: None,
                end_tangent: None,
                shape: SplineShape {
                    form: SplineForm::Control { degree: 2 },
                    ..SplineShape::default()
                },
            },
        ];
        let areas = regions(&find_loops(&sides, 1e-6));
        let (s, _) = crate::prism::prism(&crate::geom::Plane::XY, &areas, 0.0, 3.0);
        let p = solid_properties(&s).unwrap();
        let curve = (1.0 + 4.0 * k * k).sqrt() + (2.0 * k).asinh() / (2.0 * k);
        near(p.volume, 4.0 * k, 1e-12);
        near(p.area, 8.0 * k / 3.0 + 3.0 * (2.0 + curve), 1e-11);
    }
}
