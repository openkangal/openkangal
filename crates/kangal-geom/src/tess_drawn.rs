// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh a body is drawn with (docs/design/view-display.md §7, "Smooth by
//! itself"): as [`crate::tess_within`] makes it, with a bound on how coarse
//! it may get where triangles have to be saved.
//!
//! Decision: rounds stay as round as asked, and free-form faces give way. A
//! ring needs two triangles a step, so nothing is saved there, and it is
//! where a corner is seen first. Coarse rings are worse than not smooth: a
//! ring of eight corners reaches into the part it lies in, and a section
//! shows its material where there is none.

use crate::brep::{Edge, Solid};
use crate::curve::Curve;
use crate::tess_within::{off_chord, once, Sags, Within, TRIES};
use crate::tol;
use crate::trim::is_cut_short;
use glam::DVec3;

/// Free-form faces stand no farther off than this share of the size of the
/// body, however many triangles that takes.
const LOOSEST: f64 = 1.0 / 1000.0;
/// Rounds, in distances asked for: a body with thousands of holes.
const LOOSEST_ROUND: f64 = 3.0;

/// The mesh of `solid` to draw it with: within `asked` (mm) of its shape, or
/// farther off where that takes more than about `most` triangles. `sag` says
/// how far its free-form faces stand off.
pub fn tessellate_drawn(solid: &Solid, asked: f64, most: usize) -> Within {
    let asked = asked.max(tol::LINEAR);
    let loosest = (LOOSEST * size(solid)).max(asked);
    let mut sags = Sags {
        round: asked,
        free: asked,
    };
    let make = |sags: Sags| once(solid, sags, Some(thinned));
    let mut mesh = make(sags);
    let mut kept = sags;
    for _ in 0..TRIES {
        let count = mesh.tris.len();
        // A face that was cut short is not within the distance.
        let cut_short = is_cut_short(&mesh);
        if count <= most && !cut_short {
            break;
        }
        let next = if sags.free < loosest {
            let times = 2.0 * count as f64 / most.max(1) as f64;
            let times = if cut_short { times.max(2.0) } else { times };
            Sags {
                free: (sags.free * times).min(loosest),
                ..sags
            }
        } else if sags.round == asked {
            Sags {
                round: LOOSEST_ROUND * asked,
                free: kept.free.max(LOOSEST_ROUND * asked),
            }
        } else {
            break;
        };
        let coarser = make(next);
        // Coarser for nothing is not taken: what is left are corners.
        if cut_short || 10 * coarser.tris.len() < 9 * count {
            (mesh, kept) = (coarser, next);
        }
        sags = next;
    }
    Within {
        mesh,
        sag: kept.free.max(kept.round),
    }
}

/// The length of the box of the edges.
fn size(solid: &Solid) -> f64 {
    let none = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    let points = solid
        .edges
        .iter()
        .flat_map(|e| [0.0, 0.25, 0.5, 0.75].map(|part| e.eval(e.t0 + (e.t1 - e.t0) * part)));
    let (lo, hi) = points.fold(none, |(lo, hi), p| (lo.min(p), hi.max(p)));
    let size = (hi - lo).length();
    if size.is_finite() {
        size
    } else {
        0.0
    }
}

/// What the samples of a fitted edge may stand off at most, as a share of
/// its reach: a narrow edge keeps its form at any distance asked for.
const REACH: f64 = 1.0 / 200.0;
/// The cosine of the most a piece of it may turn (30 degrees).
const TURN: f64 = 0.866;

/// The samples of a fitted edge without those the distance `sag` does not
/// need; every other edge as it is.
///
/// Decision: such an edge is sampled at every one of its knots, a hundred
/// for the foot of a blade. That is a floor under the triangles of a bladed
/// wheel which no distance gets below, and the distance ran away over it.
fn thinned(edge: &Edge, points: Vec<DVec3>, sag: f64) -> Vec<DVec3> {
    if !matches!(edge.curve, Curve::Bspline(_) | Curve::Intersection(_)) {
        return points;
    }
    thin(points, sag)
}

fn thin(points: Vec<DVec3>, sag: f64) -> Vec<DVec3> {
    let reach = |p: &DVec3| p.distance(points[0]);
    let off = (0.25 * sag).min(REACH * points.iter().map(reach).fold(0.0, f64::max));
    if points.len() < 4 || !(off > tol::LINEAR) {
        return points;
    }
    let last = points.len() - 1;
    let mut out = vec![points[0]];
    let mut from = 0;
    while from < last {
        let mut to = from + 1;
        while to < last && one_piece(&points[from..=to + 1], off) {
            to += 1;
        }
        out.push(points[to]);
        from = to;
    }
    out
}

/// Whether one straight piece may stand for `points`.
fn one_piece(points: &[DVec3], off: f64) -> bool {
    let n = points.len();
    let (a, b) = (points[0], points[n - 1]);
    let (first, last) = (points[1] - a, b - points[n - 2]);
    first.dot(last) >= TURN * first.length() * last.length()
        && points[1..n - 1].iter().all(|&p| off_chord(p, a, b) <= off)
}

#[cfg(test)]
#[path = "tess_drawn_tests.rs"]
mod tests;
