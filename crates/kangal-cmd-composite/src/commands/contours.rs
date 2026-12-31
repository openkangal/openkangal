// SPDX-License-Identifier: AGPL-3.0-or-later
//! The contours of the plies in space, for a light projector over the tool:
//! each on the face the ply is laid on, which is the top of those below it.

use crate::layup::{BookRow, Laid};
use glam::DVec3;

/// How far the line between two points may lie off the contour, mm.
const CLOSE: f64 = 0.2;

/// The points of a side that are needed, both ends among them.
fn needed(points: &[DVec3], out: &mut Vec<DVec3>) {
    let (first, last) = (points[0], points[points.len() - 1]);
    let along = last - first;
    let off = |p: &DVec3| {
        let t = (*p - first).dot(along) / along.length_squared().max(f64::MIN_POSITIVE);
        p.distance(first + along * t.clamp(0.0, 1.0))
    };
    let inner = points.iter().enumerate().take(points.len() - 1).skip(1);
    let far = inner.max_by(|a, b| off(a.1).total_cmp(&off(b.1)));
    match far.filter(|(_, p)| off(p) > CLOSE) {
        Some((n, _)) => {
            needed(&points[..=n], out);
            needed(&points[n..], out);
        }
        None => out.push(first),
    }
}

/// `ply;contour;x;y;z;nx;ny;nz` in mm, in the order the plies are laid.
pub fn csv(laid: &Laid, rows: &[BookRow]) -> String {
    let mut out = String::from("ply;contour;x;y;z;nx;ny;nz\n");
    for row in rows {
        let Some(area) = laid.pieces[row.ply].get(row.piece) else {
            continue;
        };
        let name = row.name.replace([';', '\n'], " ");
        for (n, ring) in area.loops.iter().enumerate() {
            let mut points = Vec::new();
            for side in &ring.sides {
                needed(&side.points, &mut points);
            }
            // Closed: the first point again at the end.
            points.extend(points.first().copied());
            for p in points {
                let spot = laid.skin.at(p, None);
                let at = spot.point + spot.normal * laid.below(row.ply, &spot);
                let [x, y, z] = at.to_array();
                let [a, b, c] = spot.normal.to_array();
                out += &format!(
                    "{name};{};{x:.3};{y:.3};{z:.3};{a:.6};{b:.6};{c:.6}\n",
                    n + 1
                );
            }
        }
    }
    out
}
