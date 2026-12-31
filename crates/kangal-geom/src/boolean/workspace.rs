// SPDX-License-Identifier: AGPL-3.0-or-later
//! The vertices and edges both solids of an imprint share
//! (docs/design/booleans.md §3).

use super::EdgeOrigin;
use crate::brep::{CoEdge, Edge};
use crate::curve::Curve;
use crate::intersect::{signed_distance, Aabb};
use crate::surface::Surface;
use crate::tol;
use glam::DVec3;
use std::collections::HashMap;

const CELL: f64 = 1e-3;

/// Two edges with the same ends whose curves come within this of each
/// other (at the middle of the new one) are one edge. A tool entering a
/// face by less than this leaves a sliver whose sides are taken as one edge:
/// it is refused as touching (booleans.md §15).
pub(crate) const SLIVER: f64 = 10.0 * tol::LINEAR;

/// Shared vertices and edges of both solids and the intersection.
#[derive(Default)]
pub(crate) struct Workspace {
    pub verts: Vec<DVec3>,
    grid: HashMap<(i64, i64, i64), Vec<usize>>,
    pub edges: Vec<Edge>,
    pub origins: Vec<EdgeOrigin>,
    lookup: HashMap<(usize, usize), Vec<usize>>,
    /// The first two exact edges with the same ends taken as one although
    /// their curves are more than `LINEAR` apart: the sides of a sliver
    /// thinner than the merge distance (booleans.md §15).
    pub sliver: Option<[EdgeOrigin; 2]>,
    /// The first two edges, one of them marched, taken as one like that. As a
    /// rule they are one; if the faces do not close, they were not.
    pub loose: Option<[EdgeOrigin; 2]>,
}

fn cell(p: DVec3) -> (i64, i64, i64) {
    let c = (p / CELL).floor();
    (c.x as i64, c.y as i64, c.z as i64)
}

impl Workspace {
    /// The vertex at `p`: an existing one within `LINEAR`, or a new one.
    pub fn vertex(&mut self, p: DVec3) -> usize {
        let (cx, cy, cz) = cell(p);
        let mut best: Option<(f64, usize)> = None;
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(ids) = self.grid.get(&(cx + dx, cy + dy, cz + dz)) {
                        for &i in ids {
                            let d = self.verts[i].distance(p);
                            if d <= tol::LINEAR && best.is_none_or(|b| d < b.0) {
                                best = Some((d, i));
                            }
                        }
                    }
                }
            }
        }
        if let Some((_, i)) = best {
            return i;
        }
        self.verts.push(p);
        let i = self.verts.len() - 1;
        self.grid.entry((cx, cy, cz)).or_default().push(i);
        i
    }

    /// Vertices within `bx` (enlarged by `LINEAR`).
    pub fn vertices_in(&self, bx: &Aabb) -> Vec<usize> {
        let (lo, hi) = (
            cell(bx.min - DVec3::splat(tol::LINEAR)),
            cell(bx.max + DVec3::splat(tol::LINEAR)),
        );
        // Saturating: a box a few metres wide has more cells than an i64 holds.
        let cells = (hi.0 - lo.0 + 1)
            .saturating_mul(hi.1 - lo.1 + 1)
            .saturating_mul(hi.2 - lo.2 + 1);
        if cells > self.verts.len() as i64 * 4 {
            return (0..self.verts.len())
                .filter(|&i| bx.contains(self.verts[i], tol::LINEAR))
                .collect();
        }
        let mut out = Vec::new();
        for x in lo.0..=hi.0 {
            for y in lo.1..=hi.1 {
                for z in lo.2..=hi.2 {
                    if let Some(ids) = self.grid.get(&(x, y, z)) {
                        out.extend(
                            ids.iter()
                                .copied()
                                .filter(|&i| bx.contains(self.verts[i], tol::LINEAR)),
                        );
                    }
                }
            }
        }
        out
    }

    /// An existing vertex within LINEAR of both `curve` and `surface`
    /// inside the band `[lo, hi]` of a hit of the curve on the surface at
    /// `p`, the nearest to `p`; `None` when the band is no wider than the
    /// tolerance (a crossing hit is exact).
    pub fn vertex_in_band(
        &self,
        curve: &Curve,
        [lo, hi]: [f64; 2],
        surface: &Surface,
        p: DVec3,
    ) -> Option<usize> {
        let ends = [curve.eval(lo), curve.eval(hi)];
        let reach = ends.iter().map(|q| q.distance(p)).fold(0.0, f64::max);
        if reach <= tol::LINEAR {
            return None;
        }
        let bx = Aabb::new(p - DVec3::splat(reach), p + DVec3::splat(reach));
        self.vertices_in(&bx)
            .into_iter()
            .filter(|&v| {
                let q = self.verts[v];
                let t = curve.project_in(q, lo, hi);
                curve.eval(t).distance(q) <= tol::LINEAR
                    && signed_distance(surface, q).abs() <= tol::LINEAR
            })
            .min_by(|&a, &b| {
                self.verts[a]
                    .distance(p)
                    .total_cmp(&self.verts[b].distance(p))
            })
    }

    /// The edge along `curve` over `[t0, t1]` from `start` to `end`: an
    /// existing edge with the same ends and geometry (possibly running the
    /// other way), or a new one.
    pub fn edge(
        &mut self,
        curve: Curve,
        [t0, t1]: [f64; 2],
        start: usize,
        end: usize,
        (seam, gap): (bool, f64),
        origin: EdgeOrigin,
    ) -> CoEdge {
        let key = (start.min(end), start.max(end));
        let mid = curve.eval(0.5 * (t0 + t1));
        if let Some(ids) = self.lookup.get(&key) {
            for &i in ids {
                let e = &self.edges[i];
                let q = e.curve.eval(e.curve.project_in(mid, e.t0, e.t1));
                let apart = q.distance(mid);
                if apart > SLIVER {
                    continue;
                }
                // Exact curves are exact to rounding: two of them more than
                // `LINEAR` apart are different edges, the sides of a sliver
                // the tolerances cannot hold. Marched curves of one
                // intersection may differ by a few tolerances.
                if apart > tol::LINEAR {
                    let exact = curve.marched().is_none() && e.curve.marched().is_none();
                    let kept = if exact {
                        &mut self.sliver
                    } else {
                        &mut self.loose
                    };
                    kept.get_or_insert_with(|| [self.origins[i].clone(), origin.clone()]);
                }
                self.edges[i].gap = self.edges[i].gap.max(gap);
                let e = &self.edges[i];
                let same = if start == end {
                    curve.d1(t0).dot(e.curve.d1(e.t0)) > 0.0
                } else {
                    e.start == start
                };
                return CoEdge {
                    edge: i,
                    reversed: !same,
                };
            }
        }
        self.edges.push(Edge {
            curve,
            t0,
            t1,
            start,
            end,
            seam,
            gap,
        });
        self.origins.push(origin);
        let i = self.edges.len() - 1;
        self.lookup.entry(key).or_default().push(i);
        CoEdge::fwd(i)
    }
}
