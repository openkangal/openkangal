// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of a face that a bolt presses on: what of it lies in a cylinder.
//! Design: `docs/design/mesh-connections.md`, "Links and bolts".

use super::surface::{face_shape, triangle_rule, Facet, Patch};
use super::vec3::{add_scaled, cross, dot, norm, sub, V3};
use std::collections::BTreeMap;

/// A cylinder about the line through `point` along the unit vector `axis`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    pub point: V3,
    pub axis: V3,
    pub radius: f64,
    /// How far it reaches from `point` to either side.
    pub reach: f64,
}

/// A facet across the border is cut into this many times four pieces, over
/// and over; a piece counts when its middle lies inside.
const CUTS: u32 = 5;

impl Zone {
    fn has(&self, p: V3) -> bool {
        let arm = sub(p, self.point);
        dot(arm, self.axis).abs() <= self.reach && norm(cross(arm, self.axis)) <= self.radius
    }

    /// The nodal forces of a unit traction on the part of `patch` inside, and
    /// the area of that part.
    pub(super) fn shares(&self, patch: &Patch) -> (BTreeMap<usize, f64>, f64) {
        let (mut shares, mut area) = (BTreeMap::new(), 0.0);
        for facet in &patch.facets {
            let whole = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
            let nodes = patch.faces[facet.face].nodes();
            self.pieces(facet, whole, CUTS, &mut |corners, part| {
                area += part * facet.area;
                for (b, w) in triangle_rule() {
                    let at = inside(&corners, b);
                    let shape = face_shape(nodes.len(), patch.local_at(facet, at).0);
                    for (n, s) in nodes.iter().zip(shape) {
                        *shares.entry(*n).or_insert(0.0) += w * part * facet.area * s;
                    }
                }
            });
        }
        (shares, area)
    }

    /// The size of the elements on the part of `patch` inside: the leg of a
    /// triangle of half a square, averaged by area. Zero for no part.
    pub(super) fn element_size(&self, patch: &Patch) -> f64 {
        let (mut sum, mut area) = (0.0, 0.0);
        for facet in &patch.facets {
            let whole = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
            let size = patch.faces[facet.face].size();
            self.pieces(facet, whole, CUTS, &mut |_, part| {
                area += part * facet.area;
                sum += part * facet.area * size;
            });
        }
        if area > 0.0 {
            sum / area
        } else {
            0.0
        }
    }

    /// Gives `take` the pieces of the triangle `corners` of `facet` that lie
    /// inside, each with its part of the facet.
    fn pieces(
        &self,
        facet: &Facet,
        corners: [V3; 3],
        cuts: u32,
        take: &mut impl FnMut([V3; 3], f64),
    ) {
        let middle = facet.at(inside(&corners, [1.0 / 3.0; 3]));
        let ends = corners.map(|c| facet.at(c));
        let size = ends
            .map(|e| norm(sub(e, middle)))
            .into_iter()
            .fold(0.0, f64::max);
        // Far outside; and convex, so inside when its corners are.
        let wider = Zone {
            radius: self.radius + size,
            reach: self.reach + size,
            ..*self
        };
        if !wider.has(middle) {
            return;
        }
        if cuts == 0 || ends.iter().all(|e| self.has(*e)) {
            if self.has(middle) {
                let [a, b, c] = corners;
                // Barycentric coordinates: the whole facet has the area 1.
                take(corners, dot(a, cross(b, c)).abs());
            }
            return;
        }
        let [a, b, c] = corners;
        let half = |p: V3, q: V3| add_scaled(p, 0.5, sub(q, p));
        let (ab, bc, ca) = (half(a, b), half(b, c), half(c, a));
        for piece in [[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]] {
            self.pieces(facet, piece, cuts - 1, take);
        }
    }
}

/// The point with the barycentric coordinates `b` in the triangle `corners`.
fn inside(corners: &[V3; 3], b: V3) -> V3 {
    (corners.iter().zip(b)).fold([0.0; 3], |sum, (c, b)| add_scaled(sum, b, *c))
}
