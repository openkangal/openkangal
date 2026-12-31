// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a closed skin of triangles holds: volume, middle and how hard it is
//! to turn, for a density of 1.

use super::Wall;
use glam::{DMat3, DVec3};

/// m³, the middle of it, and its moments of inertia about that, m⁵. The
/// triangles are turned outwards.
pub(crate) fn measured(triangles: impl Iterator<Item = [DVec3; 3]>) -> (f64, DVec3, DMat3) {
    let (mut volume, mut first, mut second) = (0.0, DVec3::ZERO, DMat3::ZERO);
    for [a, b, c] in triangles {
        // The body from the origin to the triangle.
        let six = a.dot(b.cross(c));
        let sum = a + b + c;
        volume += six / 6.0;
        first += sum * (six / 24.0);
        for v in [sum, a, b, c] {
            second += outer(v) * (six / 120.0);
        }
    }
    let middle = match volume.abs() > 0.0 {
        true => first / volume,
        false => DVec3::ZERO,
    };
    let own = second - outer(middle) * volume;
    let whole = own.x_axis.x + own.y_axis.y + own.z_axis.z;
    (volume, middle, DMat3::IDENTITY * whole - own)
}

fn outer(v: DVec3) -> DMat3 {
    DMat3::from_cols(v * v.x, v * v.y, v * v.z)
}

impl Wall {
    fn skin(&self) -> impl Iterator<Item = [DVec3; 3]> + '_ {
        (0..self.triangles.len()).map(|t| self.corners(t))
    }

    /// m³ and m of a closed part.
    pub fn volume(&self) -> (f64, DVec3) {
        let (volume, middle, _) = measured(self.skin());
        (volume, middle)
    }

    /// How hard it is to turn about a line through `point`, for a density of
    /// 1, m⁵.
    pub fn inertia(&self, point: DVec3, axis: DVec3) -> f64 {
        let (volume, middle, own) = measured(self.skin());
        let arm = (middle - point).reject_from_normalized(axis);
        axis.dot(own * axis) + volume * arm.length_squared()
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A box from `lo` to `hi`, turned outwards.
    pub(crate) fn block(lo: DVec3, hi: DVec3) -> Wall {
        let pick = |i: usize, k: usize| if i >> k & 1 == 1 { hi[k] } else { lo[k] };
        let points = (0..8).map(|i| DVec3::new(pick(i, 0), pick(i, 1), pick(i, 2)));
        let sides: [[u32; 4]; 6] = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let two = |[a, b, c, d]: [u32; 4]| [[a, b, c], [a, c, d]];
        Wall {
            name: "block".into(),
            points: points.collect(),
            triangles: sides.into_iter().flat_map(two).collect(),
            ..Wall::default()
        }
    }

    #[test]
    fn a_box_is_as_heavy_and_as_hard_to_turn_as_known() {
        let (lo, hi) = (DVec3::new(1.0, -1.0, 2.0), DVec3::new(3.0, 2.0, 6.0));
        let wall = block(lo, hi);
        let (volume, middle) = wall.volume();
        assert!((volume - 24.0).abs() < 1e-12);
        assert!(middle.distance(DVec3::new(2.0, 0.5, 4.0)) < 1e-12);
        // About the edge along z.
        let own = wall.inertia(DVec3::new(1.0, -1.0, 9.0), DVec3::Z);
        assert!((own - 24.0 * (4.0 + 9.0) / 3.0).abs() < 1e-10);
    }
}
