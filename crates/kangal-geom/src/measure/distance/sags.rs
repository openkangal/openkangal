// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far the faces of a solid may lie off the triangles that stand for them
//! (docs/design/large-documents.md, "Distance before the boolean"): what the
//! exact distance leaves face pairs out by, and what the lengths told by
//! triangles are accurate to.
//!
//! Two bounds hold for each triangle and the smaller one counts: what the
//! tessellation keeps to (the chords of `segments` per full turn), and how far
//! a surface bent no closer than its least radius can leave a triangle of
//! that size. Without the second one a flat free-form face, whose radius is
//! infinite, would lie any distance off, and every face pair would be near.

use crate::brep::{Face, Solid};
use crate::bspline::BsplineSurface;
use crate::curve::Curve;
use crate::geom::{Mesh, Tri};
use crate::surface::Surface;
use crate::tol;
use crate::triangle::Corners;
use glam::DVec3;
use std::f64::consts::PI;

/// How far the boundary of `solid` may lie off each triangle of `mesh`, its
/// tessellation with `segments` segments per full turn (an upper bound, about
/// twice what it is). 0 for a triangle of no face of `solid`.
pub fn triangle_sags(solid: &Solid, mesh: &Mesh, segments: usize) -> Vec<f64> {
    let edge = edge_sags(solid, mesh, segments);
    let rim = |f: &Face| {
        let edges = f.loops.iter().flatten().map(|ce| edge[ce.edge]);
        edges.fold(0.0, f64::max)
    };
    let faces: Vec<(f64, f64)> = (solid.faces.iter())
        .map(|f| (rim(f), least_radius(&f.surface)))
        .collect();
    let sag = |t: &Tri| {
        let f = t.face as usize;
        solid.faces.get(f).map_or(0.0, |face| {
            let (rim, radius) = faces[f];
            surface_sag(&face.surface, radius, &t.p, segments).max(rim) + 10.0 * tol::LINEAR
        })
    };
    mesh.tris.iter().map(sag).collect()
}

/// How far each curved edge may lie off its segments.
fn edge_sags(solid: &Solid, mesh: &Mesh, segments: usize) -> Vec<f64> {
    let radius = |c: &Curve| match c {
        Curve::Circle(c) => c.radius,
        // Sampled: halved for safety.
        Curve::Bspline(c) if smooth(c.knots(), c.degree(), c.points().len()) => {
            0.5 * crate::sweep::min_radius(c)
        }
        _ => 0.0,
    };
    let radii: Vec<f64> = solid.edges.iter().map(|e| radius(&e.curve)).collect();
    let mut out = vec![0.0f64; solid.edges.len()];
    for ([a, b], &e) in mesh.edges.iter().zip(&mesh.edge_of) {
        let e = e as usize;
        if !matches!(solid.edges[e].curve, Curve::Line(_)) {
            let l = a.distance(*b);
            out[e] = out[e].max(chord_sag(l, segments).min(bow(l, radii[e])));
        }
    }
    out
}

/// A radius a free-form surface is bent no closer than anywhere; 0: not known
/// (a crease has none).
fn least_radius(s: &Surface) -> f64 {
    let smooth_along =
        |x: &BsplineSurface, dir: usize| smooth(x.knots(dir), x.degree()[dir], x.count()[dir]);
    match s {
        Surface::Extrusion(x)
            if smooth(x.curve.knots(), x.curve.degree(), x.curve.points().len()) =>
        {
            0.5 * x.min_radius()
        }
        Surface::Bspline(x) if smooth_along(x, 0) && smooth_along(x, 1) => x.min_radius(),
        _ => 0.0,
    }
}

/// Whether a spline has no crease: no inner knot as often as its degree.
fn smooth(knots: &[f64], degree: usize, points: usize) -> bool {
    let inner = &knots[degree + 1..points.max(degree + 1)];
    inner.windows(degree.max(1)).all(|w| w[0] != w[w.len() - 1])
}

/// How far a surface bent no closer than radius `r` may lie off a triangle of
/// it whose longest side is `l`: at most `l² / 6r`, doubled. A side as long
/// as the radius tells nothing.
fn bow(l: f64, r: f64) -> f64 {
    if l < r {
        l * l / (3.0 * r)
    } else {
        f64::INFINITY
    }
}

/// The sag of a chord of length `l` that spans one segment of the turn
/// (`l / 4 · tan(step / 2)`), doubled.
fn chord_sag(l: f64, segments: usize) -> f64 {
    0.5 * l * (PI / segments as f64).tan()
}

/// How far the surface may lie off a triangle of its tessellation: the
/// chord tolerance of a refined face ([`crate::trim`]), or the sag of the
/// triangle's sides across a face made as a grid. `radius`: [`least_radius`].
fn surface_sag(s: &Surface, radius: f64, t: &Corners, segments: usize) -> f64 {
    // Twice the sagitta of one segment on a circle of radius `r`.
    let round = |r: f64| 2.0 * r * (1.0 - (PI / segments as f64).cos());
    let sides = |across: &dyn Fn(DVec3) -> f64| {
        (0..3)
            .map(|k| across(t[(k + 1) % 3] - t[k]))
            .fold(0.0, f64::max)
    };
    // Of a face bent no closer than `r` with triangles `l` across. No surface
    // leaves a triangle by more than its size.
    let free = |r: f64, l: f64| {
        let kept = round(r).max(2.0 * chord_sag(l, segments));
        kept.min(bow(l, radius)).min(l)
    };
    let longest = || sides(&|d| d.length());
    match s {
        Surface::Plane(_) => 0.0,
        Surface::Cylinder(c) => round(c.radius),
        Surface::Cone(c) => round(
            t.iter()
                .map(|p| {
                    let l = c.frame.to_local(*p);
                    l.x.hypot(l.y)
                })
                .fold(0.0, f64::max),
        ),
        Surface::Sphere(k) => 2.0 * round(k.radius),
        Surface::Torus(k) => 2.0 * round(k.major + k.minor),
        Surface::Extrusion(x) => {
            let across = |d: DVec3| d.reject_from_normalized(x.frame.z).length();
            free(x.min_radius(), sides(&across))
        }
        Surface::Sweep(x) => free(x.min_radius(), longest()),
        Surface::Bspline(x) => free(x.display_radius(), longest()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sheet over 100 by 40 that rises by `bow` in the middle of its length.
    fn sheet(bow: f64) -> Surface {
        let knots = |n: usize| [vec![0.0; n], vec![1.0; n]].concat();
        let rows = [0.0, 50.0, 100.0].into_iter().zip([0.0, 2.0 * bow, 0.0]);
        let points = rows.flat_map(|(x, z)| [0.0, 40.0].map(|y| DVec3::new(x, y, z)));
        let made =
            BsplineSurface::new([2, 1], [knots(3), knots(2)], [3, 2], points.collect(), None);
        Surface::Bspline(std::sync::Arc::new(made.unwrap()))
    }

    #[test]
    fn a_flat_free_form_face_lies_on_its_triangles() {
        let whole = |bow: f64| {
            let s = sheet(bow);
            let t = [
                DVec3::ZERO,
                DVec3::new(100.0, 0.0, 0.0),
                DVec3::new(100.0, 40.0, 0.0),
            ];
            surface_sag(&s, least_radius(&s), &t, 64)
        };
        assert_eq!(whole(0.0), 0.0);
        // Nearly flat: at least what it rises, and not much more.
        for bow in [1e-3, 0.1, 1.0] {
            let said = whole(bow);
            assert!(said >= bow && said < 8.0 * bow, "{bow}: {said}");
        }
    }

    /// Extruded along z, a curve with a corner is as far off a triangle
    /// across the corner as the triangle's size may let it be.
    #[test]
    fn a_creased_extrusion_has_no_radius() {
        use crate::bspline::BsplineCurve2;
        use crate::geom::Frame;
        use crate::spline::PlanarSpline;
        use glam::DVec2;
        let wall = |points: &[DVec2], knots: Vec<f64>| {
            let curve = BsplineCurve2::new(1, knots, points.to_vec(), None).unwrap();
            let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
            Surface::Extrusion(PlanarSpline::new(frame, curve))
        };
        let (a, b, c) = (DVec2::ZERO, DVec2::new(5.0, 5.0), DVec2::new(10.0, 0.0));
        let bent = wall(&[a, b, c], vec![0.0, 0.0, 0.5, 1.0, 1.0]);
        let t = [a.extend(0.0), c.extend(0.0), c.extend(3.0)];
        assert!(surface_sag(&bent, least_radius(&bent), &t, 16) > 0.1);
        let flat = wall(&[a, c], vec![0.0, 0.0, 1.0, 1.0]);
        assert_eq!(surface_sag(&flat, least_radius(&flat), &t, 16), 0.0);
    }

    #[test]
    fn a_crease_has_no_radius() {
        assert!(smooth(&[0.0, 0.0, 0.0, 0.5, 1.0, 1.0, 1.0], 2, 4));
        assert!(!smooth(&[0.0, 0.0, 0.0, 0.5, 0.5, 1.0, 1.0, 1.0], 2, 5));
        assert!(!smooth(&[0.0, 0.0, 0.5, 1.0, 1.0], 1, 3));
        assert!(smooth(&[0.0, 0.0, 1.0, 1.0], 1, 2));
    }
}
