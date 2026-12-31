// SPDX-License-Identifier: AGPL-3.0-or-later
//! Does it stand by itself? The middle of the mass over the hull of all that
//! touches the plate, for the whole and for every height while it grows.

use super::{Tri3, TOUCH};
use crate::nest::hull;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// What tips at less than this is offered a brim, radians: a preset of ours.
pub const LEAN: f64 = 10.0 * PI / 180.0;
/// So many heights are looked at while it grows.
const HEIGHTS: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    /// How far it can be leant before it tips, radians, at the worst height;
    /// below 0: it falls while it is printed.
    pub lean: f64,
    /// The sideways push it bears there, over its weight.
    pub push: f64,
    /// The height it had grown to there, mm.
    pub height: f64,
    /// A brim this wide lets it lean by [`LEAN`], mm; 0: none is needed.
    pub brim: f64,
}

/// How the parts and supports `tris`, which stand on the plate, bear being
/// pushed with a brim `brim` wide round them. `None`: nothing touches the
/// plate, or there is no volume.
pub fn stand(tris: &[Tri3], brim: f64) -> Option<Stand> {
    let points = tris.iter().flatten();
    let high = points.clone().map(|p| p.z).fold(0.0, f64::max);
    let foot = hull(
        points
            .filter(|p| p.z < TOUCH)
            .map(|p| p.truncate())
            .collect(),
    );
    if foot.len() < 3 || high <= 0.0 {
        return None;
    }
    let mut worst: Option<Stand> = None;
    for k in 1..=HEIGHTS {
        let height = high * k as f64 / HEIGHTS as f64;
        let Some(centre) = middle(tris, height) else {
            continue;
        };
        let own = reach(&foot, centre.truncate());
        let out = own + brim;
        let up = centre.z.max(1e-9);
        let lean = (out / up).atan();
        if worst.is_none_or(|w| lean < w.lean) {
            worst = Some(Stand {
                lean,
                push: out / up,
                height,
                brim: (up * LEAN.tan() - own).max(0.0),
            });
        }
    }
    worst
}

/// How far `p` is inside a convex ring; below 0: outside, by the side it is
/// farthest beyond.
fn reach(ring: &[DVec2], p: DVec2) -> f64 {
    let n = ring.len();
    let off = |i: usize| {
        let (a, b) = (ring[i], ring[(i + 1) % n]);
        (b - a).normalize_or_zero().perp_dot(p - a)
    };
    (0..n).map(off).fold(f64::INFINITY, f64::min)
}

/// The middle of the mass below `height`: of the pyramids from a point in the
/// plane of the cut over every piece of the skin below it, so that the cut
/// itself adds nothing.
fn middle(tris: &[Tri3], height: f64) -> Option<DVec3> {
    let top = DVec3::Z * height;
    let (mut volume, mut moment) = (0.0, DVec3::ZERO);
    let mut add = |a: DVec3, b: DVec3, c: DVec3| {
        let six = (a - top).dot((b - top).cross(c - top));
        volume += six;
        moment += six * 0.25 * (a + b + c + top);
    };
    for t in tris {
        if t.iter().all(|p| p.z <= height) {
            add(t[0], t[1], t[2]);
            continue;
        }
        // The piece of the triangle below the cut: up to four corners.
        let mut own: [DVec3; 4] = [DVec3::ZERO; 4];
        let mut n = 0;
        for k in 0..3 {
            let (p, q) = (t[k], t[(k + 1) % 3]);
            if p.z <= height {
                own[n] = p;
                n += 1;
            }
            if (p.z <= height) != (q.z <= height) {
                own[n] = p.lerp(q, (height - p.z) / (q.z - p.z));
                n += 1;
            }
        }
        for k in 2..n {
            add(own[0], own[k - 1], own[k]);
        }
    }
    (volume.abs() > 1e-9).then(|| moment / volume)
}
