// SPDX-License-Identifier: AGPL-3.0-or-later
//! The line through a wall at a point picked on it: square to the face
//! there, to where it leaves the material.

use crate::build::Shape;
use glam::DVec3;

/// Hits closer than this part of the size of the solid are the face itself.
const HERE: f64 = 1e-6;

/// Both ends of the shortest line through the material from `at` square to one
/// of `faces`: where two meet, along the wall of the one through the other.
pub(crate) fn through(solid: &Shape, faces: &[usize], at: DVec3) -> Option<[DVec3; 2]> {
    let (lo, hi) = solid.mesh.bounds()?;
    let near = HERE * lo.distance(hi);
    let exit = |face: &usize| {
        let face = solid.solid.faces.get(*face)?;
        let (uv, start) = face.surface.closest(at);
        let way = (-face.normal(uv)).try_normalize()?;
        let hits = solid.mesh.tris.iter().filter_map(|t| hit(start, way, t.p));
        let far = hits.filter(|t| *t > near).reduce(f64::min)?;
        Some([start, start + far * way])
    };
    let long = |l: &[DVec3; 2]| l[0].distance(l[1]);
    let all = faces.iter().filter_map(exit);
    all.min_by(|a, b| long(a).total_cmp(&long(b)))
}

/// How far along `way` the line from `from` meets the triangle; one that
/// runs in its plane does not.
fn hit(from: DVec3, way: DVec3, [a, b, c]: [DVec3; 3]) -> Option<f64> {
    /// Lines through the seam of two triangles meet at least one.
    const SLACK: f64 = 1e-6;
    let (e, f) = (b - a, c - a);
    let n = e.cross(f);
    let facing = n.dot(way);
    if facing.abs() <= 1e-9 * n.length() {
        return None;
    }
    let along = n.dot(a - from) / facing;
    let p = from + along * way - a;
    let square = n.length_squared();
    let v = p.cross(f).dot(n) / square;
    let w = e.cross(p).dot(n) / square;
    (v >= -SLACK && w >= -SLACK && v + w <= 1.0 + SLACK).then_some(along)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_meets_a_triangle_and_its_border() {
        let t = [DVec3::Z, DVec3::Z + DVec3::X, DVec3::Z + DVec3::Y];
        let at = |x: f64, y: f64| hit(DVec3::new(x, y, 0.0), DVec3::Z, t);
        assert_eq!(at(0.25, 0.25), Some(1.0));
        assert!(at(0.5, 0.5).is_some() && at(0.0, 0.0).is_some());
        assert_eq!(at(0.6, 0.6), None);
        assert_eq!(hit(DVec3::ZERO, DVec3::X, t), None);
        assert_eq!(hit(DVec3::new(0.2, 0.2, 2.0), DVec3::Z, t), Some(-1.0));
    }
}
