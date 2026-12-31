// SPDX-License-Identifier: AGPL-3.0-or-later
//! The friction between a wall and the fluid beside it.

use crate::scheme::BoundShape;
use glam::{DMat3, DVec3};

/// How much faster than the wall the fluid passes, such that the viscosity
/// over the distance of the cell times this is the pull on the wall.
///
/// In a laminar layer the velocity is a parabola from the wall through the
/// cell with its slope there. With a law of the wall in the viscosity (`law`)
/// the difference itself is asked for, as beside a piece that the cell does not
/// lie squarely before.
pub(crate) fn slip(s: &BoundShape, u: DVec3, turn: &DMat3, wall: DVec3, law: bool) -> DVec3 {
    let past = u + *turn * s.shift - wall;
    let past = if law || !s.square {
        past
    } else {
        past * 2.0 + *turn * s.unit * s.apart
    };
    past - s.unit * past.dot(s.unit)
}
