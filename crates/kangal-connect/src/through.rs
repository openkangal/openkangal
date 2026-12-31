// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body that runs through a hole of another with room all round, such as
//! a screw with cut threads in a clearance hole
//! (docs/design/connections.md, "Overlaps"): told from the triangles alone,
//! where asking the exact faces of a thread takes minutes.

use crate::body::{Body, Bounds, Corners};
use crate::round::{off_axis, Round};
use glam::{DVec2, DVec3};
use kangal_geom::brep::FaceId;
use kangal_geom::surface::Surface;

/// How far a curved face may lie off its triangles, as a part of its size.
const BULGE: f64 = 0.01;

/// The axis of a hole with two directions across it.
struct Axis {
    origin: DVec3,
    x: DVec3,
    y: DVec3,
    z: DVec3,
}

impl Axis {
    fn of(hole: &Round) -> Axis {
        let x = hole.dir.any_orthonormal_vector();
        Axis {
            origin: hole.origin,
            x,
            y: hole.dir.cross(x),
            z: hole.dir,
        }
    }

    /// Across the axis and along it.
    fn local(&self, p: DVec3) -> (DVec2, f64) {
        let d = p - self.origin;
        (DVec2::new(d.dot(self.x), d.dot(self.y)), d.dot(self.z))
    }
}

/// Does `x` run through a hole of `y` with room all round, all along where
/// both are? False when that is not sure. Places nearer than `edge` to the ends of the common length are
/// left out: a head lies there on the rim of the hole.
pub(crate) fn runs_clear(x: &Body, y: &Body, common: &Bounds, edge: f64) -> bool {
    let holes = y.rounds.iter().filter(|r| !r.pin);
    let mut near = holes.filter(|h| {
        let middle = (common.0 + common.1) / 2.0;
        off_axis(middle, h.origin, h.dir) < h.radius
    });
    near.any(|h| is_clear(x, y, h, edge))
}

fn is_clear(x: &Body, y: &Body, hole: &Round, edge: f64) -> bool {
    let axis = Axis::of(hole);
    let [a, b] = [extent(x, &axis), extent(y, &axis)];
    let slab = [a[0].max(b[0]) + edge, a[1].min(b[1]) - edge];
    let [from, to] = hole.span;
    if slab[0] >= slab[1] || to <= slab[0] || from >= slab[1] {
        return false;
    }
    let mut outer: f64 = 0.0;
    for (f, t) in triangles(x) {
        let part = within(t, &axis, slab);
        let far = part.iter().map(|p| p.length()).fold(0.0, f64::max);
        if !part.is_empty() {
            outer = outer.max(far + off(x, f, &axis));
        }
    }
    let mut inner = f64::INFINITY;
    for (f, t) in triangles(y) {
        let part = within(t, &axis, slab);
        if !part.is_empty() {
            inner = inner.min(from_origin(&part) - off(y, f, &axis));
        }
    }
    // No skin of `y` comes into the hole, so the hole is empty as far in as
    // the shaft goes.
    inner > outer && outer > 0.0
}

fn triangles(b: &Body) -> impl Iterator<Item = (FaceId, &Corners)> {
    let faces = b.tris.iter().enumerate();
    faces.flat_map(|(f, tris)| tris.iter().map(move |t| (f, t)))
}

/// How far face `f` may lie off its triangles, across the axis: nothing for a
/// flat one and for a cylinder about the axis, whose corners are on it.
fn off(b: &Body, f: FaceId, axis: &Axis) -> f64 {
    let bulge = || b.boxes[f].map_or(0.0, |q| BULGE * (q.1 - q.0).length());
    match &b.solid.faces[f].surface {
        Surface::Plane(_) => 0.0,
        Surface::Cylinder(c) => {
            let along = c.frame.z.cross(axis.z).length() < 1e-6;
            let on = off_axis(c.frame.origin, axis.origin, axis.z) < 1e-6 * (1.0 + c.radius);
            if along && on {
                0.0
            } else {
                bulge()
            }
        }
        _ => bulge(),
    }
}

/// From where to where a body goes along the axis.
fn extent(b: &Body, axis: &Axis) -> [f64; 2] {
    let all = b.tris.iter().flatten().flatten();
    all.fold([f64::INFINITY, f64::NEG_INFINITY], |s, p| {
        let at = axis.local(*p).1;
        [s[0].min(at), s[1].max(at)]
    })
}

/// The part of `t` between two heights, seen along the axis.
fn within(t: &Corners, axis: &Axis, slab: [f64; 2]) -> Vec<DVec2> {
    let mut out: Vec<(DVec2, f64)> = t.iter().map(|p| axis.local(*p)).collect();
    for (at, side) in [(slab[0], 1.0), (slab[1], -1.0)] {
        let whole = std::mem::take(&mut out);
        for (i, a) in whole.iter().enumerate() {
            let b = &whole[(i + 1) % whole.len()];
            let [da, db] = [a, b].map(|p| side * (p.1 - at));
            if da >= 0.0 {
                out.push(*a);
            }
            if (da > 0.0 && db < 0.0) || (da < 0.0 && db > 0.0) {
                out.push((a.0.lerp(b.0, da / (da - db)), at));
            }
        }
    }
    out.into_iter().map(|p| p.0).collect()
}

/// How near the convex outline `p` comes to the origin: 0 around it.
fn from_origin(p: &[DVec2]) -> f64 {
    let sides = || (0..p.len()).map(|i| (p[i], p[(i + 1) % p.len()]));
    let turns = || sides().map(|(a, b)| a.perp_dot(b));
    // One seen edge-on turns nowhere and is around nothing.
    let around =
        turns().any(|t| t != 0.0) && (turns().all(|t| t >= 0.0) || turns().all(|t| t <= 0.0));
    if around {
        return 0.0;
    }
    let distance = |(a, b): (DVec2, DVec2)| {
        let d = b - a;
        let at = match d.length_squared() {
            0.0 => 0.0,
            long => (-a.dot(d) / long).clamp(0.0, 1.0),
        };
        (a + d * at).length()
    };
    sides().map(distance).fold(f64::INFINITY, f64::min)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_outline_is_as_far_as_its_nearest_side() {
        let far = [(3.0, -1.0), (5.0, 0.0), (3.0, 1.0)].map(|(x, y)| DVec2::new(x, y));
        assert!((from_origin(&far) - 3.0).abs() < 1e-12);
        let around = [(-1.0, -1.0), (2.0, 0.0), (-1.0, 1.0)].map(|(x, y)| DVec2::new(x, y));
        assert_eq!(from_origin(&around), 0.0);
        let flat = [(2.0, 0.0), (2.0, 0.0), (4.0, 0.0)].map(|(x, y)| DVec2::new(x, y));
        assert!((from_origin(&flat) - 2.0).abs() < 1e-12);
    }

    #[test]
    fn a_triangle_is_cut_to_the_slab() {
        let axis = Axis {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
            z: DVec3::Z,
        };
        // It gets farther from the axis with its height.
        let t = [
            DVec3::new(1.0, 0.0, 0.0),
            DVec3::new(9.0, 0.0, 8.0),
            DVec3::new(9.0, 1.0, 8.0),
        ];
        let part = within(&t, &axis, [1.0, 3.0]);
        let far = part.iter().map(|p| p.length()).fold(0.0, f64::max);
        assert!((from_origin(&part) - 2.0).abs() < 1e-12);
        assert!((far - 4.0_f64.hypot(0.375)).abs() < 1e-12, "{far}");
        assert!(within(&t, &axis, [-2.0, -1.0]).is_empty());
    }
}
