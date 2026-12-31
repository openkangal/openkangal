// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies of a choke or transformer: outlines and how thick they are. The
//! middle leg stands on the origin, along Z.

use super::{Found, CLEAR};
use crate::P;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    Core,
    /// The coil next to the leg, or the only one.
    First,
    Second,
}

/// The plane of an outline.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lies {
    /// The first number along Z, the second along X.
    Upright,
    /// Along X and Y.
    Flat,
}

/// A piece of a closed outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    Line([P; 2]),
    /// To the left from its first end to its second.
    Arc {
        centre: P,
        ends: [P; 2],
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Drawn {
    pub role: Role,
    pub lies: Lies,
    /// The outside, then the holes.
    pub loops: Vec<Vec<Piece>>,
    /// mm, half of it on each side of the plane.
    pub thick: f64,
}

/// Lines through all corners and back to the first.
fn closed(corners: &[P]) -> Vec<Piece> {
    let next = corners.iter().cycle().skip(1);
    corners
        .iter()
        .zip(next)
        .map(|(a, b)| Piece::Line([*a, *b]))
        .collect()
}

/// The outline `r` outside of a leg of `2 x` by `2 y`.
fn around([x, y]: P, r: f64) -> Vec<Piece> {
    // The corners from the lower right one on, to the left, and the two ways
    // out of each.
    let corners = [
        ([x, -y], [0.0, -1.0], [1.0, 0.0]),
        ([x, y], [1.0, 0.0], [0.0, 1.0]),
        ([-x, y], [0.0, 1.0], [-1.0, 0.0]),
        ([-x, -y], [-1.0, 0.0], [0.0, -1.0]),
    ];
    let off = |c: P, way: P| [c[0] + r * way[0], c[1] + r * way[1]];
    let mut out = Vec::new();
    for (i, (c, from, to)) in corners.iter().enumerate() {
        let (after, before, _) = corners[(i + 1) % 4];
        out.push(Piece::Arc {
            centre: *c,
            ends: [off(*c, *from), off(*c, *to)],
        });
        out.push(Piece::Line([off(*c, *to), off(after, before)]));
    }
    out
}

impl Found {
    pub fn drawn(&self) -> Vec<Drawn> {
        let s = &self.size;
        let (z, x) = (0.5 * s.high, 0.5 * s.leg);
        let far = x + s.wide;
        let (top, side) = (z + 0.5 * s.leg, far + 0.5 * s.leg);
        let mut loops = vec![closed(&[
            [-top, -side],
            [top, -side],
            [top, side],
            [-top, side],
        ])];
        if self.gap > 0.0 {
            // Both windows and the gap are one hole.
            let g = 0.5 * self.gap;
            loops.push(closed(&[
                [-z, far],
                [-z, x],
                [-g, x],
                [-g, -x],
                [-z, -x],
                [-z, -far],
                [z, -far],
                [z, -x],
                [g, -x],
                [g, x],
                [z, x],
                [z, far],
            ]));
        } else {
            loops.push(closed(&[[-z, x], [z, x], [z, far], [-z, far]]));
            loops.push(closed(&[[-z, -far], [z, -far], [z, -x], [-z, -x]]));
        }
        let mut out = vec![Drawn {
            role: Role::Core,
            lies: Lies::Upright,
            loops,
            thick: s.deep,
        }];
        let leg = [x, 0.5 * s.deep];
        for (coil, role) in self.coils.iter().zip([Role::First, Role::Second]) {
            out.push(Drawn {
                role,
                lies: Lies::Flat,
                loops: vec![around(leg, coil.out[1]), around(leg, coil.out[0])],
                thick: s.high - 2.0 * CLEAR * s.wide,
            });
        }
        out
    }
}
