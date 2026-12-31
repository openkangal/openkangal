// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts that several tests use.

use crate::{Nearest, Opening, Room, Walls};
use glam::DVec3;
use std::f64::consts::TAU;

/// Bores in a block: one blind along x, two up from it, in metres of a real
/// part. Nearest walls of two bores are not quite those of their union, but the
/// surface is.
pub struct Bores;

impl Walls for Bores {
    fn nearest(&self, p: DVec3) -> Nearest {
        let bore = |through: DVec3, along: DVec3, radius: f64, face| {
            let from = p - through;
            let at = from.dot(along);
            let out = from - along * at;
            let side = radius - out.length();
            let unit = out
                .try_normalize()
                .unwrap_or(along.any_orthonormal_vector());
            Nearest {
                distance: side,
                point: p + unit * side,
                face,
            }
        };
        let end = |mut n: Nearest, axis: DVec3, stop: f64, sign: f64| {
            let to = sign * (stop - p.dot(axis));
            if to < n.distance {
                n.distance = to;
                n.point = p + axis * (sign * to);
            }
            n
        };
        let start = DVec3::new(0.0, 0.02, 0.015);
        let main = end(bore(start, DVec3::X, 0.008, 1), DVec3::X, 0.07, 1.0);
        let branch = |x: f64, face| {
            let b = bore(start + DVec3::X * x, DVec3::Z, 0.005, face);
            end(b, DVec3::Z, 0.015, -1.0)
        };
        [main, branch(0.025, 2), branch(0.055, 3)]
            .into_iter()
            .max_by(|a, b| a.distance.total_cmp(&b.distance))
            .unwrap()
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        (DVec3::ZERO, DVec3::new(0.08, 0.04, 0.04))
    }
}

impl Bores {
    /// Closed at the left side (0) and at the two branches on top (1, 2).
    pub fn room() -> Room {
        let rim = |centre: DVec3, u: DVec3, v: DVec3, r: f64| -> Vec<DVec3> {
            (0..64)
                .map(|i| TAU * i as f64 / 64.0)
                .map(|a| centre + (u * a.cos() + v * a.sin()) * r)
                .collect()
        };
        let hole = |id, centre, outward: DVec3, u, v, r| Opening {
            id,
            through: centre,
            outward,
            rim: vec![rim(centre, u, v, r)],
        };
        let (x, y, z) = (DVec3::X, DVec3::Y, DVec3::Z);
        Room::Inside(vec![
            hole(0, DVec3::new(0.0, 0.02, 0.015), -x, y, z, 0.008),
            hole(1, DVec3::new(0.025, 0.02, 0.04), z, x, y, 0.005),
            hole(2, DVec3::new(0.055, 0.02, 0.04), z, x, y, 0.005),
        ])
    }
}
