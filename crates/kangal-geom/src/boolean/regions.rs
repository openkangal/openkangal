// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether two solids are surely apart, told from their skins
//! (docs/design/booleans.md §9).
//!
//! The boxes of two long bent solids (helical grooves side by side) meet
//! although the solids are far from each other. A [`Region`] covers the
//! skin of a solid with many small boxes, each holding the surface over one
//! triangle or a short piece of an edge. When no box of one meets a box of
//! the other, the skins are apart, and the solids are too unless one lies
//! inside the other, which one point of each lump tells. Every doubt says
//! "they may meet": the answer is used to do several operations at once, and
//! that must not change the result.

use super::apart::{margin, margin_from};
use super::classify;
use super::imprint::Input;
use super::Operand;
use crate::brep::{Edge, Solid};
use crate::bvh::Bvh;
use crate::curve::Curve;
use crate::parallel::{map_if, worth_threads};
use crate::surface::Surface;
use crate::tess::face_triangles;
use crate::uv::edge_samples;
use glam::DVec3;
use std::sync::OnceLock;

type Box3 = (DVec3, DVec3);

/// Triangles and edge pieces longer than this part of the solid's size are
/// cut into shorter ones: the box of a long slanted one is mostly empty.
const SHORT: f64 = 1.0 / 64.0;

/// Segments of a circle or an edge the skin is covered with.
const SEGMENTS: usize = 32;

/// The skin of a solid, covered with boxes.
pub struct Region<'a> {
    solid: &'a Solid,
    boxes: Vec<Box3>,
    tree: Bvh,
    whole: Box3,
    /// The solid prepared for rays, made when a point is asked for.
    input: OnceLock<Option<Input<'a>>>,
}

/// Boxes holding the pieces of `edge`: each piece's ends and three points
/// between them, grown by twice what those stand off the chord.
fn over_edge(edge: &Edge, short: f64, out: &mut Vec<Box3>) {
    let line = matches!(edge.curve, Curve::Line(_));
    let n = match &edge.curve {
        Curve::Line(_) => {
            let length = edge.eval(edge.t0).distance(edge.eval(edge.t1));
            ((length / short).ceil() as usize).clamp(1, 2 * SEGMENTS)
        }
        Curve::Circle(_) | Curve::Ellipse(_) => SEGMENTS,
        Curve::Spline(_) | Curve::Bspline(_) | Curve::Intersection(_) => 2 * SEGMENTS,
    };
    let at = |x: f64| edge.eval(edge.t0 + (edge.t1 - edge.t0) * x / n as f64);
    let mut a = at(0.0);
    for k in 0..n {
        let b = at((k + 1) as f64);
        let mut sag = 0.0_f64;
        if !line {
            for w in [0.25, 0.5, 0.75] {
                sag = sag.max(at(k as f64 + w).distance(a.lerp(b, w)));
            }
        }
        let m = DVec3::splat(2.0 * sag);
        out.push((a.min(b) - m, a.max(b) + m));
        a = b;
    }
}

/// The boxes of the pieces of triangle `t`, halved across its longest side
/// until none is longer than `short`, each grown by `m`.
fn over_pieces(t: [DVec3; 3], short: f64, m: DVec3, out: &mut Vec<Box3>) {
    let long = |i: usize| t[i].distance_squared(t[(i + 1) % 3]);
    let i = (0..3)
        .max_by(|&a, &b| long(a).total_cmp(&long(b)))
        .unwrap_or(0);
    let (a, b, c) = (t[i], t[(i + 1) % 3], t[(i + 2) % 3]);
    if long(i) <= short * short {
        out.push((a.min(b).min(c) - m, a.max(b).max(c) + m));
        return;
    }
    let mid = a.midpoint(b);
    over_pieces([a, mid, c], short, m, out);
    over_pieces([mid, b, c], short, m, out);
}

impl<'a> Region<'a> {
    /// `None` when a face cannot be covered (it has no triangles).
    pub fn new(solid: &'a Solid) -> Option<Region<'a>> {
        let samples = edge_samples(solid, SEGMENTS);
        let faces = face_triangles(solid, &samples, SEGMENTS);
        let (lo, hi) = samples
            .iter()
            .flatten()
            .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
                (lo.min(*p), hi.max(*p))
            });
        let short = SHORT * (hi - lo).length();
        if !(short.is_finite() && short > 0.0) {
            return None;
        }
        let over_face = |f: usize| -> Option<Vec<Box3>> {
            crate::interrupt::stop_here();
            let face = &solid.faces[f];
            let tris = faces[f].as_ref().ok().filter(|t| !t.is_empty())?;
            let mut last = None;
            let mut boxes = Vec::new();
            for t in tris.iter() {
                let m = match &face.surface {
                    Surface::Bspline(b) => margin_from(b, t, &mut last),
                    s => margin(s, t),
                };
                over_pieces(*t, short, DVec3::splat(m), &mut boxes);
            }
            Some(boxes)
        };
        let mut boxes = Vec::new();
        for of_face in map_if(worth_threads(solid), faces.len(), over_face) {
            boxes.append(&mut of_face?);
        }
        for edge in &solid.edges {
            over_edge(edge, short, &mut boxes);
        }
        let whole = boxes
            .iter()
            .copied()
            .reduce(|a, b| (a.0.min(b.0), a.1.max(b.1)))?;
        if !(whole.0.is_finite() && whole.1.is_finite()) {
            return None;
        }
        // Solids that touch, or come within the kernel's tolerances of each
        // other, have boxes that meet.
        let m = DVec3::splat(1e-6 * (whole.1 - whole.0).length() + 1e-3);
        for b in &mut boxes {
            *b = (b.0 - m, b.1 + m);
        }
        Some(Region {
            solid,
            tree: Bvh::new(&boxes),
            boxes,
            whole: (whole.0 - m, whole.1 + m),
            input: OnceLock::new(),
        })
    }

    /// A box that holds the solid.
    pub fn bounds(&self) -> (DVec3, DVec3) {
        self.whole
    }

    /// Whether this solid and `other` surely have no point in common and
    /// come nowhere near each other. False: they may.
    pub fn apart(&self, other: &Region<'a>) -> bool {
        if !meet(&self.whole, &other.whole) {
            return true;
        }
        let (few, many) = if self.boxes.len() <= other.boxes.len() {
            (self, other)
        } else {
            (other, self)
        };
        let clear = few
            .boxes
            .iter()
            .filter(|b| meet(b, &many.whole))
            .all(|b| many.tree.overlapping(b.0, b.1).is_empty());
        clear && !self.holds_a_lump_of(other) && !other.holds_a_lump_of(self)
    }

    /// Whether a lump of `other` may lie inside this solid (their skins
    /// being apart, one point of the lump tells).
    fn holds_a_lump_of(&self, other: &Region<'a>) -> bool {
        other.solid.lumps.iter().any(|l| {
            let mut corners = l
                .shells
                .iter()
                .filter_map(|&s| other.solid.shells.get(s))
                .flat_map(|s| &s.faces)
                .flat_map(|&f| other.solid.faces[f].loops.iter().flatten())
                .map(|ce| other.solid.vertices[other.solid.edges[ce.edge].start]);
            // Without a point nothing is known.
            let Some(first) = corners.next() else {
                return true;
            };
            // One point outside the box, and the lump is not inside: rays
            // are asked only for what lies in it whole.
            !corners.any(|p| !meet(&(p, p), &self.whole)) && self.may_hold(first)
        })
    }

    fn may_hold(&self, p: DVec3) -> bool {
        if !meet(&(p, p), &self.whole) {
            return false;
        }
        let input = self
            .input
            .get_or_init(|| Input::new(Operand::A, self.solid).ok());
        let Some(input) = input else { return true };
        let charts: Vec<_> = input.charts.iter().map(|c| &**c).collect();
        classify::point_in(&charts, &input.boxes, &input.bbox, p) != Some(false)
    }
}

fn meet(a: &Box3, b: &Box3) -> bool {
    a.0.cmple(b.1).all() && b.0.cmple(a.1).all()
}
