// SPDX-License-Identifier: AGPL-3.0-or-later
//! How large the ball of a fillet between two faces is along its way: the
//! same everywhere, going from one radius to another, or as large as it takes
//! to touch a face along given edges (docs/design/fillet-options.md §6).

use super::super::general::{foot_beyond, uses, GeneralError};
use super::super::LawKind;
use crate::brep::{EdgeId, Face, FaceId, Solid};
use crate::tol;
use glam::DVec3;

/// Chords an edge's length is measured with.
const CHORDS: usize = 64;
/// Two edges of a line go on smoothly when their directions agree this well
/// (cosine).
const SMOOTH: f64 = 1.0 - 1e-9;

/// The size of the ball that rolls between two faces.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum BallSize {
    /// The radius of the fillet all along.
    #[default]
    Even,
    /// From the radius of the fillet where the round begins to this one where
    /// it ends. It begins at the end from which the first face lies on the
    /// left, seen from outside.
    To(f64, LawKind),
    /// So large that its two contacts are this far apart, measured straight.
    Width(f64),
    /// So large that the ball touches one of the two faces along these edges
    /// of it, which follow each other smoothly.
    Hold(Vec<EdgeId>),
}

/// A radius that goes over from one value to another along the way.
pub(super) struct Law {
    pub radii: [f64; 2],
    pub kind: LawKind,
    /// Where on the way it begins and ends; the first radius everywhere
    /// until that is known.
    pub between: Option<[f64; 2]>,
}

impl Law {
    /// The radius at `s`. A linear law goes on past the ends.
    pub fn radius(&self, s: f64) -> f64 {
        let [from, to] = self.radii;
        let Some([a, b]) = self.between else {
            return from;
        };
        let x = (s - a) / (b - a);
        let share = match self.kind {
            LawKind::Linear => x,
            LawKind::Cubic => {
                let x = x.clamp(0.0, 1.0);
                x * x * x * (x * (6.0 * x - 15.0) + 10.0)
            }
        };
        from + (to - from) * share
    }
}

/// One edge of a held line, run in its direction or back.
struct Piece {
    edge: EdgeId,
    reversed: bool,
    /// The length of the line before it, and its own.
    from: f64,
    length: f64,
}

/// The edges of one face the ball touches it along.
pub(super) struct HeldLine {
    /// The side of the fillet their face is on.
    pub side: usize,
    pub edges: Vec<EdgeId>,
    pub closed: bool,
    pub length: f64,
    pieces: Vec<Piece>,
}

impl HeldLine {
    /// The line of `edges`, which lie on one of `faces`.
    pub fn new(
        solid: &Solid,
        faces: [FaceId; 2],
        edges: &[EdgeId],
    ) -> Result<HeldLine, GeneralError> {
        let on = |f: FaceId, e: EdgeId| {
            let mut around = solid.faces[f].loops.iter().flatten();
            around.any(|ce| ce.edge == e)
        };
        let side = (0..2)
            .find(|&side| !edges.is_empty() && edges.iter().all(|&e| on(faces[side], e)))
            .ok_or(GeneralError::Unsupported(
                "the edges to hold must all lie on the same one of the two faces",
            ))?;
        if edges.iter().any(|&e| on(faces[1 - side], e)) {
            return Err(GeneralError::Unsupported(
                "an edge to hold is the one the two faces share: the ball has no size there",
            ));
        }
        let (row, closed) = in_a_row(solid, edges).ok_or(GeneralError::Unsupported(
            "the edges to hold do not follow each other in one line",
        ))?;
        let mut line = HeldLine {
            side,
            edges: edges.to_vec(),
            closed,
            length: 0.0,
            pieces: Vec::new(),
        };
        for (edge, reversed) in row {
            let length = length_of(solid, edge);
            line.pieces.push(Piece {
                edge,
                reversed,
                from: line.length,
                length,
            });
            line.length += length;
        }
        if !line.is_smooth(solid) {
            return Err(GeneralError::Unsupported(
                "the edges to hold turn a corner (hold the edges up to it, or round it first)",
            ));
        }
        Ok(line)
    }

    /// The same line run the other way.
    pub fn turn_round(&mut self) {
        self.pieces.reverse();
        for p in &mut self.pieces {
            p.reversed = !p.reversed;
            p.from = self.length - p.from - p.length;
        }
    }

    /// The places where one edge goes on into the next.
    pub fn joints(&self) -> impl Iterator<Item = f64> + '_ {
        self.pieces.iter().skip(1).map(|p| p.from)
    }

    /// The point at `s`, straight on past the ends of an open line.
    pub fn at(&self, solid: &Solid, s: f64) -> DVec3 {
        let s = if self.closed {
            s.rem_euclid(self.length)
        } else {
            s
        };
        let i = self.pieces.partition_point(|p| p.from <= s).max(1) - 1;
        let p = &self.pieces[i];
        let within = (s - p.from).clamp(0.0, p.length);
        let (x, d) = p.at(solid, within / p.length);
        x + d * (s - p.from - within)
    }

    fn is_smooth(&self, solid: &Solid) -> bool {
        let n = self.pieces.len();
        let joints = if self.closed { n } else { n - 1 };
        (0..joints).all(|i| {
            let (_, a) = self.pieces[i].at(solid, 1.0);
            let (_, b) = self.pieces[(i + 1) % n].at(solid, 0.0);
            a.dot(b) >= SMOOTH
        })
    }

    /// The faces that go along the line, given where the ball touches the
    /// other face when it touches this one at `s`: the held face itself when
    /// it lies between the two, else the faces beyond its edges.
    pub fn going(&self, solid: &Solid, held: FaceId, s: f64, other: DVec3) -> Vec<FaceId> {
        let h = self.at(solid, s);
        let near = |p: &&Piece| {
            let edge = &solid.edges[p.edge];
            let t = edge.curve.project_in(h, edge.t0, edge.t1);
            edge.eval(t).distance(h)
        };
        let nearest = self
            .pieces
            .iter()
            .min_by(|a, b| near(a).total_cmp(&near(b)));
        let inward = nearest.map_or(DVec3::ZERO, |p| {
            let edge = &solid.edges[p.edge];
            let d = edge
                .curve
                .d1(edge.curve.project_in(h, edge.t0, edge.t1))
                .normalize_or_zero();
            let used = uses(solid, p.edge);
            let back = used.iter().any(|&(f, reversed)| f == held && reversed);
            foot_beyond(&solid.faces[held], h)
                .1
                .cross(if back { -d } else { d })
        });
        if inward.dot(other - h) > 0.0 {
            return vec![held];
        }
        let beyond = self.edges.iter().flat_map(|&e| solid.edge_faces(e));
        let mut out: Vec<FaceId> = beyond.filter(|&f| f != held).collect();
        out.sort_unstable();
        out.dedup();
        out
    }
}

impl Piece {
    /// The point and the direction at a share of its length.
    fn at(&self, solid: &Solid, share: f64) -> (DVec3, DVec3) {
        let edge = &solid.edges[self.edge];
        let x = if self.reversed { 1.0 - share } else { share };
        let t = edge.t0 + (edge.t1 - edge.t0) * x;
        let d = edge.curve.d1(t).normalize_or_zero();
        (edge.eval(t), if self.reversed { -d } else { d })
    }
}

fn length_of(solid: &Solid, e: EdgeId) -> f64 {
    let edge = &solid.edges[e];
    let at = |i: usize| edge.eval(edge.t0 + (edge.t1 - edge.t0) * i as f64 / CHORDS as f64);
    (0..CHORDS).map(|i| at(i).distance(at(i + 1))).sum()
}

/// `edges` one after the other, each with whether it is run back, and whether
/// the last goes on into the first.
fn in_a_row(solid: &Solid, edges: &[EdgeId]) -> Option<(Vec<(EdgeId, bool)>, bool)> {
    let mut left = edges.to_vec();
    left.sort_unstable();
    left.dedup();
    let ends = |e: EdgeId| [solid.edges[e].start, solid.edges[e].end];
    let first = left.pop()?;
    let mut row = vec![(first, false)];
    let [mut start, mut end] = ends(first);
    while start != end && !left.is_empty() {
        let next = left.iter().position(|&e| ends(e).contains(&end));
        if let Some(i) = next {
            let e = left.swap_remove(i);
            let [a, b] = ends(e);
            row.push((e, a != end));
            end = if a == end { b } else { a };
            continue;
        }
        let i = left.iter().position(|&e| ends(e).contains(&start))?;
        let e = left.swap_remove(i);
        let [a, b] = ends(e);
        row.insert(0, (e, b != start));
        start = if b == start { a } else { b };
    }
    left.is_empty().then_some((row, start == end))
}

/// The ball on side `sign` of `held` that touches it at `h` and touches the
/// face `other` too: its centre, its place on `other` and its radius.
pub(super) fn touching_at(
    held: &Face,
    other: &Face,
    h: DVec3,
    sign: f64,
) -> Option<(DVec3, DVec3, f64)> {
    let n = foot_beyond(held, h).1;
    let mut r = 0.0;
    for _ in 0..60 {
        let c = h + n * (sign * r);
        let (p, m) = foot_beyond(other, c);
        let off = (c - p).dot(m) - sign * r;
        if off.abs() <= 1e-13 * (1.0 + r + c.length()) {
            return (r > 10.0 * tol::LINEAR).then_some((c, p, r));
        }
        let slope = sign * (n.dot(m) - 1.0);
        if slope.abs() <= 1e-9 {
            return None;
        }
        r -= off / slope;
        if !(0.0..tol::MODEL_SIZE).contains(&r) {
            return None;
        }
    }
    None
}
