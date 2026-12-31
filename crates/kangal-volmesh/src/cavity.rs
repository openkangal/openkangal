// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tets a new point replaces. Two ways:
//!
//! 1. the connected tets whose circumsphere contains the point (Bowyer,
//!    Watson). Where a face of that set does not see the point strictly
//!    (cospherical or coplanar points, or tets that are not Delaunay), the
//!    tet behind the face joins the set;
//! 2. when that growth reaches the enclosing box or would swallow a vertex,
//!    only the tets that hold the point: one tet, two at a face, a ring at an
//!    edge. Every face of that set sees the point and no vertex is lost, so
//!    this way always works for a point inside the box.
//!
//! Design: `docs/design/mesher-robustness.md`.

use crate::delaunay::{Delaunay, InsertError, NONE};
use crate::predicates::{insphere, orient};
use glam::DVec3;

/// The tets a point would replace and the faces bounding them.
#[derive(Clone, Debug, Default)]
pub struct Cavity {
    pub tets: Vec<u32>,
    /// Boundary faces as `(tet in cavity, local face)`.
    pub faces: Vec<(u32, u8)>,
}

impl Delaunay {
    /// The cavity of `p`, starting from the tet `t0` that contains it.
    pub fn cavity(&mut self, p: DVec3, t0: u32) -> Result<Cavity, InsertError> {
        let s = self.next_stamp();
        let mut tets = vec![t0];
        self.tets[t0 as usize].stamp = s;
        let mut i = 0;
        while i < tets.len() {
            let t = tets[i];
            i += 1;
            for nb in self.tets[t as usize].n {
                if nb == NONE || self.tets[nb as usize].stamp == s {
                    continue;
                }
                let v = self.tets[nb as usize].v.map(|v| self.p(v));
                if insphere(v[0], v[1], v[2], v[3], p) > 0.0 {
                    self.tets[nb as usize].stamp = s;
                    tets.push(nb);
                }
            }
        }
        if !self.grow_until_seen(p, s, &mut tets) {
            return self.holders(p, t0);
        }
        Ok(self.bounded(tets, s))
    }

    /// Adds to the set `tets` (stamped `s`) the tets behind faces that do not
    /// see `p`. False when that reaches the box or swallows a vertex.
    fn grow_until_seen(&mut self, p: DVec3, s: u32, tets: &mut Vec<u32>) -> bool {
        let first = tets.len();
        let mut i = 0;
        while i < tets.len() {
            let t = tets[i];
            i += 1;
            for k in 0..4 {
                let nb = self.tets[t as usize].n[k];
                if nb != NONE && self.tets[nb as usize].stamp == s {
                    continue;
                }
                if self.side(t, k, p) >= 0.0 {
                    if nb == NONE {
                        return false;
                    }
                    self.tets[nb as usize].stamp = s;
                    tets.push(nb);
                }
            }
        }
        tets.len() == first || self.keeps_vertices(s, tets)
    }

    /// Whether every vertex of the set is on a face bounding it.
    fn keeps_vertices(&self, s: u32, tets: &[u32]) -> bool {
        let mut all = Vec::new();
        let mut kept = Vec::new();
        for &t in tets {
            all.extend(self.tets[t as usize].v);
            for k in 0..4 {
                let nb = self.tets[t as usize].n[k];
                if nb == NONE || self.tets[nb as usize].stamp != s {
                    kept.extend(self.face(t, k));
                }
            }
        }
        for list in [&mut all, &mut kept] {
            list.sort_unstable();
            list.dedup();
        }
        all == kept
    }

    /// The tets that hold `p`, from `t0` across every face `p` lies on.
    pub(crate) fn holders(&mut self, p: DVec3, t0: u32) -> Result<Cavity, InsertError> {
        let s = self.next_stamp();
        let mut tets = vec![t0];
        self.tets[t0 as usize].stamp = s;
        let mut i = 0;
        while i < tets.len() {
            let t = tets[i];
            i += 1;
            for k in 0..4 {
                let nb = self.tets[t as usize].n[k];
                if nb != NONE && self.tets[nb as usize].stamp == s {
                    continue;
                }
                let side = self.side(t, k, p);
                if side > 0.0 || (side == 0.0 && nb == NONE) {
                    // Not in this tet after all, or on the box.
                    return Err(InsertError::Outside);
                }
                if side == 0.0 {
                    self.tets[nb as usize].stamp = s;
                    tets.push(nb);
                }
            }
        }
        Ok(self.bounded(tets, s))
    }

    /// Which side of face `k` of `t` the point is on: negative inside.
    #[inline]
    fn side(&self, t: u32, k: usize, p: DVec3) -> f64 {
        let f = self.face(t, k);
        orient(self.p(f[0]), self.p(f[1]), self.p(f[2]), p)
    }

    fn bounded(&self, tets: Vec<u32>, s: u32) -> Cavity {
        let mut faces = Vec::with_capacity(2 * tets.len() + 2);
        for &t in &tets {
            for (k, &nb) in self.tets[t as usize].n.iter().enumerate() {
                if nb == NONE || self.tets[nb as usize].stamp != s {
                    faces.push((t, k as u8));
                }
            }
        }
        Cavity { tets, faces }
    }
}

#[cfg(test)]
#[path = "cavity_tests.rs"]
mod tests;
