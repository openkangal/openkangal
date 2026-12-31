// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the general B-spline surface (docs/design/nurbs-face.md), and a
//! fixture solid with a free-form face that other modules test with.

use super::*;
use crate::geom::Plane;
use crate::surface::{Sphere, Surface};
pub(crate) use crate::testing::{
    sample_block, tube, tube_section_area, tube_solid, wavy, SAMPLE_BLOCK_VOLUME,
};
use crate::transform::Transform;
use glam::{DVec2, DVec3};
use std::sync::Arc;

fn grid(s: &BsplineSurface, n: usize) -> Vec<DVec2> {
    let [u, v] = s.domain();
    let mut out = Vec::new();
    for i in 0..=n {
        for j in 0..=n {
            let a = i as f64 / n as f64;
            let b = j as f64 / n as f64;
            out.push(DVec2::new(
                u[0] + (u[1] - u[0]) * a,
                v[0] + (v[1] - v[0]) * b,
            ));
        }
    }
    out
}

fn close(a: DVec3, b: DVec3, tol: f64) -> bool {
    a.distance(b) <= tol * (1.0 + a.length().max(b.length()))
}

#[test]
fn surface_derivatives_match_finite_differences() {
    for s in [wavy(false), wavy(true), tube()] {
        let h = 1e-5;
        for uv in grid(&s, 7) {
            // Stay inside the knot spans so the differences see one piece.
            let uv = uv * 0.999 + DVec2::splat(0.0003);
            let [p, su, sv, suu, suv, svv] = s.ders2(uv);
            assert!(close(p, s.eval(uv), 1e-13));
            let first = s.ders(uv);
            assert!((0..3).all(|k| close(first[k], [p, su, sv][k], 1e-13)));
            let du = DVec2::X * h;
            let dv = DVec2::Y * h;
            let fu = (s.eval(uv + du) - s.eval(uv - du)) / (2.0 * h);
            let fv = (s.eval(uv + dv) - s.eval(uv - dv)) / (2.0 * h);
            assert!(close(su, fu, 1e-6), "{uv}: {su} vs {fu}");
            assert!(close(sv, fv, 1e-6), "{uv}: {sv} vs {fv}");
            let d1 = |q: DVec2| s.d1(q);
            let fuu = (d1(uv + du)[0] - d1(uv - du)[0]) / (2.0 * h);
            let fuv = (d1(uv + dv)[0] - d1(uv - dv)[0]) / (2.0 * h);
            let fvv = (d1(uv + dv)[1] - d1(uv - dv)[1]) / (2.0 * h);
            assert!(close(suu, fuu, 1e-5), "{uv}: {suu} vs {fuu}");
            assert!(close(suv, fuv, 1e-5), "{uv}: {suv} vs {fuv}");
            assert!(close(svv, fvv, 1e-5), "{uv}: {svv} vs {fvv}");
            let n = s.normal(uv);
            assert!((n.length() - 1.0).abs() < 1e-12);
            assert!(n.dot(su).abs() < 1e-9 * su.length() && n.dot(sv).abs() < 1e-9 * sv.length());
        }
    }
}

#[test]
fn surface_inversion_returns_the_parameters_used_to_evaluate() {
    for s in [wavy(false), wavy(true), tube()] {
        for uv in grid(&s, 9) {
            let p = s.eval(uv);
            let back = s.project(p);
            assert!(close(s.eval(back), p, 1e-10), "{uv} -> {back}");
            let du = (back - uv).abs();
            let du = DVec2::new(s.period(0).map_or(du.x, |t| du.x.min(t - du.x)), du.y);
            assert!(du.max_element() < 1e-7, "{uv} -> {back}");
        }
    }
}

#[test]
fn projection_of_points_off_the_surface_finds_the_closest_point() {
    let s = wavy(true);
    for uv in grid(&s, 6) {
        let uv = DVec2::new(0.1 + 0.8 * uv.x, 0.1 + 0.8 * uv.y);
        let n = s.normal(uv);
        // Well below the smallest radius of curvature: the foot stays closest.
        let h = 0.3 * s.min_radius().min(1.0);
        for d in [-h, h] {
            let q = s.eval(uv) + n * d;
            let back = s.project(q);
            let dist = s.eval(back).distance(q);
            assert!(dist <= d.abs() + 1e-9, "{uv}: {dist} > {d}");
            // No grid sample is closer.
            let best = grid(&s, 60)
                .into_iter()
                .map(|w| s.eval(w).distance(q))
                .fold(f64::INFINITY, f64::min);
            assert!(dist <= best + 1e-9);
        }
    }
}

#[test]
fn periodic_surface_is_closed_and_smooth_at_the_seam() {
    let s = tube();
    let t = s.period(0).unwrap();
    assert_eq!(s.domain()[0], [0.0, t]);
    for k in 0..=10 {
        let v = k as f64 / 10.0;
        let a = DVec2::new(0.0, v);
        let b = DVec2::new(t, v);
        assert!(close(s.eval(a), s.eval(b), 1e-12));
        let (da, db) = (s.d1(a + DVec2::X * 1e-9), s.d1(b - DVec2::X * 1e-9));
        assert!(close(da[0], db[0], 1e-6) && close(da[1], db[1], 1e-6));
        assert!(close(s.normal(a), s.normal(b), 1e-9));
        // Parameters past the seam wrap.
        assert!(close(
            s.eval(DVec2::new(-0.5, v)),
            s.eval(DVec2::new(t - 0.5, v)),
            1e-12
        ));
        // A point just across the seam projects into [0, period).
        let q = s.eval(DVec2::new(t - 1e-7, v));
        let back = s.project(q);
        assert!(back.x >= 0.0 && back.x < t, "{back}");
        assert!(close(s.eval(back), q, 1e-10));
    }
    // The last control rows must repeat the first.
    let mut pts = s.points().to_vec();
    pts[0] += DVec3::X;
    assert!(matches!(
        BsplineSurface::new_periodic(
            s.degree(),
            [s.knots(0).to_vec(), s.knots(1).to_vec()],
            s.count(),
            pts,
            None,
            [true, false],
        ),
        Err(SurfaceError::Knots { dir: 0, .. })
    ));
}

#[test]
fn splitting_and_sub_patches_keep_the_shape() {
    for s in [wavy(false), wavy(true)] {
        for dir in 0..2 {
            let (a, b) = s.split(dir, 0.55).unwrap();
            for uv in grid(&s, 8) {
                let t = if dir == 0 { uv.x } else { uv.y };
                let piece = if t <= 0.55 { &a } else { &b };
                assert!(piece.contains(uv), "{uv}");
                assert!(close(piece.eval(uv), s.eval(uv), 1e-12));
            }
        }
        let sub = s.sub_patch([0.2, 0.8], [0.1, 0.45]).unwrap();
        assert_eq!(sub.domain(), [[0.2, 0.8], [0.1, 0.45]]);
        for uv in grid(&sub, 6) {
            assert!(close(sub.eval(uv), s.eval(uv), 1e-12));
            assert!(close(sub.normal(uv), s.normal(uv), 1e-9));
        }
        let ins = s.insert_knot(0, 0.5, 2).unwrap();
        assert_eq!(ins.count()[0], s.count()[0] + 2);
        let ins = ins.insert_knot(1, 0.3, 1).unwrap();
        for uv in grid(&s, 8) {
            assert!(close(ins.eval(uv), s.eval(uv), 1e-12));
        }
    }
    // A periodic direction is opened by a split.
    let s = tube();
    let (a, b) = s.split(0, 3.0).unwrap();
    assert_eq!(a.periodic(), [false, false]);
    for uv in grid(&s, 8) {
        let piece = if uv.x <= 3.0 { &a } else { &b };
        assert!(close(piece.eval(uv), s.eval(uv), 1e-12));
    }
}

#[test]
fn reversal_transposition_and_transforms_map_the_parameters() {
    let s = wavy(true);
    let t = s.transposed();
    let ru = s.reversed(0);
    let rv = s.reversed(1);
    for uv in grid(&s, 7) {
        let p = s.eval(uv);
        assert!(close(t.eval(DVec2::new(uv.y, uv.x)), p, 1e-12));
        assert!(close(t.normal(DVec2::new(uv.y, uv.x)), -s.normal(uv), 1e-9));
        let q = DVec2::new(s.reversed_param(0, uv.x), uv.y);
        assert!(close(ru.eval(q), p, 1e-12));
        assert!(close(ru.normal(q), -s.normal(uv), 1e-9));
        let q = DVec2::new(uv.x, s.reversed_param(1, uv.y));
        assert!(close(rv.eval(q), p, 1e-12));
    }
    let rigid = Transform::rotation(
        DVec3::new(1.0, 2.0, 3.0),
        DVec3::new(0.3, -1.0, 0.4).normalize(),
        0.9,
    )
    .unwrap();
    let mirror = Transform::mirror(&Plane {
        origin: DVec3::new(2.0, 0.0, 1.0),
        x: DVec3::Y,
        y: DVec3::Z,
    });
    for tr in [rigid, mirror] {
        let m = Surface::Bspline(Arc::new(s.clone())).transformed(&tr);
        let orig = Surface::Bspline(Arc::new(s.clone()));
        for uv in grid(&s, 6) {
            let q = tr.map_uv(&orig, uv);
            assert!(close(m.eval(q), tr.point(s.eval(uv)), 1e-12));
            // The normal follows the surface to the mapped side.
            let n = tr.direction(s.normal(uv));
            let n = if tr.is_mirror() { -n } else { n };
            assert!(close(m.normal(q), n, 1e-9) || close(m.normal(q), -n, 1e-9));
            if !tr.is_mirror() {
                assert!(close(m.normal(q), n, 1e-9));
            }
        }
    }
}

#[test]
fn iso_curves_run_on_the_surface() {
    for s in [wavy(true), tube()] {
        let [u, v] = s.domain();
        for k in 0..=4 {
            let a = u[0] + (u[1] - u[0]) * k as f64 / 4.0;
            let b = v[0] + (v[1] - v[0]) * k as f64 / 4.0;
            let cu = s.iso(0, a).unwrap();
            let cv = s.iso(1, b).unwrap();
            for j in 0..=10 {
                let tv = v[0] + (v[1] - v[0]) * j as f64 / 10.0;
                let tu = u[0] + (u[1] - u[0]) * j as f64 / 10.0;
                assert!(close(cu.eval(tv), s.eval(DVec2::new(a, tv)), 1e-12));
                assert!(close(cv.eval(tu), s.eval(DVec2::new(tu, b)), 1e-12));
            }
        }
    }
}

#[test]
fn curvatures_and_box_of_a_nurbs_sphere_patch() {
    let sphere = Surface::Sphere(Sphere {
        frame: crate::geom::Frame::WORLD,
        radius: 7.0,
    });
    let patch = BsplineSurface::from_surface(&sphere, [0.3, 2.0], [-0.8, 0.9])
        .unwrap()
        .surface;
    let (lo, hi) = patch.bbox();
    for uv in grid(&patch, 10) {
        let (k1, k2) = patch.curvatures(uv).unwrap();
        assert!((k1.abs() - 1.0 / 7.0).abs() < 1e-7, "{k1}");
        assert!((k2.abs() - 1.0 / 7.0).abs() < 1e-7, "{k2}");
        let p = patch.eval(uv);
        assert!(p.cmpge(lo - 1e-9).all() && p.cmple(hi + 1e-9).all());
    }
    // The cached radius never overstates the true one.
    assert!(patch.min_radius() <= 7.0 + 1e-9);
}

// ----------------------------------------------------------- fixture

#[test]
fn nurbs_solids_are_valid() {
    for s in [sample_block(), tube_solid()] {
        crate::check::check_solid(&s).unwrap();
        crate::check::check_solid_deep(&s).unwrap();
    }
}

#[test]
fn nurbs_solids_tessellate_watertight_with_the_right_volume() {
    use crate::tess::tessellate_with;
    use crate::tess::tests::assert_watertight;
    let cases = [
        (sample_block(), SAMPLE_BLOCK_VOLUME),
        (tube_solid(), 10.0 * tube_section_area()),
    ];
    for (s, exact) in cases {
        for segments in [16, 48, 128] {
            let mesh = tessellate_with(&s, segments);
            assert_watertight(&mesh);
            let v = mesh.volume();
            // The chord tolerance shrinks with the segment count.
            let tol = if segments >= 128 { 1e-3 } else { 2e-2 };
            assert!(
                (v - exact).abs() <= tol * exact,
                "{segments}: {v} vs {exact}"
            );
        }
    }
}

#[test]
fn nurbs_face_mesh_follows_the_surface() {
    use crate::tess::tessellate_with;
    let s = sample_block();
    let top = match &s.faces[5].surface {
        Surface::Bspline(b) => b.clone(),
        _ => unreachable!(),
    };
    let mesh = tessellate_with(&s, 64);
    // Every triangle centroid above the base is near the top surface.
    let mut on_top = 0;
    for t in &mesh.tris {
        let c = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
        let inside = |p: &DVec3| p.x > 1e-6 && p.x < 20.0 - 1e-6 && p.y > 1e-6 && p.y < 16.0 - 1e-6;
        if t.p.iter().all(|p| p.z > 5.0) && inside(&c) {
            let q = top.eval(top.project(c));
            assert!(q.distance(c) < 0.05, "{c}: {}", q.distance(c));
            on_top += 1;
        }
    }
    assert!(on_top > 50, "{on_top}");
}

/// The closest-point seeds of a dense surface are searched by runs with
/// bounding spheres; the four nearest are those of a scan of every seed
/// (ties to the earlier seed), for points on, near and far from the
/// surface, so projection is unchanged and costs about `√n` per point.
#[test]
fn grouped_seed_search_matches_a_full_scan() {
    let mut s = wavy(true);
    for k in 1..200 {
        s = s.insert_knot(0, k as f64 / 200.0, 1).unwrap();
    }
    let (seeds, groups) = s.seeds();
    assert!(groups > 10, "{groups}");
    let full = |p: DVec3| {
        let mut best4: [(f64, DVec2); 4] = [(f64::INFINITY, DVec2::ZERO); 4];
        for &(uv, q) in seeds.iter() {
            let d = q.distance_squared(p);
            if d < best4[3].0 {
                best4[3] = (d, uv);
                let mut k = 3;
                while k > 0 && best4[k].0 < best4[k - 1].0 {
                    best4.swap(k, k - 1);
                    k -= 1;
                }
            }
        }
        best4
    };
    let mut n = 0;
    for i in 0..=20 {
        for j in 0..=20 {
            let uv = DVec2::new(i as f64 / 20.0, j as f64 / 20.0);
            let p = s.eval(uv);
            let normal = s.normal(uv);
            for off in [0.0, 0.7, -3.0, 40.0] {
                let q = p + normal * off;
                assert_eq!(s.nearest_seeds(q), full(q), "{uv} {off}");
                n += 1;
            }
        }
    }
    // Seeds themselves (exact ties with their neighbours' bounds).
    for &(_, q) in seeds.iter().step_by(37) {
        assert_eq!(s.nearest_seeds(q), full(q));
        n += 1;
    }
    assert!(n > 1000);
}

/// `Debug` and `PartialEq` cover the definition only, not the evaluation cache
/// (thousands of seeds).
#[test]
fn debug_and_eq_leave_the_cache_out() {
    let s = wavy(true);
    let text = format!("{s:?}");
    assert!(!text.contains("seeds"), "{}", &text[..text.len().min(400)]);
    assert!(!text.contains("groups"));
    assert!(text.contains("knots") && text.contains("weights"));
    // Equal definitions are equal; a moved point is not.
    assert_eq!(s, wavy(true));
    assert_ne!(s, wavy(false));
    let mut pts = s.points().to_vec();
    pts[7].z += 0.5;
    let moved = BsplineSurface::new(
        s.degree(),
        [s.knots(0).to_vec(), s.knots(1).to_vec()],
        s.count(),
        pts,
        s.weights().map(<[f64]>::to_vec),
    )
    .unwrap();
    assert_ne!(s, moved);
}
