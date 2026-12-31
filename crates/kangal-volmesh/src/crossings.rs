// SPDX-License-Identifier: AGPL-3.0-or-later
//! A skin that crosses itself. Triangles are chords of the faces: where a
//! thin wall is curved and the elements are large, the chords of one side
//! cut through those of the other, and no volume mesh holds both. The exact
//! faces do not cross, so splitting the crossing triangles where they are
//! farthest from their faces parts them.
//!
//! Without this the boundary recovery splits at the crossing for ever.
//!
//! Design: `docs/design/mesher-robustness.md`, "Thin curved walls".

use crate::failure::FailedIn;
use crate::mesher::Mesher;
use crate::predicates::orient;
use crate::skin::ekey;
use crate::MeshError;
use glam::DVec3;
use kangal_geom::bvh::Bvh;

/// Rounds of finding and splitting; a round halves the chords.
const ROUNDS: usize = 12;
/// A chord nearer to its curve or surface than this part of its length has
/// nothing to gain from a split.
const STRAIGHT: f64 = 1e-6;

impl Mesher<'_> {
    /// Splits crossing triangles of the skin until none cross.
    pub(crate) fn part_crossings(&mut self) -> Result<(), MeshError> {
        for _ in 0..ROUNDS {
            self.opts.check_stop()?;
            let crossing = self.crossing_pairs();
            let Some(&first) = crossing.first() else {
                return Ok(());
            };
            let mut edges: Vec<(u32, u32)> = Vec::new();
            for s in crossing.iter().flatten() {
                edges.extend(self.farthest_chord(*s));
            }
            edges.sort_unstable();
            edges.dedup();
            if edges.is_empty() {
                return Err(self.fail_crossing(first));
            }
            for (i, (a, b)) in edges.into_iter().enumerate() {
                if i % 64 == 0 {
                    self.opts.check_stop()?;
                    self.check_growth(FailedIn::Surface)?;
                }
                self.split_edge(a, b);
            }
            self.recent.clear();
        }
        match self.crossing_pairs().first() {
            Some(&pair) => Err(self.fail_crossing(pair)),
            None => Ok(()),
        }
    }

    fn fail_crossing(&self, pair: [u32; 2]) -> MeshError {
        let corners = pair.map(|s| self.subs[s as usize].v).concat();
        self.fail_between(FailedIn::Surface, &corners, "the surface crosses itself")
    }

    /// The pairs of skin triangles that cross.
    fn crossing_pairs(&self) -> Vec<[u32; 2]> {
        let alive = (0..self.subs.len() as u32).filter(|s| self.subs[*s as usize].alive);
        let ids: Vec<u32> = alive.collect();
        let corners = |s: u32| self.subs[s as usize].v.map(|v| self.pt(v));
        let boxes: Vec<(DVec3, DVec3)> = (ids.iter())
            .map(|s| {
                let [a, b, c] = corners(*s);
                (a.min(b).min(c), a.max(b).max(c))
            })
            .collect();
        let tree = Bvh::new(&boxes);
        let mut out = Vec::new();
        for (i, (lo, hi)) in boxes.iter().enumerate() {
            let mut near = tree.overlapping(*lo, *hi);
            near.retain(|j| *j > i);
            near.sort_unstable();
            let p = corners(ids[i]);
            let with = near.into_iter().filter(|j| cross(&p, &corners(ids[*j])));
            out.extend(with.map(|j| [ids[i], ids[j]]));
        }
        out
    }

    /// The edge of skin triangle `s` whose middle is farthest from the curve
    /// or surface it stands for; `None` when all are straight.
    fn farthest_chord(&self, s: u32) -> Option<(u32, u32)> {
        let sub = self.subs[s as usize];
        let off = |a: u32, b: u32| {
            let (pa, pb) = (self.pt(a), self.pt(b));
            let (middle, long) = ((pa + pb) * 0.5, pa.distance(pb));
            let exact = match self.seg_key.get(&ekey(a, b)) {
                Some(&s) => {
                    let seg = self.segs[s as usize];
                    let t = 0.5 * (seg.t[0] + seg.t[1]);
                    self.along_segment(&seg, t)
                }
                None => self.middle_on_face(sub.face, [a, b], long),
            };
            let off = exact.distance(middle);
            (off > STRAIGHT * long).then_some(off)
        };
        let sides = (0..3).map(|i| (sub.v[i], sub.v[(i + 1) % 3]));
        let bent = sides.filter_map(|(a, b)| Some((off(a, b)?, ekey(a, b))));
        bent.max_by(|x, y| x.0.total_cmp(&y.0)).map(|e| e.1)
    }
}

/// Does a side of one triangle go through the other? Triangles that only
/// touch, as neighbours do at their common corners, do not cross.
fn cross(p: &[DVec3; 3], q: &[DVec3; 3]) -> bool {
    let through = |p: &[DVec3; 3], q: &[DVec3; 3]| {
        let side = p.map(|x| orient(q[0], q[1], q[2], x));
        (0..3).any(|i| {
            let j = (i + 1) % 3;
            side[i] * side[j] < 0.0 && pierces(p[i], p[j], q)
        })
    };
    through(p, q) || through(q, p)
}

/// Does the line through `a` and `b` meet the inside of triangle `q`?
fn pierces(a: DVec3, b: DVec3, q: &[DVec3; 3]) -> bool {
    let turn = [0, 1, 2].map(|i| orient(a, b, q[i], q[(i + 1) % 3]));
    turn.iter().all(|t| *t > 0.0) || turn.iter().all(|t| *t < 0.0)
}

#[cfg(test)]
#[path = "crossings_tests.rs"]
mod tests;
