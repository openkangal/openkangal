// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edges with a given number of divisions, evenly spaced along the curve or
//! biased toward its ends, and how many pieces a finished mesh has on an
//! edge.
//!
//! Design: `docs/design/mesh-sizing.md`.

use crate::{MeshError, NodeOn, VolumeMesh};
use glam::DVec3;
use kangal_geom::brep::{EdgeId, Solid};

/// How the lengths of the pieces change along a divided edge, in geometric
/// progression. The number is the longest piece over the shortest (`>= 1`).
/// Start and end are those of the B-rep edge.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub enum Bias {
    /// All pieces equally long.
    #[default]
    Even,
    /// Short pieces at the start.
    Start(f64),
    /// Short pieces at the end.
    End(f64),
    /// Short pieces at both ends.
    BothEnds(f64),
    /// Short pieces in the middle.
    Middle(f64),
}

/// A number of element edges along a B-rep edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EdgeDivisions {
    pub edge: EdgeId,
    pub count: usize,
    pub bias: Bias,
}

/// Largest distance of a piece's middle on the curve from its chord, over
/// the length of the chord: a little more than a third of a circle has.
const MAX_BULGE: f64 = 0.3;

/// Pieces a curve is measured with.
const MEASURE: usize = 1024;

/// The ends of the pieces as fractions of the length, from 0 to 1.
pub(crate) fn fractions(count: usize, bias: Bias) -> Vec<f64> {
    let last = count - 1;
    let to_end = |i: usize| i.min(last - i);
    let steps = last / 2;
    // Piece `i` is `ratio^(step / top)` times as long as the shortest one.
    let (ratio, top) = match bias {
        Bias::Even => (1.0, 0),
        Bias::Start(r) | Bias::End(r) => (r, last),
        Bias::BothEnds(r) | Bias::Middle(r) => (r, steps),
    };
    let step = |i: usize| match bias {
        Bias::Even => 0,
        Bias::Start(_) => i,
        Bias::End(_) => last - i,
        Bias::BothEnds(_) => to_end(i),
        Bias::Middle(_) => steps - to_end(i),
    };
    let mut sums = Vec::with_capacity(count + 1);
    let mut sum = 0.0;
    sums.push(sum);
    for i in 0..count {
        sum += ratio.powf(step(i) as f64 / top.max(1) as f64);
        sums.push(sum);
    }
    for s in &mut sums {
        *s /= sum;
    }
    sums
}

/// The division that holds for `edge`: of several the largest count, of
/// equal counts the last one given.
pub(crate) fn of_edge(all: &[EdgeDivisions], edge: EdgeId) -> Option<&EdgeDivisions> {
    all.iter()
        .filter(|d| d.edge == edge)
        .max_by_key(|d| d.count)
}

/// The points of a divided edge with their curve parameters, both ends
/// included.
pub(crate) fn points(solid: &Solid, d: &EdgeDivisions) -> Result<Vec<(DVec3, f64)>, MeshError> {
    let bad = |what: &str| Err(MeshError::BadInput(format!("edge {}: {what}", d.edge)));
    let Some(e) = solid.edges.get(d.edge) else {
        return bad("the solid has no such edge to divide");
    };
    if d.count == 0 {
        return bad("the number of divisions must be at least 1");
    }
    if let Bias::Start(r) | Bias::End(r) | Bias::BothEnds(r) | Bias::Middle(r) = d.bias {
        if !(r >= 1.0 && r.is_finite()) {
            return bad("the bias, longest piece over shortest, must be at least 1");
        }
    }
    let (start, end) = (solid.vertices[e.start], solid.vertices[e.end]);
    let param = |i: usize| e.t0 + (e.t1 - e.t0) * i as f64 / MEASURE as f64;
    let mut length = vec![0.0; MEASURE + 1];
    let mut prev = start;
    for i in 1..=MEASURE {
        let p = if i == MEASURE { end } else { e.eval(param(i)) };
        length[i] = length[i - 1] + p.distance(prev);
        prev = p;
    }
    let total = length[MEASURE];
    if !(total > 0.0 && total.is_finite()) {
        return bad("the edge has no length to divide");
    }
    let mut out = vec![(start, e.t0)];
    let cuts = fractions(d.count, d.bias);
    for f in &cuts[1..d.count] {
        let target = f * total;
        let j = length.partition_point(|&l| l < target).clamp(1, MEASURE);
        let l = length[j] - length[j - 1];
        let part = if l > 0.0 {
            (target - length[j - 1]) / l
        } else {
            0.5
        };
        let t = param(j - 1) + part * (param(j) - param(j - 1));
        out.push((e.eval(t), t));
    }
    out.push((end, e.t1));
    for w in out.windows(2) {
        let chord = w[0].0.distance(w[1].0);
        let middle = e.eval(0.5 * (w[0].1 + w[1].1));
        if middle.distance((w[0].0 + w[1].0) * 0.5) > MAX_BULGE * chord {
            return bad("too few divisions to follow the curve");
        }
    }
    Ok(out)
}

impl VolumeMesh {
    /// Number of element edges along each of the given B-rep edges. For an
    /// edge with divisions it is the number asked for, or more where the
    /// boundary could only be meshed after splitting a piece.
    pub fn pieces_on_edges(&self, edges: &[EdgeId]) -> Vec<usize> {
        let mut corner = vec![false; self.mesh.nodes.len()];
        for b in &self.mesh.blocks {
            for element in b.conn.chunks(b.ty.node_count()) {
                for &n in &element[..b.ty.corner_count()] {
                    corner[n as usize] = true;
                }
            }
        }
        // Nodes between the ends, plus one.
        let mut pieces = vec![1; edges.len()];
        for (on, corner) in self.node_on.iter().zip(corner) {
            let NodeOn::Edge(on) = on else {
                continue;
            };
            for (n, e) in pieces.iter_mut().zip(edges) {
                if corner && e == on {
                    *n += 1;
                }
            }
        }
        pieces
    }
}

#[cfg(test)]
#[path = "divisions_tests.rs"]
mod tests;
