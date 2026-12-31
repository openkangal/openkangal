// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bounded convex polyhedra from half-spaces: the clipping and corner cells
//! of the fillet tools (docs/design/fillet.md §2; a copy of the chamfer's
//! `chamfer/poly.rs`, kept separate so the two packages evolve independently).
//!
//! Every plane's face is a large square in the plane clipped by all other
//! half-spaces (Sutherland–Hodgman). Faces of zero area are dropped,
//! collinear corners removed, corners shared by faces within `LINEAR` are one
//! vertex, and each polygon side is one edge used by its two faces. The
//! result is checked by [`check_solid`].

use crate::brep::{CoEdge, Solid};
use crate::check::check_solid;
use crate::curve::{Curve, Line};
use crate::geom::Plane;
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;
use std::collections::HashMap;

/// The half-space `n · x ≤ d` (`n` unit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct HalfSpace {
    pub n: DVec3,
    pub d: f64,
}

impl HalfSpace {
    /// The half-space bounded by the plane through `p` with outward normal `n`.
    pub fn through(p: DVec3, n: DVec3) -> HalfSpace {
        let n = n.normalize();
        HalfSpace { n, d: n.dot(p) }
    }

    pub fn dist(&self, p: DVec3) -> f64 {
        self.n.dot(p) - self.d
    }
}

/// A unit vector perpendicular to `n`.
fn perpendicular(n: DVec3) -> DVec3 {
    let a = if n.x.abs() < 0.6 { DVec3::X } else { DVec3::Y };
    n.cross(a).normalize()
}

/// The polyhedron `∩ planes`, with for every face the index of its plane.
/// `center` and `size` bound the polyhedron: it must lie within `size` of
/// `center`, else `None` (unbounded or too large). `None` also when the
/// result is not a valid solid (degenerate input).
pub(crate) fn convex_polyhedron(
    planes: &[HalfSpace],
    center: DVec3,
    size: f64,
) -> Option<(Solid, Vec<usize>)> {
    let half = 4.0 * size;
    let mut polys: Vec<(usize, Vec<DVec3>)> = Vec::new();
    for (i, h) in planes.iter().enumerate() {
        let x = perpendicular(h.n);
        let y = h.n.cross(x);
        let c = center - h.n * h.dist(center);
        let mut poly = vec![
            c + (-x - y) * half,
            c + (x - y) * half,
            c + (x + y) * half,
            c + (-x + y) * half,
        ];
        for (j, g) in planes.iter().enumerate() {
            if j != i {
                poly = clip(&poly, g);
                if poly.is_empty() {
                    break;
                }
            }
        }
        let poly = simplify(poly);
        if poly.len() < 3 {
            continue;
        }
        if poly.iter().any(|p| (*p - center).length() > 2.0 * size) {
            return None;
        }
        polys.push((i, poly));
    }
    if polys.len() < 4 {
        return None;
    }

    let mut s = Solid::default();
    let vid = |s: &mut Solid, p: DVec3| -> usize {
        match s
            .vertices
            .iter()
            .position(|q| (*q - p).length() <= tol::LINEAR)
        {
            Some(v) => v,
            None => s.add_vertex(p),
        }
    };
    let mut loops: Vec<(usize, Vec<usize>)> = Vec::new();
    for (i, poly) in &polys {
        let mut ids: Vec<usize> = poly.iter().map(|&p| vid(&mut s, p)).collect();
        ids.dedup();
        if ids.first() == ids.last() && ids.len() > 1 {
            ids.pop();
        }
        if ids.len() < 3 {
            return None;
        }
        loops.push((*i, ids));
    }
    let mut edges: HashMap<(usize, usize), usize> = HashMap::new();
    let mut tags = Vec::new();
    for (i, ids) in &loops {
        let n = ids.len();
        let mut lp = Vec::new();
        for k in 0..n {
            let (a, b) = (ids[k], ids[(k + 1) % n]);
            let ce = if let Some(&e) = edges.get(&(b, a)) {
                CoEdge::rev(e)
            } else {
                let (pa, pb) = (s.vertices[a], s.vertices[b]);
                let e = s.add_edge(
                    Curve::Line(Line::through(pa, pb)),
                    [0.0, (pb - pa).length()],
                    a,
                    b,
                    false,
                );
                if edges.insert((a, b), e).is_some() {
                    return None;
                }
                CoEdge::fwd(e)
            };
            lp.push(ce);
        }
        let h = planes[*i];
        let x = perpendicular(h.n);
        let plane = Plane {
            origin: h.n * h.d,
            x,
            y: h.n.cross(x),
        };
        s.add_face(Surface::Plane(plane), false, vec![lp]);
        tags.push(*i);
    }
    let faces = (0..s.faces.len()).collect();
    s.add_lump(faces);
    check_solid(&s).ok()?;
    Some((s, tags))
}

/// The part of the convex polygon `poly` inside `h`.
fn clip(poly: &[DVec3], h: &HalfSpace) -> Vec<DVec3> {
    let mut out = Vec::new();
    let n = poly.len();
    for k in 0..n {
        let (a, b) = (poly[k], poly[(k + 1) % n]);
        let (da, db) = (h.dist(a), h.dist(b));
        if da <= 0.0 {
            out.push(a);
        }
        if (da < 0.0 && db > 0.0) || (da > 0.0 && db < 0.0) {
            out.push(a + (b - a) * (da / (da - db)));
        }
    }
    out
}

/// Without repeated and collinear corners.
fn simplify(mut poly: Vec<DVec3>) -> Vec<DVec3> {
    loop {
        let n = poly.len();
        if n < 3 {
            return Vec::new();
        }
        let mut removed = false;
        for k in 0..n {
            let (a, b, c) = (poly[(k + n - 1) % n], poly[k], poly[(k + 1) % n]);
            let (u, v) = (b - a, c - b);
            // `b` is a corner when it is off the line `a c` by more than a
            // hundredth of the tolerance.
            let collinear = u.length() <= tol::LINEAR
                || v.length() <= tol::LINEAR
                || u.cross(c - a).length() <= 1e-2 * tol::LINEAR * (c - a).length();
            if collinear {
                poly.remove(k);
                removed = true;
                break;
            }
        }
        if !removed {
            return poly;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cube(a: f64) -> Vec<HalfSpace> {
        let mut v = Vec::new();
        for n in [DVec3::X, DVec3::Y, DVec3::Z] {
            v.push(HalfSpace { n, d: a });
            v.push(HalfSpace { n: -n, d: 0.0 });
        }
        v
    }

    #[test]
    fn a_cube_and_a_tetrahedron_are_valid_solids() {
        let (s, tags) = convex_polyhedron(&cube(2.0), DVec3::ONE, 10.0).unwrap();
        assert_eq!((s.vertices.len(), s.edges.len(), s.faces.len()), (8, 12, 6));
        assert_eq!(tags.len(), 6);
        let v = crate::tess::tessellate(&s).volume();
        assert!((v - 8.0).abs() < 1e-9);

        let mut t = vec![
            HalfSpace::through(DVec3::ZERO, -DVec3::X),
            HalfSpace::through(DVec3::ZERO, -DVec3::Y),
            HalfSpace::through(DVec3::ZERO, -DVec3::Z),
        ];
        t.push(HalfSpace::through(DVec3::X, DVec3::ONE));
        let (s, _) = convex_polyhedron(&t, DVec3::ZERO, 10.0).unwrap();
        assert_eq!((s.vertices.len(), s.edges.len(), s.faces.len()), (4, 6, 4));
        let v = crate::tess::tessellate(&s).volume();
        assert!((v - 1.0 / 6.0).abs() < 1e-12);
    }

    #[test]
    fn redundant_planes_are_dropped_and_unbounded_sets_refused() {
        let mut c = cube(1.0);
        c.push(HalfSpace::through(DVec3::splat(5.0), DVec3::ONE));
        // A plane touching an edge only.
        c.push(HalfSpace::through(
            DVec3::new(1.0, 1.0, 0.0),
            DVec3::new(1.0, 1.0, 0.0),
        ));
        let (s, tags) = convex_polyhedron(&c, DVec3::ZERO, 10.0).unwrap();
        assert_eq!(s.faces.len(), 6);
        assert!(tags.iter().all(|&t| t < 6));
        c.truncate(5);
        assert!(convex_polyhedron(&c, DVec3::ZERO, 10.0).is_none());
    }
}
