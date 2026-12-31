// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wire walked from end to end by length: its edges in order, the point
//! and tangent at a length, and the places that divide it.

use crate::brep::Solid;
use crate::tol;
use crate::wireframe::Piece;
use glam::DVec3;

/// One edge of a curve walked in order: its piece and whether it is run
/// from its end to its start.
#[derive(Clone, Debug)]
pub struct Run {
    pub piece: Piece,
    pub reversed: bool,
    pub length: f64,
}

impl Run {
    /// The unit tangent, the way it is walked, at its end or start.
    pub fn tangent(&self, at_end: bool) -> DVec3 {
        let (curve, [t0, t1]) = &self.piece;
        let t = if at_end != self.reversed { *t1 } else { *t0 };
        let d = curve.d1(t).normalize_or_zero();
        if self.reversed {
            -d
        } else {
            d
        }
    }

    /// Its end or start point, the way it is walked.
    pub fn point(&self, at_end: bool) -> DVec3 {
        let (curve, [t0, t1]) = &self.piece;
        curve.eval(if at_end != self.reversed { *t1 } else { *t0 })
    }
}

/// The edges of a wire in walking order: each connected chain from one of
/// its ends (or from its first edge when it is closed), the chains in the
/// order of their first edges.
pub fn walk(solid: &Solid) -> Vec<Run> {
    let n = solid.edges.len();
    let mut used = vec![false; n];
    let mut degree = vec![0usize; solid.vertices.len()];
    for e in &solid.edges {
        degree[e.start] += 1;
        if e.end != e.start {
            degree[e.end] += 1;
        }
    }
    let mut out = Vec::with_capacity(n);
    while let Some(first) = (0..n).find(|&i| !used[i]) {
        // Start the chain of `first` at an end of it, if it has one.
        let mut start = first;
        let mut at = solid.edges[first].start;
        {
            // Walk back to a vertex of degree one, or round to `first`.
            let mut seen = vec![false; n];
            let mut e = first;
            let mut v = solid.edges[first].start;
            seen[e] = true;
            while degree[v] == 2 {
                let Some(prev) = (0..n).find(|&i| {
                    !used[i] && !seen[i] && (solid.edges[i].start == v || solid.edges[i].end == v)
                }) else {
                    break;
                };
                seen[prev] = true;
                e = prev;
                v = if solid.edges[prev].end == v {
                    solid.edges[prev].start
                } else {
                    solid.edges[prev].end
                };
            }
            if degree[v] == 1 {
                start = e;
                at = v;
            }
        }
        let mut e = start;
        loop {
            used[e] = true;
            let edge = &solid.edges[e];
            let reversed = edge.start != at;
            out.push(Run {
                piece: (edge.curve.clone(), [edge.t0, edge.t1]),
                reversed,
                length: crate::wireframe::length(&edge.curve, edge.t0, edge.t1),
            });
            at = if reversed { edge.start } else { edge.end };
            match (0..n)
                .find(|&i| !used[i] && (solid.edges[i].start == at || solid.edges[i].end == at))
            {
                Some(next) => e = next,
                None => break,
            }
        }
    }
    out
}

/// The point and unit tangent at length `s` along `runs` (clamped).
pub fn at_length(runs: &[Run], s: f64) -> Option<(DVec3, DVec3)> {
    let mut rest = s.max(0.0);
    for (i, r) in runs.iter().enumerate() {
        if rest <= r.length || i + 1 == runs.len() {
            let (curve, [t0, t1]) = &r.piece;
            let local = rest.min(r.length);
            let along = if r.reversed { r.length - local } else { local };
            let t = crate::wireframe::at_length(curve, *t0, *t1, along);
            let d = curve.d1(t).try_normalize().unwrap_or(DVec3::ZERO);
            return Some((curve.eval(t), if r.reversed { -d } else { d }));
        }
        rest -= r.length;
    }
    None
}

/// Is the wire closed: one chain whose two ends meet?
pub fn is_closed(solid: &Solid) -> bool {
    let runs = walk(solid);
    let (Some(first), Some(last)) = (runs.first(), runs.last()) else {
        return false;
    };
    let connected = runs
        .windows(2)
        .all(|w| w[0].point(true).distance(w[1].point(false)) <= tol::LINEAR);
    connected && last.point(true).distance(first.point(false)) <= tol::LINEAR
}

/// Where to stand on a curve of length `total` so that it falls into
/// `parts` equal parts: a closed curve's last place is its first.
pub fn places_by_count(total: f64, closed: bool, parts: usize) -> Vec<f64> {
    let last = if closed { parts - 1 } else { parts };
    let at = |k| total * k as f64 / parts as f64;
    (0..=last).map(at).collect()
}

/// How many steps of `step` fit on a curve of length `total`.
pub fn steps_on(total: f64, step: f64) -> f64 {
    (total / step + 1e-9).floor()
}

/// The places every `step` along a curve of length `total`.
pub fn places_by_step(total: f64, closed: bool, step: f64) -> Vec<f64> {
    let n = steps_on(total, step) as usize;
    let mut at: Vec<f64> = (0..=n).map(|k| step * k as f64).collect();
    // On a closed curve the point at its full length is its start.
    if closed && at.len() > 1 && total - at[at.len() - 1] <= tol::LINEAR {
        at.pop();
    }
    at
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::curve::{Curve, Line};

    fn polyline(points: &[DVec3]) -> Solid {
        let piece = |w: &[DVec3]| {
            let line = Curve::Line(Line::through(w[0], w[1]));
            (line, [0.0, w[0].distance(w[1])])
        };
        let pieces: Vec<Piece> = points.windows(2).map(piece).collect();
        crate::body::wire(&pieces).unwrap()
    }

    #[test]
    fn a_wire_is_walked_by_length() {
        let (a, b, c) = (DVec3::ZERO, DVec3::X * 10.0, DVec3::new(10.0, 5.0, 0.0));
        let open = polyline(&[a, b, c]);
        assert!(!is_closed(&open));
        let runs = walk(&open);
        let (p, d) = at_length(&runs, 12.0).unwrap();
        assert!(p.distance(DVec3::new(10.0, 2.0, 0.0)) < 1e-9);
        assert!(d.distance(DVec3::Y) < 1e-9);
        assert!(is_closed(&polyline(&[a, b, c, a])));
    }

    #[test]
    fn a_closed_wire_does_not_repeat_its_start() {
        assert_eq!(places_by_count(12.0, false, 3), [0.0, 4.0, 8.0, 12.0]);
        assert_eq!(places_by_count(12.0, true, 3), [0.0, 4.0, 8.0]);
        assert_eq!(places_by_step(12.0, true, 4.0), [0.0, 4.0, 8.0]);
        assert_eq!(places_by_step(13.0, true, 4.0), [0.0, 4.0, 8.0, 12.0]);
    }
}
