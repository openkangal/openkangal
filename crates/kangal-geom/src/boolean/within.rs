// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces of two solids that are one within the tolerance wherever they lie on
//! each other (docs/design/booleans.md §17).
//!
//! Two tubes of one radius put end to end lean by a ten-thousandth: their
//! walls are different surfaces, and where the one runs into the other for a
//! thousandth of a millimetre they are apart by less than the tolerance. The
//! curve they cross along there means nothing. Such a strip is one surface,
//! and what bounds it are the edges of both faces.
//!
//! An area two faces share is bounded by edges of theirs, and edges of an
//! area within the tolerance lie in the other surface. So it is enough to
//! look from these edges into the face, as far as both faces reach.

use super::chart::{FaceChart, Where};
use super::crossings::Lying;
use super::imprint::{overlap, Input};
use crate::brep::{CoEdge, Edge, Face, FaceId};
use crate::intersect::{signed_distance, Aabb, Coincidence};
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;

/// Places looked from along an edge.
const LOOKS: usize = 24;
/// Greatest sine between two surfaces that may be one within the tolerance: at
/// larger angles a strip in which they are is hardly wider than the tolerance.
const SAME_WAY: f64 = 0.25;
/// An edge that is not in the other surface but this near it, over the other
/// face, bounds something the strip does not tell of.
const BESIDE: f64 = 1e3 * tol::LINEAR;

/// One of the two faces.
struct Side<'a> {
    face: &'a Face,
    chart: &'a FaceChart,
}

/// How two faces (one of each input) lie on each other when they are within
/// the tolerance wherever both are; `None` when they are not. Faces that share
/// an edge and no area are one when their surfaces are all over `region`: no
/// curve can be found between these. `lying`: the edges found in faces of the
/// other solid.
pub(super) fn one_within_tolerance(
    inputs: [&Input; 2],
    faces: [FaceId; 2],
    region: &Aabb,
    lying: &Lying,
) -> Option<Coincidence> {
    let side = |x: usize| Side {
        face: &inputs[x].solid.faces[faces[x]],
        chart: &inputs[x].charts[faces[x]],
    };
    let sides = [side(0), side(1)];
    if sides
        .iter()
        .all(|s| matches!(s.face.surface, Surface::Plane(_)))
    {
        return None;
    }
    let is_lying = |x: usize, ce: &CoEdge| lying.contains(&(x, ce.edge, faces[1 - x]));
    let edges = |x: usize| sides[x].face.loops.iter().flatten();
    if ![0, 1].iter().any(|&x| edges(x).any(|ce| is_lying(x, ce))) {
        return None;
    }
    let mut found = None;
    // The places along shared edges, with the way across.
    let mut seen: Vec<(usize, DVec3, DVec3, Coincidence)> = Vec::new();
    for x in 0..2 {
        let (own, other) = (&sides[x], &sides[1 - x]);
        for ce in edges(x) {
            let edge = &inputs[x].solid.edges[ce.edge];
            let far = || {
                let own = &inputs[x].edge_boxes[ce.edge];
                overlap(own, &inputs[1 - x].boxes[faces[1 - x]]).is_none()
            };
            if edge.seam || far() {
                continue;
            }
            let lies = is_lying(x, ce);
            for k in 0..LOOKS {
                let share = (k as f64 + 0.5) / LOOKS as f64;
                let t = edge.t0 + (edge.t1 - edge.t0) * share;
                let p = edge.eval(t);
                let foot = other.face.surface.closest(p).1;
                if other.chart.contains(foot) == Where::Out {
                    continue;
                }
                if !lies {
                    if p.distance(foot) <= BESIDE {
                        return None;
                    }
                    continue;
                }
                let kind = own.kind(other, p)?;
                let into = own.inward(edge, ce, t);
                seen.push((x, p, into, kind));
                if own.shares(other, p, into)? {
                    if found.is_some_and(|f| f != kind) {
                        return None;
                    }
                    found = Some(kind);
                }
            }
        }
    }
    if found.is_some() {
        return found;
    }
    let &(.., kind) = seen.first()?;
    let one = |&(x, p, into, k): &(usize, DVec3, DVec3, Coincidence)| {
        let (own, other) = (&sides[x].face.surface, &sides[1 - x].face.surface);
        k == kind
            && [into, -into]
                .iter()
                .all(|&way| within_over(own, other, p, way, region))
    };
    seen.iter().all(one).then_some(kind)
}

/// Whether `own` stays within the tolerance of `other` from `p` the way `way`
/// as far as the region goes.
fn within_over(own: &Surface, other: &Surface, p: DVec3, way: DVec3, region: &Aabb) -> bool {
    let mut step = 2.0 * tol::LINEAR;
    while step < tol::MODEL_SIZE {
        let q = own.closest(p + way * step).1;
        if !region.contains(q, 0.0) || q.distance(p) < 0.5 * step {
            return true;
        }
        if signed_distance(other, q).abs() > tol::LINEAR {
            return false;
        }
        step *= 2.0;
    }
    true
}

impl Side<'_> {
    fn normal(&self, p: DVec3) -> DVec3 {
        self.face.surface.normal(self.face.surface.project(p))
    }

    /// The way from a point of an edge into the face.
    fn inward(&self, edge: &Edge, ce: &CoEdge, t: f64) -> DVec3 {
        let along = edge.curve.d1(t).normalize_or_zero();
        let along = if ce.reversed != self.face.reversed {
            -along
        } else {
            along
        };
        self.normal(edge.eval(t)).cross(along).normalize_or_zero()
    }

    fn kind(&self, other: &Side, p: DVec3) -> Option<Coincidence> {
        let (n, m) = (self.normal(p), other.normal(p));
        (n.cross(m).length() <= SAME_WAY).then(|| match n.dot(m) > 0.0 {
            true => Coincidence::Same,
            false => Coincidence::Opposite,
        })
    }

    /// Whether both faces go on from `p` of an edge the way `into` this one;
    /// `None` when they part by more than the tolerance before one of them
    /// ends.
    fn shares(&self, other: &Side, p: DVec3, into: DVec3) -> Option<bool> {
        // The gap at a distance from the edge, while both faces are there.
        let gap = |s: f64| {
            let q = self.face.surface.closest(p + into * s).1;
            let both = q.distance(p) > 0.5 * s
                && self.chart.contains(q) == Where::In
                && other.chart.contains(other.face.surface.closest(q).1) == Where::In;
            both.then(|| signed_distance(&other.face.surface, q).abs())
        };
        let mut reached = 0.0;
        let mut step = 2.0 * tol::LINEAR;
        while step < tol::MODEL_SIZE {
            match gap(step) {
                Some(gap) if gap > tol::LINEAR => return None,
                Some(_) => reached = step,
                None => break,
            }
            step *= 2.0;
        }
        if reached == 0.0 {
            return Some(false);
        }
        // Up to where the first of them ends.
        let mut past = step;
        for _ in 0..12 {
            let middle = 0.5 * (reached + past);
            match gap(middle) {
                Some(gap) if gap > tol::LINEAR => return None,
                Some(_) => reached = middle,
                None => past = middle,
            }
        }
        Some(true)
    }
}
