// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mesh out of bare points (docs/design/mesh-fit.md, *Bare points*): what way
//! the surface looks at each, what they go round, and triangles about a point's
//! distance wide on the smooth surface through them.

mod near;
mod net;
mod normals;
#[cfg(test)]
mod tests;

use crate::import::mesh::MeshData;
use glam::DVec3;
use near::Near;
use std::collections::BTreeMap;

/// Points that are kept at most; more are thinned.
const MOST: usize = 300_000;
/// The lattice in distances between points.
const CELL: f64 = 1.0;
/// Triangles farther from all points than this many distances between them are a
/// guess past the end of an open cloud.
const PAST: f64 = 1.6;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloudError {
    /// Fewer points than a surface needs, or all on one line or plane place.
    TooFew,
    Stopped,
    /// They go round nothing and form no skin.
    NoSurface,
}

/// Of every cube of `side` the point nearest to the middle of those in it: true
/// points, about evenly spread. Their numbers.
pub fn thinned(points: &[DVec3], side: f64) -> Vec<u32> {
    let mut boxes: BTreeMap<[i32; 3], Vec<u32>> = BTreeMap::new();
    for (k, p) in points.iter().enumerate() {
        let own = boxes.entry(near::of(*p, side).to_array()).or_default();
        own.push(k as u32);
    }
    let one = |own: &Vec<u32>| {
        let at = |k: &u32| points[*k as usize];
        let middle = own.iter().map(at).sum::<DVec3>() / own.len() as f64;
        let away = |k: &&u32| at(*k).distance_squared(middle);
        own.iter()
            .min_by(|a, b| away(a).total_cmp(&away(b)))
            .copied()
    };
    let mut out: Vec<u32> = boxes.values().filter_map(one).collect();
    out.sort_unstable();
    out
}

/// The mesh of the surface `points` lie on. `normals`: the side it looks to at
/// each, where the file knows.
pub fn mesh(points: &[DVec3], normals: Option<&[DVec3]>) -> Result<MeshData, CloudError> {
    // From its own corner: far from the origin the boxes would run out.
    let from = *points.first().ok_or(CloudError::TooFew)?;
    let mut own: Vec<DVec3> = points.iter().map(|p| *p - from).collect();
    let mut sides = normals
        .filter(|n| n.len() == points.len())
        .map(<[DVec3]>::to_vec);
    let bounds = own.iter().fold((DVec3::ZERO, DVec3::ZERO), |(lo, hi), p| {
        (lo.min(*p), hi.max(*p))
    });
    let size = bounds.0.distance(bounds.1);
    if own.len() < 50 || !size.is_normal() {
        return Err(CloudError::TooFew);
    }
    // Points in one place count once.
    let mut side = 1e-6 * size;
    loop {
        let kept = thinned(&own, side);
        let take = |v: &[DVec3]| kept.iter().map(|k| v[*k as usize]).collect::<Vec<_>>();
        if kept.len() < own.len() {
            own = take(&own);
            sides = sides.map(|s| take(&s));
        }
        if own.len() <= MOST {
            break;
        }
        // Even points on a surface would come down to the number allowed.
        side = (1.1 * side).max(0.3 * size / (MOST as f64).sqrt());
    }
    if own.len() < 50 {
        return Err(CloudError::TooFew);
    }
    let stopped = kangal_kernel::interrupt::stopped;
    let near = Near::new(&own, 2.0 * size / (own.len() as f64).sqrt());
    let around = normals::around(&own, &near, sides.as_deref());
    let mut areas = around.areas.clone();
    let half = areas.len() / 2;
    let step = areas.select_nth_unstable_by(half, f64::total_cmp).1.sqrt();
    if !step.is_normal() {
        return Err(CloudError::TooFew);
    }
    if stopped() {
        return Err(CloudError::Stopped);
    }
    let (corners, triangles) = net::net(&own, &around, &near, CELL * step);
    if stopped() {
        return Err(CloudError::Stopped);
    }
    let corners = net::settle(&corners, &own, &around, &near);
    let past = (PAST * step).powi(2);
    let is_near = |p: &DVec3| near.nearest(*p, 1)[0].0 <= past;
    let known: Vec<bool> = corners.iter().map(is_near).collect();
    let mut numbers: Vec<Option<u32>> = vec![None; corners.len()];
    let mut out = MeshData::default();
    for t in triangles {
        if t.iter().all(|i| known[*i as usize]) {
            out.triangles.push(t.map(|i| {
                *numbers[i as usize].get_or_insert_with(|| {
                    out.vertices.push(from + corners[i as usize]);
                    out.vertices.len() as u32 - 1
                })
            }));
        }
    }
    match out.triangles.is_empty() {
        true => Err(CloudError::NoSurface),
        false => Ok(out),
    }
}
