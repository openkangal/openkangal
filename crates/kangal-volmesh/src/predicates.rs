// SPDX-License-Identifier: AGPL-3.0-or-later
//! Exact geometric predicates and the small geometry the mesher needs.
//!
//! The predicates are Shewchuk's adaptive-precision `orient3d` and
//! `insphere` ("Adaptive precision floating-point arithmetic and fast robust
//! geometric predicates", 1997) through the `robust` crate. Their signs are
//! exact for any double input, which is what keeps the Delaunay structure
//! valid. The conventions here follow `kangal-field`: a tet `(a, b, c, d)` is
//! positive when `(b - a) · ((c - a) × (d - a)) > 0`.
//!
//! Design: `docs/design/simulation-core.md`.

use glam::DVec3;
use robust::Coord3D;

fn c3(p: DVec3) -> Coord3D<f64> {
    Coord3D {
        x: p.x,
        y: p.y,
        z: p.z,
    }
}

/// Positive when the tet `(a, b, c, d)` is positively oriented, i.e. `d` lies
/// on the side of triangle `(a, b, c)` its right-hand normal points to. Exact
/// sign; the magnitude is six times the volume, roughly.
#[inline]
pub fn orient(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> f64 {
    -robust::orient3d(c3(a), c3(b), c3(c), c3(d))
}

/// Positive when `e` lies strictly inside the circumsphere of the positively
/// oriented tet `(a, b, c, d)`, negative outside, zero on it. Exact sign.
#[inline]
pub fn insphere(a: DVec3, b: DVec3, c: DVec3, d: DVec3, e: DVec3) -> f64 {
    robust::insphere(c3(b), c3(a), c3(c), c3(d), c3(e))
}

/// Six times the signed volume, in plain floating point.
#[inline]
pub fn volume6(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> f64 {
    (b - a).dot((c - a).cross(d - a))
}

/// Circumcentre of a tet (plain floating point; far away for flat tets).
pub fn circumcenter(a: DVec3, b: DVec3, c: DVec3, d: DVec3) -> DVec3 {
    let (u, v, w) = (b - a, c - a, d - a);
    let den = 2.0 * u.dot(v.cross(w));
    let num = v.cross(w) * u.length_squared()
        + w.cross(u) * v.length_squared()
        + u.cross(v) * w.length_squared();
    a + num / den
}

/// Circumcentre and circumradius of a triangle in space.
pub fn tri_circle(a: DVec3, b: DVec3, c: DVec3) -> (DVec3, f64) {
    let (u, v) = (b - a, c - a);
    let n = u.cross(v);
    let den = 2.0 * n.length_squared();
    if den <= 0.0 {
        let m = (a + b + c) / 3.0;
        return (m, f64::INFINITY);
    }
    let off = (v * u.length_squared() - u * v.length_squared()).cross(n) / den;
    (a + off, off.length())
}

/// The six dihedral angles of a tet, in radians, one per edge of
/// `kangal_field::TET_EDGES`.
pub fn dihedral_angles(p: [DVec3; 4]) -> [f64; 6] {
    // Outward face normals, face k opposite corner k.
    let faces = kangal_field::TET_FACES;
    let mut n = [DVec3::ZERO; 4];
    for (k, f) in faces.iter().enumerate() {
        n[k] = (p[f[1]] - p[f[0]])
            .cross(p[f[2]] - p[f[0]])
            .normalize_or_zero();
    }
    let mut out = [0.0; 6];
    for (i, &(a, b)) in kangal_field::TET_EDGES.iter().enumerate() {
        // The two faces sharing edge (a, b) are the ones opposite the other
        // two corners.
        let others: Vec<usize> = (0..4).filter(|&k| k != a && k != b).collect();
        let cosang = -n[others[0]].dot(n[others[1]]);
        out[i] = cosang.clamp(-1.0, 1.0).acos();
    }
    out
}

/// Smallest and largest dihedral angle of a tet, in degrees.
pub fn dihedral_range(p: [DVec3; 4]) -> (f64, f64) {
    let a = dihedral_angles(p);
    let lo = a.iter().copied().fold(f64::INFINITY, f64::min);
    let hi = a.iter().copied().fold(0.0, f64::max);
    (lo.to_degrees(), hi.to_degrees())
}

/// Circumradius over shortest edge (0.612 for the regular tet); infinite for
/// a tet without a circumcentre.
pub fn radius_edge(p: [DVec3; 4]) -> f64 {
    let cc = circumcenter(p[0], p[1], p[2], p[3]);
    let r = cc.distance(p[0]);
    let mut lmin = f64::INFINITY;
    for &(a, b) in &kangal_field::TET_EDGES {
        lmin = lmin.min(p[a].distance(p[b]));
    }
    let ratio = r / lmin;
    if ratio.is_nan() {
        f64::INFINITY
    } else {
        ratio
    }
}

/// Distance from `p` to the triangle `(a, b, c)` (degenerate triangles, also
/// segments given as `c == b`, are handled).
pub fn point_triangle_distance(p: DVec3, a: DVec3, b: DVec3, c: DVec3) -> f64 {
    let seg = |p: DVec3, a: DVec3, b: DVec3| {
        let d = b - a;
        let l2 = d.length_squared();
        let t = if l2 > 0.0 {
            ((p - a).dot(d) / l2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        p.distance(a + d * t)
    };
    let n = (b - a).cross(c - a);
    let n2 = n.length_squared();
    if n2 > 1e-300 {
        // Inside test by the signs of the sub-triangle normals.
        let inside = (b - a).cross(p - a).dot(n) >= 0.0
            && (c - b).cross(p - b).dot(n) >= 0.0
            && (a - c).cross(p - c).dot(n) >= 0.0;
        if inside {
            return ((p - a).dot(n)).abs() / n2.sqrt();
        }
    }
    seg(p, a, b).min(seg(p, b, c)).min(seg(p, c, a))
}

#[cfg(test)]
#[path = "predicates_tests.rs"]
mod tests;
