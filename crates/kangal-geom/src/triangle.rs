// SPDX-License-Identifier: AGPL-3.0-or-later
//! Distances and crossings of triangles and segments in space, shared by
//! the mesh operations and the culling of exact ones.

use glam::DVec3;

/// A triangle by its corners.
pub type Corners = [DVec3; 3];

/// The point of triangle `[a, b, c]` nearest `p`.
pub fn closest_on_triangle(p: DVec3, [a, b, c]: Corners) -> DVec3 {
    let n = (b - a).cross(c - a);
    let nn = n.length_squared();
    if nn > 0.0 {
        let q = p - n * (n.dot(p - a) / nn);
        let inside = [(a, b), (b, c), (c, a)]
            .iter()
            .all(|&(x, y)| (y - x).cross(q - x).dot(n) >= 0.0);
        if inside {
            return q;
        }
    }
    [(a, b), (b, c), (c, a)]
        .iter()
        .map(|&(x, y)| {
            let d = y - x;
            let t = if d.length_squared() > 0.0 {
                ((p - x).dot(d) / d.length_squared()).clamp(0.0, 1.0)
            } else {
                0.0
            };
            x + d * t
        })
        .min_by(|x, y| p.distance_squared(*x).total_cmp(&p.distance_squared(*y)))
        .unwrap_or(a)
}

/// Closest points of the segments `p0 p1` and `q0 q1` (closed form).
pub fn segment_segment(p0: DVec3, p1: DVec3, q0: DVec3, q1: DVec3) -> (DVec3, DVec3) {
    let (d1, d2, r) = (p1 - p0, q1 - q0, p0 - q0);
    let (a, e, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    let tiny = 1e-24;
    let (s, t) = if a <= tiny && e <= tiny {
        (0.0, 0.0)
    } else if a <= tiny {
        (0.0, (f / e).clamp(0.0, 1.0))
    } else {
        let c = d1.dot(r);
        if e <= tiny {
            ((-c / a).clamp(0.0, 1.0), 0.0)
        } else {
            let b = d1.dot(d2);
            let denom = a * e - b * b;
            let mut s = if denom > 1e-12 * a * e {
                ((b * f - c * e) / denom).clamp(0.0, 1.0)
            } else {
                0.0 // parallel: any s; the clamping below finds the pair
            };
            let mut t = (b * s + f) / e;
            if t < 0.0 {
                t = 0.0;
                s = (-c / a).clamp(0.0, 1.0);
            } else if t > 1.0 {
                t = 1.0;
                s = ((b - c) / a).clamp(0.0, 1.0);
            }
            (s, t)
        }
    };
    (p0 + d1 * s, q0 + d2 * t)
}

/// Where segment `p..q` crosses triangle `t` (not when it lies in its
/// plane).
pub fn segment_hits(p: DVec3, q: DVec3, t: &Corners) -> bool {
    let d = q - p;
    let (e1, e2) = (t[1] - t[0], t[2] - t[0]);
    let h = d.cross(e2);
    let det = e1.dot(h);
    if det.abs() < 1e-15 * e1.length() * e2.length() * d.length().max(1e-300) {
        return false;
    }
    let inv = 1.0 / det;
    let s = p - t[0];
    let u = inv * s.dot(h);
    if !(0.0..=1.0).contains(&u) {
        return false;
    }
    let qv = s.cross(e1);
    let v = inv * d.dot(qv);
    if v < 0.0 || u + v > 1.0 {
        return false;
    }
    let w = inv * e2.dot(qv);
    (0.0..=1.0).contains(&w)
}

/// Do two triangles cross (an edge of one through the other)?
pub fn triangles_cross(a: &Corners, b: &Corners) -> bool {
    (0..3).any(|k| segment_hits(a[k], a[(k + 1) % 3], b))
        || (0..3).any(|k| segment_hits(b[k], b[(k + 1) % 3], a))
}

/// The least distance between two triangles: 0 when they cross, else
/// reached at a corner of one or between two sides.
///
/// With it a point of each that far apart; of triangles that cross, two of
/// the points nearest among their corners and sides.
pub fn triangle_distance(a: &Corners, b: &Corners) -> (f64, DVec3, DVec3) {
    let mut best = (f64::INFINITY, a[0], b[0]);
    let mut take = |p: DVec3, q: DVec3| {
        let d = p.distance_squared(q);
        if d < best.0 {
            best = (d, p, q);
        }
    };
    for k in 0..3 {
        take(a[k], closest_on_triangle(a[k], *b));
        take(closest_on_triangle(b[k], *a), b[k]);
        for m in 0..3 {
            let (p, q) = segment_segment(a[k], a[(k + 1) % 3], b[m], b[(m + 1) % 3]);
            take(p, q);
        }
    }
    let (d, p, q) = best;
    if d > 0.0 && triangles_cross(a, b) {
        return (0.0, p, q);
    }
    (d.sqrt(), p, q)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn triangle_distances_by_corner_side_and_crossing() {
        let v = DVec3::new;
        let a = [v(0.0, 0.0, 0.0), v(4.0, 0.0, 0.0), v(0.0, 4.0, 0.0)];
        // A corner over the inside.
        let over = [v(1.0, 1.0, 2.0), v(1.0, 1.0, 5.0), v(2.0, 1.0, 5.0)];
        assert!((triangle_distance(&a, &over).0 - 2.0).abs() < 1e-12);
        // Two sides, crossing in projection beyond both insides.
        let side = [v(2.0, -1.0, 1.0), v(2.0, -1.0, 9.0), v(2.0, -3.0, 1.0)];
        assert!((triangle_distance(&a, &side).0 - 2f64.sqrt()).abs() < 1e-12);
        // Through each other, no corner on the other.
        let through = [v(1.0, 1.0, -1.0), v(1.0, 1.0, 1.0), v(1.5, 1.0, 1.0)];
        assert_eq!(triangle_distance(&a, &through).0, 0.0);
        assert!(triangles_cross(&a, &through));
    }
}
