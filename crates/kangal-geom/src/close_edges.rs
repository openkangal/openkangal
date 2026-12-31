// SPDX-License-Identifier: AGPL-3.0-or-later
//! Samples of edges of a face that run close to each other
//! (docs/design/kernel.md §5, "Edges that lie close").
//!
//! The rim of a tube on the rim of one a hair wider, the end disc of a pipe
//! that touches the rim it stands on from inside, the crescent between the
//! rims of two bodies a little aside: the edges are closer to each other than
//! the chords their samples make of them. Sampled each by itself, their
//! polygons cross and the face seems broken. Where that is so, each edge gets
//! samples beside those of the other: the chords then bulge alike and stand
//! apart as the curves do.

use crate::brep::{Edge, Solid};
use crate::bvh::Bvh;
use crate::curve::Curve;
use crate::kept::Kept;
use crate::recent::Digest;
use crate::tol;
use glam::DVec3;

/// The polygons tell the edges apart when a sample is beside a chord as it is
/// beside the curve, at no less than this share of the distance.
const WELL_APART: f64 = 0.25;
/// Samples of one edge are at least this far apart.
const SPACING: f64 = 100.0 * tol::LINEAR;

/// The samples of the edges of `solid` (one list for each) with points added
/// where edges of a face lie close.
pub(crate) fn part_in_faces(solid: &Solid, samples: &mut [Vec<DVec3>]) {
    for face in &solid.faces {
        let mut ids: Vec<usize> = face.loops.iter().flatten().map(|ce| ce.edge).collect();
        ids.sort_unstable();
        ids.dedup();
        part(&ids, &solid.edges, samples);
    }
}

/// The edges of faces that were found to lie apart, by their curves and
/// samples: the same faces come back with every operation on a part.
static APART: Kept<()> = Kept::new(1 << 17);

/// [`part_in_faces`] for the edges `ids` of one face; `samples` by edge.
fn part(ids: &[usize], edges: &[Edge], samples: &mut [Vec<DVec3>]) {
    let mut key = Digest::new();
    for &e in ids {
        key.edge(&edges[e]);
        key.points(&samples[e]);
    }
    let key = key.key();
    if APART.get(key).is_some() {
        return;
    }
    let mut own: Vec<Vec<DVec3>> = (ids.iter())
        .map(|&e| std::mem::take(&mut samples[e]))
        .collect();
    let of_face: Vec<&Edge> = ids.iter().map(|&e| &edges[e]).collect();
    let added = part_close_edges(&of_face, &mut own);
    if added.iter().all(Vec::is_empty) {
        APART.put(key, (), 1);
    }
    for (&e, points) in ids.iter().zip(own) {
        samples[e] = points;
    }
}

/// Adds points to the samples of the edges of one face (`samples[k]` those of
/// `edges[k]`, each edge once) where their polygons do not tell them apart.
/// The places of the new points in each list, in rising order.
pub(crate) fn part_close_edges(edges: &[&Edge], samples: &mut [Vec<DVec3>]) -> Vec<Vec<usize>> {
    let bent = |e: &Edge| !matches!(e.curve, Curve::Line(_));
    if edges.len() < 2 || !edges.iter().any(|e| bent(e)) {
        return vec![Vec::new(); samples.len()];
    }
    let boxes: Vec<(DVec3, DVec3)> = samples.iter().map(|s| hull(s)).collect();
    let tree = Bvh::new(&boxes);
    let mut added: Vec<Vec<Beside>> = Vec::with_capacity(edges.len());
    for (f, edge) in edges.iter().enumerate() {
        let mut new = Vec::new();
        if bent(edge) {
            let sags = sagittas(edge, &samples[f]);
            let most = DVec3::splat(sags.iter().copied().fold(0.0, f64::max));
            let near = tree.overlapping(boxes[f].0 - 2.0 * most, boxes[f].1 + 2.0 * most);
            let others: Vec<usize> = near.into_iter().filter(|&e| e != f).collect();
            if !others.is_empty() {
                let chords = Chords::new(edge, &samples[f], sags);
                for e in others {
                    chords.beside(&samples[e], &mut new);
                }
            }
        }
        added.push(new);
    }
    (samples.iter_mut().zip(added))
        .map(|(points, new)| insert(points, new))
        .collect()
}

fn hull(points: &[DVec3]) -> (DVec3, DVec3) {
    let none = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    (points.iter()).fold(none, |(lo, hi), &p| (lo.min(p), hi.max(p)))
}

/// At most how far an edge stands off each chord of its samples: twice what
/// an arc turning as much as the chords do would.
fn sagittas(edge: &Edge, points: &[DVec3]) -> Vec<f64> {
    if points.len() == 2 {
        let middle = edge.eval(0.5 * (edge.t0 + edge.t1));
        return vec![2.0 * middle.distance(0.5 * (points[0] + points[1]))];
    }
    let turns: Vec<f64> = (points.windows(3))
        .map(|w| {
            let turn = (w[1] - w[0]).angle_between(w[2] - w[1]);
            // Two samples at one place.
            if turn.is_finite() {
                turn
            } else {
                0.0
            }
        })
        .collect();
    let turn = |joint: usize| turns.get(joint).copied().unwrap_or(0.0);
    (points.windows(2).enumerate())
        .map(|(k, w)| {
            let before = k.checked_sub(1).map_or(0.0, turn);
            0.25 * w[0].distance(w[1]) * before.max(turn(k))
        })
        .collect()
}

/// A new sample beside a chord, `along` (0 to 1) it.
struct Beside {
    chord: usize,
    along: f64,
    at: DVec3,
}

/// The chords of a bent edge.
struct Chords<'a> {
    edge: &'a Edge,
    points: &'a [DVec3],
    sags: Vec<f64>,
    /// The boxes of the chords with all that is near enough to matter, and
    /// the box of them all.
    tree: Bvh,
    hull: (DVec3, DVec3),
}

impl<'a> Chords<'a> {
    fn new(edge: &'a Edge, points: &'a [DVec3], sags: Vec<f64>) -> Chords<'a> {
        let boxes: Vec<(DVec3, DVec3)> = (points.windows(2).zip(&sags))
            .map(|(w, &sag)| {
                let m = DVec3::splat(2.0 * sag);
                (w[0].min(w[1]) - m, w[0].max(w[1]) + m)
            })
            .collect();
        Chords {
            edge,
            points,
            sags,
            tree: Bvh::new(&boxes),
            hull: (boxes.iter()).fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |h, b| {
                (h.0.min(b.0), h.1.max(b.1))
            }),
        }
    }

    /// The points of the edge nearest to those samples of another that a
    /// chord does not tell from it.
    fn beside(&self, others: &[DVec3], out: &mut Vec<Beside>) {
        let (lo, hi) = self.hull;
        for &p in others {
            // Long edges side by side (the grooves of a grip) share their
            // boxes but hardly a chord's.
            if p.cmplt(lo).any() || p.cmpgt(hi).any() {
                continue;
            }
            for chord in self.tree.overlapping(p, p) {
                out.extend(self.beside_chord(chord, p));
            }
        }
    }

    fn beside_chord(&self, chord: usize, p: DVec3) -> Option<Beside> {
        let (a, b) = (self.points[chord], self.points[chord + 1]);
        let ab = b - a;
        let square = ab.length_squared();
        let reach = 2.0 * self.sags[chord];
        if square <= SPACING * SPACING {
            return None;
        }
        let on = a + ab * ((p - a).dot(ab) / square).clamp(0.0, 1.0);
        if p.distance_squared(on) > reach * reach {
            return None;
        }
        let e = self.edge;
        let at = e.curve.eval(e.curve.project_in(p, e.t0, e.t1));
        let along = (at - a).dot(ab) / square;
        let (off, seen) = (p - at, p - on);
        let told = off.length() > tol::LINEAR && off.dot(seen) >= WELL_APART * off.length_squared();
        let ends = [self.points[0], self.points[self.points.len() - 1]];
        let inside = along > 0.0 && along < 1.0 && !ends.iter().any(|&v| e.lost_at(v, at));
        (!told && inside && at.distance(a).min(at.distance(b)) > SPACING).then_some(Beside {
            chord,
            along,
            at,
        })
    }
}

/// Puts the new points between `points`; their places there.
fn insert(points: &mut Vec<DVec3>, mut new: Vec<Beside>) -> Vec<usize> {
    let mut places = Vec::new();
    if new.is_empty() {
        return places;
    }
    new.sort_by(|a, b| (a.chord.cmp(&b.chord)).then(a.along.total_cmp(&b.along)));
    let mut out = Vec::with_capacity(points.len() + new.len());
    let mut new = new.into_iter().peekable();
    for (k, &p) in points.iter().enumerate() {
        out.push(p);
        while let Some(beside) = new.next_if(|b| b.chord == k) {
            if out[out.len() - 1].distance(beside.at) > SPACING {
                places.push(out.len());
                out.push(beside.at);
            }
        }
    }
    *points = out;
    places
}
