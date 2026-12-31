// SPDX-License-Identifier: AGPL-3.0-or-later
//! Planes, cylinders, spheres and cones fitted to a region of a mesh
//! (docs/design/mesh-fit.md).
//!
//! The region comes from one triangle or a few: a shape is fitted to what lies
//! around them, the region becomes all that hangs together and lies on that
//! shape, the shape is fitted to that, and so on until nothing is added. A
//! region so ends where its face ends, also at a round without an edge.
//!
//! [`smooth_region`] takes a region of no known shape, for a free-form patch, and
//! [`way`] the shortest way over the mesh.

mod shape;
mod skin;
mod smooth;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_free;
mod way;

use glam::DVec3;
use shape::{through, Sample};
pub use shape::{Kind, Shape};
pub use skin::Skin;
pub use smooth::{region_points, smooth_region, Reach};
use std::collections::HashSet;
pub use way::{mean_edge, way};

/// What still belongs to the region.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tolerance {
    /// Between the mesh and the shape, radians.
    pub angle: f64,
    /// The distance of a point from the shape, mm.
    pub distance: f64,
}

/// The [`Tolerance::distance`] that takes in the noise of `skin`, not more.
pub fn usual_distance(skin: &Skin) -> f64 {
    (5.0 * skin.noise).max(2e-4 * skin.size)
}

/// How far the points of the region lie off the shape, by the area they stand
/// for, mm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Deviation {
    pub mean: f64,
    pub largest: f64,
}

#[derive(Clone, Debug)]
pub struct Fit {
    pub shape: Shape,
    /// The triangles of the region, sorted.
    pub region: Vec<u32>,
    pub area: f64,
    pub deviation: Deviation,
    /// The middle of the region on the shape.
    pub middle: DVec3,
    /// From where to where the region goes along the axis of a round shape,
    /// from its origin.
    pub along: [f64; 2],
    /// The mesh is the wall of a hole, not of a pin or ball.
    pub hollow: bool,
}

/// Triangles in the first patches; the one whose shape reaches farthest wins.
const PATCHES: [usize; 5] = [40, 160, 640, 2_560, 10_240];
const ROUNDS: usize = 40;
/// A simpler shape is taken when it covers so much of what another one does.
const SIMPLER: f64 = 0.85;
/// A cone opened less than this (radians) is a cylinder.
const LEAST_CONE: f64 = 0.01;

/// The shape of `kind` through the region around the triangles `seeds`, or
/// `None` when the mesh has none there. `kind` left open takes the simplest
/// one that covers the region.
pub fn fit(skin: &Skin, seeds: &[u32], kind: Option<Kind>, tolerance: Tolerance) -> Option<Fit> {
    let seeds: Vec<u32> = (seeds.iter().copied())
        .filter(|s| (*s as usize) < skin.triangles())
        .collect();
    if seeds.is_empty() {
        return None;
    }
    if let Some(kind) = kind {
        return one(skin, &seeds, kind, tolerance);
    }
    let all: Vec<Fit> = (Kind::ALL.into_iter())
        .filter_map(|k| one(skin, &seeds, k, tolerance))
        .collect();
    let most = all.iter().map(|f| f.area).fold(0.0, f64::max);
    all.into_iter().find(|f| f.area >= SIMPLER * most)
}

fn one(skin: &Skin, seeds: &[u32], kind: Kind, tolerance: Tolerance) -> Option<Fit> {
    let mut best: Option<(Shape, Vec<u32>, f64)> = None;
    let mut size = 0;
    for most in PATCHES {
        let patch = patch(skin, seeds, most, kind, tolerance.angle);
        if patch.len() == size {
            break; // Nothing more around the seeds.
        }
        size = patch.len();
        let Some((shape, region)) = settle(skin, seeds, kind, patch, tolerance) else {
            continue;
        };
        let area = area(skin, &region);
        if best.as_ref().is_none_or(|b| area > b.2) {
            best = Some((shape, region, area));
        }
    }
    let (shape, region, area) = best?;
    if let (Kind::Cone, Shape::Round { half, .. }) = (kind, shape) {
        if half < LEAST_CONE {
            return None;
        }
    }
    Some(finished(skin, shape, region, area))
}

fn area(skin: &Skin, region: &[u32]) -> f64 {
    region.iter().map(|t| skin.areas[*t as usize]).sum()
}

/// About `most` triangles around the seeds, over no sharp edge; for a plane
/// only those that look its way.
fn patch(skin: &Skin, seeds: &[u32], most: usize, kind: Kind, angle: f64) -> Vec<u32> {
    let same = angle.cos();
    let mut seen: HashSet<u32> = seeds.iter().copied().collect();
    let mut out: Vec<(u32, u32)> = seeds.iter().map(|s| (*s, *s)).collect();
    let mut k = 0;
    while k < out.len() && out.len() < most {
        let (t, seed) = out[k];
        k += 1;
        let from = if kind == Kind::Plane { seed } else { t };
        for other in skin.around(t) {
            let c = skin.normals[from as usize].dot(skin.normals[other as usize]);
            if c >= same && seen.insert(other) {
                out.push((other, seed));
            }
        }
    }
    out.into_iter().map(|o| o.0).collect()
}

/// Fits and grows in turn until the region stays.
fn settle(
    skin: &Skin,
    seeds: &[u32],
    kind: Kind,
    patch: Vec<u32>,
    tolerance: Tolerance,
) -> Option<(Shape, Vec<u32>)> {
    let mut shape = through(kind, &samples(skin, &patch), None)?;
    let mut region: Vec<u32> = Vec::new();
    for _ in 0..ROUNDS {
        let next = grow(skin, seeds, &shape, tolerance);
        if next.is_empty() {
            return None;
        }
        let stays = next == region;
        shape = through(kind, &samples(skin, &next), Some(shape))?;
        region = next;
        if stays {
            break;
        }
    }
    Some((shape, region))
}

/// What hangs together with the seeds and lies on `shape`.
fn grow(skin: &Skin, seeds: &[u32], shape: &Shape, tolerance: Tolerance) -> Vec<u32> {
    // The mesh looks away from a pin and a ball, and into a hole.
    let looks = |t: u32| skin.normals[t as usize].dot(shape.normal(skin.middles[t as usize]));
    let side = seeds.iter().map(|s| looks(*s)).sum::<f64>().signum();
    let same = tolerance.angle.cos();
    let on = |t: u32| {
        side * looks(t) >= same
            && (skin.corners(t).iter()).all(|p| shape.distance(*p).abs() <= tolerance.distance)
    };
    let mut seen: HashSet<u32> = seeds.iter().copied().collect();
    // A seed itself may be the one triangle that lies badly.
    let mut out: Vec<u32> = seeds.to_vec();
    let mut k = 0;
    while k < out.len() {
        for other in skin.around(out[k]) {
            if !seen.contains(&other) && on(other) {
                seen.insert(other);
                out.push(other);
            }
        }
        k += 1;
    }
    out.retain(|t| on(*t));
    out.sort_unstable();
    out.dedup();
    out
}

/// The corners of the triangles, each with a third of its area.
fn samples(skin: &Skin, region: &[u32]) -> Vec<Sample> {
    let mut out = Vec::with_capacity(3 * region.len());
    for t in region {
        let (normal, weight) = (skin.normals[*t as usize], skin.areas[*t as usize] / 3.0);
        out.extend(skin.corners(*t).map(|at| Sample { at, normal, weight }));
    }
    out
}

fn finished(skin: &Skin, shape: Shape, region: Vec<u32>, area: f64) -> Fit {
    let samples = samples(skin, &region);
    let mut deviation = Deviation::default();
    let mut middle = DVec3::ZERO;
    let mut out = 0.0;
    let mut along = [f64::INFINITY, f64::NEG_INFINITY];
    for s in &samples {
        let d = shape.distance(s.at).abs();
        deviation.mean += s.weight * d / area;
        deviation.largest = deviation.largest.max(d);
        middle += s.weight / area * s.at;
        out += s.weight * s.normal.dot(shape.normal(s.at));
        if let Shape::Round { origin, axis, .. } = shape {
            let h = (s.at - origin).dot(axis);
            along = [along[0].min(h), along[1].max(h)];
        }
    }
    let middle = match shape {
        Shape::Plane { .. } => middle - shape.distance(middle) * shape.normal(middle),
        Shape::Round { origin, axis, .. } => origin + 0.5 * (along[0] + along[1]) * axis,
        Shape::Sphere { center, .. } => center,
    };
    if !matches!(shape, Shape::Round { .. }) {
        along = [0.0; 2];
    }
    Fit {
        shape,
        region,
        area,
        deviation,
        middle,
        along,
        hollow: out < 0.0,
    }
}
