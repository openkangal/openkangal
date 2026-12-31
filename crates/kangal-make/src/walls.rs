// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls and gaps: how far it is from a face straight through the material,
//! or through the air, to the face opposite.

use crate::part::Part;
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::parallel;
use std::collections::BTreeMap;

/// Faces lie opposite each other when their normals differ from it by less
/// than this (cosine): the sides of a wedge are no wall.
const OPPOSITE: f64 = -0.8;

/// Two faces with something between them.
#[derive(Clone, Debug)]
pub struct Between {
    /// The one with the smaller number first.
    pub faces: [FaceId; 2],
    /// The least distance met.
    pub least: f64,
    /// Where, on one of them, and its normal.
    pub at: DVec3,
    pub n: DVec3,
    /// The area of the spots nearer than the limit asked for.
    pub near: f64,
}

/// What lies opposite each spot: the distance and the face.
pub type Opposite = Vec<Option<(f64, FaceId)>>;

/// Opposite through the material.
pub fn through(part: &Part) -> Opposite {
    across(part, -1.0)
}

/// Opposite through the air.
pub fn over(part: &Part) -> Opposite {
    across(part, 1.0)
}

fn across(part: &Part, side: f64) -> Opposite {
    parallel::map(part.spots.len(), |i| {
        let s = &part.spots[i];
        let dir = s.n * side;
        let (far, face) = part.hit(s.p + dir * part.off(), dir)?;
        let there = part.normal(face, s.p + dir * far);
        (there.dot(s.n) < OPPOSITE).then_some((far, face))
    })
}

/// The pairs of faces nearer than `limit` to each other.
pub fn nearer(part: &Part, opposite: &Opposite, limit: f64) -> Vec<Between> {
    let mut found: BTreeMap<[FaceId; 2], Between> = BTreeMap::new();
    for (s, there) in part.spots.iter().zip(opposite) {
        let Some((far, other)) = *there else {
            continue;
        };
        if far >= limit * (1.0 - 1e-6) {
            continue;
        }
        let faces = [s.face.min(other), s.face.max(other)];
        let own = found.entry(faces).or_insert(Between {
            faces,
            least: f64::INFINITY,
            at: s.p,
            n: s.n,
            near: 0.0,
        });
        own.near += s.area;
        if far < own.least {
            (own.least, own.at, own.n) = (far, s.p, s.n);
        }
    }
    found.into_values().collect()
}

/// The value a share of the area lies below: 0.5 for the usual wall.
pub fn at_share(part: &Part, values: &[Option<f64>], share: f64) -> Option<f64> {
    let known = part.spots.iter().zip(values);
    let mut all: Vec<(f64, f64)> = known.filter_map(|(s, v)| Some(((*v)?, s.area))).collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    let whole: f64 = all.iter().map(|a| a.1).sum();
    let mut sum = 0.0;
    all.iter()
        .find(|a| {
            sum += a.1;
            sum >= share * whole
        })
        .map(|a| a.0)
}

/// The largest ball inside the part that touches each spot from within: its
/// diameter. Two points of a skin at the distance `q` from each other bound
/// the ball at one of them, whose radius is `q² / (2 q·inward)`.
pub fn balls(part: &Part) -> Vec<f64> {
    let least = 1e-3;
    // On the surfaces themselves: a triangle lies as deep under a round face
    // as its neighbours bend away from it.
    let exact: Vec<DVec3> = part
        .spots
        .iter()
        .map(|s| {
            let surface = &part.solid.faces[s.face].surface;
            surface.eval(surface.project(s.p))
        })
        .collect();
    parallel::map(exact.len(), |i| {
        let (p, n) = (exact[i], part.spots[i].n);
        let radius = |q: &DVec3| {
            let q = *q - p;
            let deep = -q.dot(n);
            // A neighbour on the same face bounds nothing.
            match deep > least * q.length() {
                true => q.length_squared() / (2.0 * deep),
                false => f64::INFINITY,
            }
        };
        2.0 * exact.iter().map(radius).fold(0.5 * part.size(), f64::min)
    })
}
