// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far one set of triangles is from another, told so that it holds for
//! every place on them and not only for those looked at.
//!
//! Design: `docs/design/mesh-in-any-case.md`.

use crate::{MeshError, MeshOptions};
use glam::DVec3;
use kangal_voxel::triangle_tree::{area_normal, Tree, Triangle};

/// The most places looked at; beyond, they lie farther apart.
const MOST: f64 = 4e6;
/// Triangles in a piece of work.
const PIECE: usize = 64;

/// How far triangles are from others.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Away {
    /// No place is farther than this.
    pub within: f64,
    /// The farthest place looked at, how far it is and its triangle.
    pub at: DVec3,
    pub most: f64,
    pub triangle: usize,
    /// The share of the area that is farther than the length asked about.
    pub beyond: f64,
}

/// The number of pieces a side of `t` is cut into for places no farther apart
/// than `step`.
fn cuts(t: &Triangle, step: f64) -> usize {
    let long = (0..3).map(|k| t[k].distance(t[(k + 1) % 3]));
    ((long.fold(0.0, kangal_field::larger) / step).ceil() as usize).max(1)
}

/// How far `these` are from `others`, looked at in steps of `step`; `limit` is the
/// length for [`Away::beyond`].
pub(super) fn away(
    these: &[Triangle],
    others: &Tree,
    step: f64,
    limit: f64,
    opts: &MeshOptions,
) -> Result<Away, MeshError> {
    // Doubled until the places are not too many.
    let mut step = step;
    let count = |step: f64| -> f64 {
        let of = |t: &Triangle| (cuts(t, step) as f64 + 1.5).powi(2) / 2.0;
        these.iter().map(of).sum()
    };
    while count(step) > MOST && count(2.0 * step) < count(step) {
        step *= 2.0;
    }
    let mut out = Away::default();
    let (mut beyond, mut whole) = (0.0, 0.0);
    for (part, own) in these.chunks(64 * PIECE).enumerate() {
        opts.check_stop()?;
        let found = kangal_geom::parallel::map(own.len().div_ceil(PIECE), |n| {
            let first = n * PIECE;
            let piece = &own[first..(first + PIECE).min(own.len())];
            let looked = piece.iter().map(|t| look(t, others, step, limit));
            looked.collect::<Vec<_>>()
        });
        for (i, (most, at, share)) in found.into_iter().flatten().enumerate() {
            let area = area_normal(&own[i]).length();
            beyond += share * area;
            whole += area;
            if most > out.most {
                (out.most, out.at) = (most, at);
                out.triangle = part * 64 * PIECE + i;
            }
        }
    }
    // No point of a triangle with sides up to `step` is farther from its
    // nearest corner than this.
    out.within = out.most + step / 3f64.sqrt();
    out.beyond = if whole > 0.0 { beyond / whole } else { 0.0 };
    Ok(out)
}

/// The farthest place on `t`, and the share of the places beyond `limit`.
fn look(t: &Triangle, others: &Tree, step: f64, limit: f64) -> (f64, DVec3, f64) {
    let n = cuts(t, step);
    let (mut best, mut beyond, mut all) = ((-1.0, t[0]), 0usize, 0usize);
    for i in 0..=n {
        for j in 0..=n - i {
            let (u, v) = (i as f64 / n as f64, j as f64 / n as f64);
            let p = t[0] + (t[1] - t[0]) * u + (t[2] - t[0]) * v;
            let d = others.distance(p, f64::INFINITY);
            if d > best.0 {
                best = (d, p);
            }
            beyond += usize::from(d > limit);
            all += 1;
        }
    }
    (best.0, best.1, beyond as f64 / all as f64)
}
