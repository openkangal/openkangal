// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a short way goes through a wall.
//! T. Möller, B. Trumbore, J. Graphics Tools 2 (1997).

use super::WallGrid;
use glam::DVec3;

/// So much beyond the sides of a triangle still counts, as a part of it: two
/// triangles that share a side leave no gap between them.
const BESIDE: f64 = 1e-9;

/// A way through a wall, as seen from the wall.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Crossing {
    /// The part of the way before it.
    pub part: f64,
    /// Square to the triangle, to the side the way comes from.
    pub normal: DVec3,
}

impl WallGrid {
    /// The first triangle on the way from `a` to `b`, which is shorter than
    /// the reach the grid was made for.
    pub fn crossing(&self, a: DVec3, b: DVec3) -> Option<Crossing> {
        let mut first: Option<Crossing> = None;
        for &t in self.at(b) {
            let Some(own) = through(a, b, self.corners[t as usize]) else {
                continue;
            };
            if first.is_none_or(|f| own.part < f.part) {
                first = Some(own);
            }
        }
        first
    }
}

fn through(a: DVec3, b: DVec3, [p, q, r]: [DVec3; 3]) -> Option<Crossing> {
    let way = b - a;
    let (u, v) = (q - p, r - p);
    let square = u.cross(v);
    let towards = way.dot(square);
    if towards == 0.0 {
        return None;
    }
    let part = (p - a).dot(square) / towards;
    if !(0.0..=1.0).contains(&part) {
        return None;
    }
    let on = a + way * part - p;
    let all = square.length_squared();
    let s = on.cross(v).dot(square) / all;
    let t = u.cross(on).dot(square) / all;
    let inside = s >= -BESIDE && t >= -BESIDE && s + t <= 1.0 + BESIDE;
    inside.then(|| Crossing {
        part,
        normal: square.normalize() * -towards.signum(),
    })
}

#[cfg(test)]
mod tests {
    use super::super::plate;
    use super::*;

    #[test]
    fn a_way_through_a_plate_is_found_from_both_sides() {
        let grid = WallGrid::new(&plate(1.0, 0.0), 0.1);
        // Also on the side the two triangles share, x = y.
        for (x, y) in [(0.3, 0.3), (0.0, 0.0), (-0.7, 0.2), (0.7, -0.2)] {
            let (up, down) = (DVec3::new(x, y, 0.03), DVec3::new(x, y, -0.01));
            let own = grid.crossing(up, down).unwrap();
            assert!((own.part - 0.75).abs() < 1e-12 && own.normal.distance(DVec3::Z) < 1e-12);
            let back = grid.crossing(down, up).unwrap();
            assert!((back.part - 0.25).abs() < 1e-12 && back.normal.distance(-DVec3::Z) < 1e-12);
            assert!(grid.crossing(up, up - DVec3::Z * 0.029).is_none());
        }
        let beside = DVec3::new(1.02, 0.0, 0.03);
        assert!(grid.crossing(beside, beside - DVec3::Z * 0.06).is_none());
        assert!(grid.crossing(beside, beside - DVec3::X * 0.06).is_none());
    }
}
