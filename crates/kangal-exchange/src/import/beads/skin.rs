// SPDX-License-Identifier: AGPL-3.0-or-later
//! Beads as closed skins, each bit for itself: their volumes add up to what
//! came out of the nozzle.

use super::super::mesh::MeshData;
use super::Bead;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// A half circle in so many pieces while there are few beads.
const FINE: usize = 4;
const COARSE: usize = 2;
/// More beads than this get the coarse one; more than the second are not drawn.
const FEW: usize = 10_000;
const MOST: usize = 100_000;

/// The outline of a bead across its way, against the clock, `[aside, up]` from
/// its middle; its area is that of the bead.
fn outline(bead: &Bead, round: usize) -> Vec<DVec2> {
    let [width, height] = bead.size();
    let r = 0.5 * height;
    let flat = 0.5 * width - r;
    let mut out = Vec::with_capacity(2 * (round + 1));
    for (side, start) in [(flat, -0.5 * PI), (-flat, 0.5 * PI)] {
        for k in 0..=round {
            let turn = start + PI * k as f64 / round as f64;
            let at = DVec2::new(side + r * turn.cos(), r * turn.sin());
            // Of a round one both halves meet in two points.
            if out
                .last()
                .is_none_or(|p: &DVec2| p.distance(at) > 1e-9 * height)
            {
                out.push(at);
            }
        }
    }
    if out.len() > 3 && out[0].distance(out[out.len() - 1]) <= 1e-9 * height {
        out.pop();
    }
    let next = |k: usize| out[(k + 1) % out.len()];
    let area: f64 = (0..out.len()).map(|k| 0.5 * out[k].perp_dot(next(k))).sum();
    let grow = (bead.section() / area).sqrt();
    out.iter().map(|p| *p * grow).collect()
}

/// `None`: there are too many to draw.
pub(super) fn mesh(beads: &[Bead]) -> Option<MeshData> {
    if beads.len() > MOST {
        return None;
    }
    let round = if beads.len() > FEW { COARSE } else { FINE };
    let mut out = MeshData::default();
    for b in beads {
        let [from, to] = b.ends;
        let way = (to - from).normalize_or(DVec3::X);
        let side = DVec3::Z.cross(way).normalize_or(DVec3::X);
        let up = way.cross(side);
        // The nozzle runs along its top.
        let middle = -up * 0.5 * b.size()[1];
        let ring = outline(b, round);
        let (n, first) = (ring.len() as u32, out.vertices.len() as u32);
        for end in [from, to] {
            let place = |p: &DVec2| end + middle + side * p.x + up * p.y;
            out.vertices.extend(ring.iter().map(place));
        }
        for k in 0..n {
            let next = (k + 1) % n;
            let [a, b, c, d] = [k, next, n + next, n + k].map(|i| first + i);
            out.triangles.extend([[a, b, c], [a, c, d]]);
        }
        for k in 1..n - 1 {
            let [a, b, c] = [0, k, k + 1].map(|i| first + i);
            out.triangles.push([a, c, b]);
            out.triangles.push([a + n, b + n, c + n]);
        }
    }
    Some(out)
}
