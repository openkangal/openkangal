// SPDX-License-Identifier: AGPL-3.0-or-later
//! The thickness measured all over the faces of a solid
//! ([`crate::thickness`]): every triangle at its middle and, unless it is
//! small, just inside its corners; halved where the thickness changes. The
//! triangles are spread over the threads, and what they found is told in
//! their order, so the result is the same with any number of threads.

use crate::thickness::{longest, Hit, Plan, Probe, Space};
use glam::DVec3;
use kangal_geom::brep::FaceId;
use kangal_geom::parallel;

/// Sample points at the corners of a piece are moved inside by this part of
/// the way to its centre, so that they belong to one face only.
const INSET: f64 = 1e-4;
/// Most pieces the faces are cut into together, shared out by area,
const MAX_PIECES: f64 = 200_000.0;
/// and those any triangle may be cut into.
const ANY: usize = 32;
/// Triangles measured by one thread at a time, and before what they found is
/// told.
const BLOCK: usize = 32;
const TOLD: usize = 256 * BLOCK;

/// What was found on some triangles.
#[derive(Default)]
struct Seen {
    hits: Vec<Hit>,
    pieces: Vec<([DVec3; 3], Hit)>,
}

impl Probe<'_> {
    /// Measure all faces. `on_hit` sees every measurement within the limit,
    /// `on_piece` every thin piece of a face with its smallest one; pieces
    /// of one thickness are joined again.
    pub fn walk<L, R>(
        &self,
        plan: &Plan<L, R>,
        mut on_hit: impl FnMut(&Hit),
        mut on_piece: impl FnMut([DVec3; 3], &Hit),
    ) where
        L: Fn(Space) -> f64 + Sync,
        R: Fn(&Hit) -> f64 + Sync,
    {
        let area = |p: &[DVec3; 3]| 0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length();
        let whole: f64 = self.tris.iter().map(|t| area(&t.p)).sum();
        let share = |p: &[DVec3; 3]| ANY + (MAX_PIECES * area(p) / whole.max(1e-300)) as usize;
        for some in self.tris.chunks(TOLD) {
            let blocks: Vec<_> = some.chunks(BLOCK).collect();
            let found = parallel::map(blocks.len(), |b| {
                let mut seen = Seen::default();
                for tri in blocks[b] {
                    kangal_geom::interrupt::stopped();
                    let p = tri.p;
                    let flat = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
                    if flat == DVec3::ZERO {
                        continue;
                    }
                    for &space in plan.spaces {
                        let mut w = Walk {
                            probe: self,
                            plan,
                            face: tri.face as usize,
                            flat,
                            space,
                            budget: share(&p),
                            seen,
                        };
                        if let Some(h) = w.piece(p, 0) {
                            w.seen.pieces.push((p, h));
                        }
                        seen = w.seen;
                    }
                }
                seen
            });
            for seen in found {
                seen.hits.iter().for_each(&mut on_hit);
                seen.pieces.iter().for_each(|(p, h)| on_piece(*p, h));
            }
        }
    }
}

/// The recursion of [`Probe::walk`] on one triangle.
struct Walk<'w, 'a, L: Fn(Space) -> f64, R: Fn(&Hit) -> f64> {
    probe: &'w Probe<'a>,
    plan: &'w Plan<L, R>,
    face: FaceId,
    flat: DVec3,
    space: Space,
    /// Pieces it may still be cut into; beyond that they stay as they are
    /// (they keep the smallest thickness measured on them).
    budget: usize,
    seen: Seen,
}

impl<L: Fn(Space) -> f64, R: Fn(&Hit) -> f64> Walk<'_, '_, L, R> {
    /// Measure a piece, halving it where needed. Returns its thinnest place
    /// while it can still be joined with its other half; pieces that cannot
    /// are kept in `seen`.
    fn piece(&mut self, p: [DVec3; 3], depth: u32) -> Option<Hit> {
        let c = (p[0] + p[1] + p[2]) / 3.0;
        let mut thin: Option<Hit> = None;
        let (mut thickest, mut misses) = (0.0f64, 0);
        let (i, length) = longest(&p);
        let corners = p.map(|q| q.lerp(c, INSET));
        for (k, s) in [c, corners[0], corners[1], corners[2]]
            .into_iter()
            .enumerate()
        {
            // The middle of a small one is enough: the next one is no farther
            // than the size tells apart.
            let small = match &thin {
                Some(h) => length <= (self.plan.resolve)(h),
                None => length <= self.plan.spacing / 8.0,
            };
            if k == 1 && small {
                break;
            }
            let hit = self
                .probe
                .measure(self.face, s, self.flat, self.space)
                .filter(|h| h.t <= (self.plan.limit)(self.space));
            let Some(h) = hit else {
                misses += 1;
                continue;
            };
            self.seen.hits.push(h);
            thickest = thickest.max(h.t);
            if thin.is_none_or(|b| h.t < b.t) {
                thin = Some(h);
            }
        }
        let changing = thin.is_some_and(|h| {
            (misses > 0 || thickest > 1.25 * h.t) && length > (self.plan.resolve)(&h)
        });
        if !(length > self.plan.spacing || changing) || depth >= 40 || self.budget == 0 {
            return thin;
        }
        self.budget -= 1;
        let (a, b, o) = (p[i], p[(i + 1) % 3], p[(i + 2) % 3]);
        let m = (a + b) * 0.5;
        let halves = [[a, m, o], [m, b, o]];
        let found = [
            self.piece(halves[0], depth + 1),
            self.piece(halves[1], depth + 1),
        ];
        if let [Some(x), Some(y)] = found {
            let (lo, hi) = if x.t <= y.t { (x, y) } else { (y, x) };
            if hi.t <= 1.05 * lo.t && lo.faces == hi.faces && lo.dir.dot(hi.dir) > 1.0 - 1e-6 {
                return Some(lo);
            }
        }
        for (half, hit) in halves.into_iter().zip(found) {
            if let Some(h) = hit {
                self.seen.pieces.push((half, h));
            }
        }
        None
    }
}
