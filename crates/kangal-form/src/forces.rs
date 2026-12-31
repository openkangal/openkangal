// SPDX-License-Identifier: AGPL-3.0-or-later
//! The forces in a triangle.

use glam::{DMat3, DVec3};

/// The forces per length in a triangle, tension positive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Forces {
    pub largest: f64,
    pub least: f64,
    /// The direction of the largest.
    pub along: DVec3,
}

impl Forces {
    /// The principal values of a tensor that acts in the plane with the
    /// normal `n`.
    pub(crate) fn of(tensor: DMat3, n: DVec3) -> Forces {
        let u = n.any_orthonormal_vector();
        let v = n.cross(u);
        let (a, b, c) = (u.dot(tensor * u), v.dot(tensor * v), u.dot(tensor * v));
        let (mean, half) = (0.5 * (a + b), 0.5 * (a - b));
        let size = half.hypot(c);
        let turn = 0.5 * c.atan2(half);
        Forces {
            largest: mean + size,
            least: mean - size,
            along: u * turn.cos() + v * turn.sin(),
        }
    }
}

/// `a bᵀ`.
pub(crate) fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}
