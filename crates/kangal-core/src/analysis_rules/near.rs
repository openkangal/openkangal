// SPDX-License-Identifier: AGPL-3.0-or-later
//! How near faces are to each other, by their triangles, and whether two of
//! them meet smoothly.

use crate::build::Shape;
use glam::DVec3;
use kangal_kernel::geom::Tri;

type Box3 = (DVec3, DVec3);

fn bounds<'t>(tris: impl Iterator<Item = &'t Tri>) -> Box3 {
    let start = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    let points = tris.flat_map(|t| t.p);
    points.fold(start, |(lo, hi), p| (lo.min(p), hi.max(p)))
}

fn apart(a: Box3, b: Box3, gap: f64) -> bool {
    (a.0 - gap).cmpgt(b.1).any() || (b.0 - gap).cmpgt(a.1).any()
}

fn of_face(solid: &Shape, face: usize) -> impl Iterator<Item = &Tri> {
    let own = solid.mesh.tris.iter();
    own.filter(move |t| t.face as usize == face)
}

/// Does face `face` of a solid come as near as `gap` to `other`?
pub(super) fn comes_near((solid, face): (&Shape, usize), other: &Shape, gap: f64) -> bool {
    let own = bounds(of_face(solid, face));
    let close = |t: &&Tri| !apart(bounds(std::iter::once(*t)), own, gap);
    let close: Vec<&Tri> = other.mesh.tris.iter().filter(close).collect();
    of_face(solid, face).any(|t| {
        let around = bounds(std::iter::once(t));
        let mut near = (close.iter()).filter(|o| !apart(bounds(std::iter::once(**o)), around, gap));
        near.any(|o| distance(&t.p, &o.p) <= gap)
    })
}

/// The least distance of two triangles that do not cut through each other.
fn distance(a: &[DVec3; 3], b: &[DVec3; 3]) -> f64 {
    let mut least = f64::INFINITY;
    for i in 0..3 {
        least = least.min(to_triangle(a[i], b)).min(to_triangle(b[i], a));
        for k in 0..3 {
            let (own, other) = ([a[i], a[(i + 1) % 3]], [b[k], b[(k + 1) % 3]]);
            least = least.min(of_lines(own, other));
        }
    }
    least
}

fn to_triangle(p: DVec3, t: &[DVec3; 3]) -> f64 {
    let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
    let foot = p - n * (p - t[0]).dot(n);
    let inside = (0..3).all(|k| (t[(k + 1) % 3] - t[k]).cross(foot - t[k]).dot(n) >= 0.0);
    if inside && n != DVec3::ZERO {
        return p.distance(foot);
    }
    let sides = (0..3).map(|k| to_line(p, [t[k], t[(k + 1) % 3]]));
    sides.fold(f64::INFINITY, f64::min)
}

fn to_line(p: DVec3, [a, b]: [DVec3; 2]) -> f64 {
    let d = b - a;
    let long = d.length_squared();
    let at = if long > 0.0 {
        (p - a).dot(d) / long
    } else {
        0.0
    };
    p.distance(a + d * at.clamp(0.0, 1.0))
}

/// Of two pieces of lines.
fn of_lines(a: [DVec3; 2], b: [DVec3; 2]) -> f64 {
    let (u, v, w) = (a[1] - a[0], b[1] - b[0], a[0] - b[0]);
    let (uu, uv, vv) = (u.dot(u), u.dot(v), v.dot(v));
    let (uw, vw) = (u.dot(w), v.dot(w));
    let det = uu * vv - uv * uv;
    if det > 1e-12 * uu * vv {
        let (s, t) = ((uv * vw - vv * uw) / det, (uu * vw - uv * uw) / det);
        if (0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t) {
            return (a[0] + u * s).distance(b[0] + v * t);
        }
    }
    // Else an end of one of them is the nearest.
    let ends = [
        to_line(a[0], b),
        to_line(a[1], b),
        to_line(b[0], a),
        to_line(b[1], a),
    ];
    ends.into_iter().fold(f64::INFINITY, f64::min)
}

/// Do two faces of `solid` meet along an edge, their normals there no further
/// apart than the angle with the cosine `least`?
pub(super) fn is_smooth(solid: &Shape, faces: [usize; 2], least: f64) -> bool {
    let [a, b] = faces.map(|f| of_face(solid, f).collect::<Vec<_>>());
    if apart(bounds(a.iter().copied()), bounds(b.iter().copied()), 1e-6) {
        return false;
    }
    let same = |p: DVec3, q: DVec3| p.distance_squared(q) < 1e-12;
    let side = |t: &Tri, i: usize| [t.p[i], t.p[(i + 1) % 3]];
    let (mut met, mut smooth) = (0usize, 0usize);
    for s in a.iter().flat_map(|t| (0..3).map(move |i| (t, i))) {
        for o in b.iter().flat_map(|t| (0..3).map(move |i| (t, i))) {
            let ([p, q], [u, v]) = (side(s.0, s.1), side(o.0, o.1));
            if (same(p, u) && same(q, v)) || (same(p, v) && same(q, u)) {
                met += 1;
                // Triangles of a curved face look a little off its own
                // direction: the edge between them is judged with that.
                let off = turn_within(&a, s.0) + turn_within(&b, o.0);
                let turned = s.0.normal.dot(o.0.normal).clamp(-1.0, 1.0).acos();
                smooth += usize::from(turned <= least.acos() + off);
            }
        }
    }
    met > 0 && smooth == met
}

/// Half the angle by which a triangle beside `t` looks another way.
fn turn_within(face: &[&Tri], t: &Tri) -> f64 {
    let shares = |o: &&&Tri| {
        let common =
            o.p.iter()
                .filter(|p| t.p.iter().any(|q| p.distance_squared(*q) < 1e-12));
        common.count() == 2
    };
    let turned = |o: &&Tri| o.normal.dot(t.normal).clamp(-1.0, 1.0).acos();
    0.5 * face.iter().filter(shares).map(turned).fold(0.0, f64::max)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tri(p: [[f64; 3]; 3]) -> [DVec3; 3] {
        p.map(DVec3::from)
    }

    #[test]
    fn triangles_are_as_far_apart_as_they_look() {
        let flat = tri([[0.0; 3], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]]);
        // Over its inside, beside an edge, beside a corner.
        let of = |x: f64, y: f64, z: f64| {
            let up = tri([[x, y, z], [x + 1.0, y, z + 5.0], [x, y + 1.0, z + 5.0]]);
            distance(&flat, &up)
        };
        assert!((of(2.0, 2.0, 0.5) - 0.5).abs() < 1e-12);
        assert!((of(3.0, -4.0, 0.0) - 20.0 / 26.0f64.sqrt()).abs() < 1e-12);
        assert!((of(-3.0, -4.0, 0.0) - 4.938_078_1).abs() < 1e-6);
        // Two that cross without a corner of one over the other.
        let long = tri([[-20.0, 1.0, 2.0], [20.0, 1.0, 2.0], [0.0, -30.0, 2.0]]);
        assert!((distance(&flat, &long) - 2.0).abs() < 1e-12);
        let over = of_lines(
            [DVec3::ZERO, DVec3::X * 4.0],
            [DVec3::new(2.0, -1.0, 3.0), DVec3::new(2.0, 1.0, 3.0)],
        );
        assert!((over - 3.0).abs() < 1e-12);
    }
}
