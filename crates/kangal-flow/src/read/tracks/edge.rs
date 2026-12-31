// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the body ends beside a flat piece of its wall.

use glam::DVec3;

/// A flat piece of a wall: its middle, and its normal into the body.
pub(super) type Flat = (DVec3, DVec3);

/// Is `q`, on the plane of `own` or beyond it, in the body? `others`: the other pieces of the same
/// cell. A piece is known by its plane alone, and that goes on past the edges of the body: what
/// flies by the end of a rod crosses the plane of its front and has not struck it. Over an outer
/// edge of the body each of both pieces lies behind the plane of the other, and only what is
/// behind both is inside. In a corner of the room one plane is enough.
pub(super) fn is_in_body(own: Flat, others: impl Iterator<Item = Flat>, q: DVec3) -> bool {
    let (on, n) = own;
    let is_past = |(at, m): Flat| {
        let is_edge = (at - on).dot(n) > 0.0 && (on - at).dot(m) > 0.0;
        is_edge && (q - at).dot(m) < 0.0
    };
    !others.into_iter().any(is_past)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The front end of a rod along z from 0 on, in a stream along x: a piece of its front and
    /// one of its end.
    const FRONT: Flat = (DVec3::new(0.0, 0.0, 0.5), DVec3::X);
    const END: Flat = (DVec3::new(0.5, 0.0, 0.0), DVec3::Z);

    #[test]
    fn what_flies_by_the_end_of_a_rod_does_not_strike_its_front() {
        let front = |z: f64| is_in_body(FRONT, [END].into_iter(), DVec3::new(0.0, 0.0, z));
        assert!(front(0.4) && front(0.01));
        assert!(!front(-0.01) && !front(-0.6));
        // And what flies along the end into the stream behind it is not in the body either.
        let end = |x: f64| is_in_body(END, [FRONT].into_iter(), DVec3::new(x, 0.0, 0.0));
        assert!(end(0.3) && !end(-0.3));
    }

    #[test]
    fn in_a_corner_of_a_room_one_wall_is_enough() {
        // The fluid is at x < 0 and z < 0.
        let (a, b) = ((DVec3::NEG_Z, DVec3::X), (DVec3::NEG_X, DVec3::Z));
        assert!(is_in_body(a, [b].into_iter(), DVec3::NEG_Z * 0.5));
        assert!(is_in_body(b, [a].into_iter(), DVec3::NEG_X * 0.5));
    }

    /// Both sides of a thin plate in one cell.
    #[test]
    fn a_plate_thinner_than_a_cell_is_struck() {
        let (a, b) = ((DVec3::ZERO, DVec3::X), (DVec3::X * 0.1, DVec3::NEG_X));
        assert!(is_in_body(a, [b].into_iter(), DVec3::Y * 3.0));
    }
}
