// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves that cross each other, as the pieces between their crossings
//! (docs/design/cutting-tools.md, "Curves trimmed by their pieces"), and the
//! outline of all of them together.
//!
//! The outline comes from the plane arrangement of the pieces: at every node
//! the pieces that leave it are sorted by their angle, and a loop goes on over
//! the one just before the way it came by, so that what it encloses stays on
//! its left. The loop round the outside is the one that turns the other way.

use crate::brep::Solid;
use crate::intersect::curve_curve_in;
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// Crossings nearer to each other than this are one node (mm).
const NODE: f64 = 1e-3;
/// Points a piece is read at for the area of a loop.
const SAMPLES: usize = 32;

/// Why curves have no pieces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CrossingError {
    /// These two run on top of each other for a while.
    Overlap { first: usize, second: usize },
    /// Their crossings cannot be found.
    Unread { first: usize, second: usize },
}

impl std::fmt::Display for CrossingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            CrossingError::Overlap { first, second } => {
                write!(f, "curves {} and {} overlap", first + 1, second + 1)
            }
            CrossingError::Unread { first, second } => write!(
                f,
                "the crossings of curves {} and {} are not found",
                first + 1,
                second + 1
            ),
        }
    }
}

impl std::error::Error for CrossingError {}

/// A piece of a curve between two crossings, or between a crossing and an end.
#[derive(Clone, Debug, PartialEq)]
pub struct CrossPiece {
    /// The curve it is of.
    pub curve: usize,
    /// The edges of the wire it runs over, in order, each with its range.
    pub runs: Vec<(usize, [f64; 2])>,
    /// Where it starts and ends (indices into [`Crossing::nodes`]).
    pub nodes: [usize; 2],
    /// The curve that crosses there; `None` at an end of its own curve.
    pub cut_by: [Option<usize>; 2],
    /// Which of the pieces of this curve between the same two.
    pub nth: usize,
}

/// The pieces of several curves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Crossing {
    pub pieces: Vec<CrossPiece>,
    pub nodes: Vec<DVec3>,
}

/// A place along a wire: the index of the edge and the share of it.
type Along = f64;

fn at(wire: &Solid, s: Along) -> DVec3 {
    let e = (s.floor() as usize).min(wire.edges.len() - 1);
    let edge = &wire.edges[e];
    edge.eval(edge.t0 + (edge.t1 - edge.t0) * (s - e as f64))
}

/// The pieces of `wires` between their crossings. Every wire's edges follow
/// each other.
pub fn crossing(wires: &[&Solid]) -> Result<Crossing, CrossingError> {
    let mut cuts: Vec<Vec<(Along, usize)>> = vec![Vec::new(); wires.len()];
    for (i, a) in wires.iter().enumerate() {
        for (j, b) in wires.iter().enumerate().skip(i + 1) {
            for (ea, x) in a.edges.iter().enumerate() {
                for (eb, y) in b.edges.iter().enumerate() {
                    let met = curve_curve_in(&x.curve, [x.t0, x.t1], &y.curve, [y.t0, y.t1])
                        .map_err(|_| CrossingError::Unread {
                            first: i,
                            second: j,
                        })?;
                    if met.overlaps.iter().any(|o| o.a[1] - o.a[0] > tol::PARAM) {
                        return Err(CrossingError::Overlap {
                            first: i,
                            second: j,
                        });
                    }
                    for h in &met.hits {
                        let share =
                            |t: f64, [t0, t1]: [f64; 2]| ((t - t0) / (t1 - t0)).clamp(0.0, 1.0);
                        cuts[i].push((ea as f64 + share(h.ta, [x.t0, x.t1]), j));
                        cuts[j].push((eb as f64 + share(h.tb, [y.t0, y.t1]), i));
                    }
                }
            }
        }
    }
    let mut out = Crossing::default();
    for (curve, (wire, mut own)) in wires.iter().zip(cuts).enumerate() {
        if wire.edges.is_empty() {
            continue;
        }
        let whole = wire.edges.len() as f64;
        let closed = at(wire, 0.0).distance(at(wire, whole)) <= tol::LINEAR;
        // A crossing at the seam of a closed curve is one place.
        if closed {
            for cut in &mut own {
                if at(wire, cut.0).distance(at(wire, 0.0)) <= NODE {
                    cut.0 = 0.0;
                }
            }
        }
        own.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        let mut places: Vec<(Along, Option<usize>)> = Vec::new();
        for (s, by) in own {
            let same = places.last().is_some_and(|&(before, _)| {
                let here = at(wire, s);
                here.distance(at(wire, before)) <= NODE
                    && here.distance(at(wire, 0.5 * (s + before))) <= NODE
            });
            if !same {
                places.push((s, Some(by)));
            }
        }
        let mut spans: Vec<[(Along, Option<usize>); 2]> = Vec::new();
        if closed && !places.is_empty() {
            for (k, &from) in places.iter().enumerate() {
                let to = match places.get(k + 1) {
                    Some(&next) => next,
                    None => (places[0].0 + whole, places[0].1),
                };
                spans.push([from, to]);
            }
        } else {
            // The ends of an open curve, crossed there or not.
            let near = |s: Along, end: Along| at(wire, s).distance(at(wire, end)) <= NODE;
            if !places.first().is_some_and(|p| near(p.0, 0.0)) {
                places.insert(0, (0.0, None));
            }
            if places.len() < 2 || !places.last().is_some_and(|p| near(p.0, whole)) {
                places.push((whole, None));
            }
            spans.extend(places.windows(2).map(|w| [w[0], w[1]]));
        }
        let first = out.pieces.len();
        for [from, to] in spans {
            let runs = runs(wire, from.0, to.0);
            if runs.is_empty() {
                continue;
            }
            let cut_by = [from.1, to.1];
            let nth = (out.pieces[first..].iter())
                .filter(|p| p.cut_by == cut_by)
                .count();
            let ends = [at(wire, from.0), at(wire, wrapped(to.0, whole))];
            let nodes = ends.map(|p| node(&mut out.nodes, p));
            out.pieces.push(CrossPiece {
                curve,
                runs,
                nodes,
                cut_by,
                nth,
            });
        }
    }
    Ok(out)
}

fn wrapped(s: Along, whole: f64) -> Along {
    if s > whole {
        s - whole
    } else {
        s
    }
}

fn node(nodes: &mut Vec<DVec3>, p: DVec3) -> usize {
    match nodes.iter().position(|q| q.distance(p) <= NODE) {
        Some(k) => k,
        None => {
            nodes.push(p);
            nodes.len() - 1
        }
    }
}

/// The edges between two places, `to` past the end on a closed wire.
fn runs(wire: &Solid, from: Along, to: Along) -> Vec<(usize, [f64; 2])> {
    let n = wire.edges.len();
    // Round the seam of a whole circle the piece stays one edge.
    if n == 1 && to > 1.0 {
        let edge = &wire.edges[0];
        let range = [from, to].map(|s| edge.t0 + (edge.t1 - edge.t0) * s);
        if edge.curve.period().is_some() {
            return vec![(0, range)];
        }
    }
    let mut out = Vec::new();
    let mut k = from.floor() as usize;
    while (k as f64) < to {
        let edge = &wire.edges[k % n];
        let share = |s: f64| (s - k as f64).clamp(0.0, 1.0);
        let range = [share(from), share(to)].map(|x| edge.t0 + (edge.t1 - edge.t0) * x);
        if range[1] - range[0] > tol::PARAM {
            out.push((k % n, range));
        }
        k += 1;
    }
    out
}

/// A piece run from one of its ends.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Half {
    piece: usize,
    back: bool,
}

impl Crossing {
    /// A point in the middle of piece `k`, to show and to click it.
    pub fn middle(&self, wires: &[&Solid], k: usize) -> DVec3 {
        let piece = &self.pieces[k];
        let (e, [a, b]) = piece.runs[piece.runs.len() / 2];
        let share = if piece.runs.len() % 2 == 0 { 0.0 } else { 0.5 };
        wires[piece.curve].edges[e].curve.eval(a + (b - a) * share)
    }

    /// The piece that passes nearest to `p`, and how near.
    pub fn nearest(&self, wires: &[&Solid], p: DVec3) -> Option<(usize, f64)> {
        let off = |piece: &CrossPiece| {
            let runs = piece.runs.iter().map(|&(e, [a, b])| {
                let curve = &wires[piece.curve].edges[e].curve;
                curve.eval(curve.project_in(p, a, b)).distance(p)
            });
            runs.fold(f64::INFINITY, f64::min)
        };
        (self.pieces.iter().map(off).enumerate()).min_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The pieces of the line round all the curves, seen along `normal`: ends
    /// that hang over are no part of it. `None` when they enclose nothing.
    pub fn outline(&self, wires: &[&Solid], normal: DVec3) -> Option<Vec<usize>> {
        let n = normal.try_normalize()?;
        let x = n.any_orthonormal_vector();
        let y = n.cross(x);
        let flat = |p: DVec3| DVec2::new(p.dot(x), p.dot(y));
        // Pieces that hang by one end enclose nothing.
        let mut used = vec![true; self.pieces.len()];
        loop {
            let mut ends = vec![0usize; self.nodes.len()];
            for (p, _) in self.pieces.iter().zip(&used).filter(|x| *x.1) {
                ends[p.nodes[0]] += 1;
                ends[p.nodes[1]] += 1;
            }
            let mut changed = false;
            for (p, used) in self.pieces.iter().zip(&mut used).filter(|x| *x.1) {
                if ends[p.nodes[0]] < 2 || ends[p.nodes[1]] < 2 {
                    (*used, changed) = (false, true);
                }
            }
            if !changed {
                break;
            }
        }
        let halves: Vec<Half> = (0..self.pieces.len())
            .filter(|&k| used[k])
            .flat_map(|piece| [false, true].map(|back| Half { piece, back }))
            .collect();
        // How a half leaves its node: its angle, then the side it bends to.
        let leaves = |h: Half| {
            let piece = &self.pieces[h.piece];
            let runs = &piece.runs;
            let ((e, range), sign) = if h.back {
                (runs[runs.len() - 1], -1.0)
            } else {
                (runs[0], 1.0)
            };
            let curve = &wires[piece.curve].edges[e].curve;
            let t = if h.back { range[1] } else { range[0] };
            let d = flat(curve.d1(t)) * sign;
            let bend = d.perp_dot(flat(curve.d2(t))) / d.length().powi(3).max(1e-30);
            let angle = d.y.atan2(d.x);
            // Along -x the angle is one half turn, never the other.
            let turned = angle <= 1e-6 - std::f64::consts::PI;
            (if turned { angle + TAU } else { angle }, bend)
        };
        let node_of = |h: Half| self.pieces[h.piece].nodes[usize::from(h.back)];
        let mut around: Vec<Vec<(f64, f64, Half)>> = vec![Vec::new(); self.nodes.len()];
        for &h in &halves {
            let (angle, bend) = leaves(h);
            around[node_of(h)].push((angle, bend, h));
        }
        for list in &mut around {
            list.sort_by(|a, b| {
                if (a.0 - b.0).abs() <= 1e-6 {
                    a.1.total_cmp(&b.1)
                } else {
                    a.0.total_cmp(&b.0)
                }
            });
        }
        let twin = |h: Half| Half {
            piece: h.piece,
            back: !h.back,
        };
        let next = |h: Half| {
            let list = &around[node_of(twin(h))];
            let k = list.iter().position(|x| x.2 == twin(h))?;
            Some(list[(k + list.len() - 1) % list.len()].2)
        };
        let points = |h: Half| {
            let piece = &self.pieces[h.piece];
            let mut out: Vec<DVec2> = (piece.runs.iter())
                .flat_map(|&(e, [a, b])| {
                    let curve = &wires[piece.curve].edges[e].curve;
                    (0..=SAMPLES).map(move |k| curve.eval(a + (b - a) * k as f64 / SAMPLES as f64))
                })
                .map(flat)
                .collect();
            if h.back {
                out.reverse();
            }
            out
        };
        let mut seen = vec![[false; 2]; self.pieces.len()];
        let mut best: Option<(f64, Vec<usize>)> = None;
        for &start in &halves {
            if seen[start.piece][usize::from(start.back)] {
                continue;
            }
            let (mut h, mut twice, mut line) = (start, 0.0, Vec::new());
            let mut way = Vec::new();
            loop {
                seen[h.piece][usize::from(h.back)] = true;
                line.push(h.piece);
                way.extend(points(h));
                h = next(h)?;
                if h == start || line.len() > halves.len() {
                    break;
                }
            }
            for k in 0..way.len() {
                twice += way[k].perp_dot(way[(k + 1) % way.len()]);
            }
            if best.as_ref().is_none_or(|b| twice < b.0) {
                best = Some((twice, line));
            }
        }
        let (twice, line) = best?;
        if twice >= 0.0 {
            return None;
        }
        // A piece passed both ways joins two parts and is no border.
        let count = |k: usize| line.iter().filter(|&&x| x == k).count();
        let mut out: Vec<usize> = line.iter().copied().filter(|&k| count(k) == 1).collect();
        out.sort_unstable();
        Some(out)
    }
}
