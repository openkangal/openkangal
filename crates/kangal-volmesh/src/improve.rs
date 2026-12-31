// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sliver removal after refinement, driven by a work list: only tets with a
//! bad dihedral angle whose surroundings changed since they were last tried
//! are looked at again. A round has four steps, cheap ones first:
//!
//! 1. every vertex of a bad tet tries the centre of its neighbours
//!    ([`crate::smooth`]);
//! 2. bad tets are flipped away ([`crate::flips`]);
//! 3. the vertices of tets that are still bad search for a better place;
//! 4. a sliver lying flat on a curved face is peeled off.
//!
//! Every step only accepts a higher worst shape of the tets it changes, by a
//! minimum gain, so the smallest angle never falls and the work ends; the
//! number of rounds is bounded besides. Freitag and Ollivier-Gooch 1997 and
//! Klingner and Shewchuk 2007 describe the combination.
//!
//! Design: `docs/design/mesher-robustness.md`.

use crate::failure::FailedIn;
use crate::mesher::Mesher;
use crate::shape::{level, shape};
use crate::MeshError;

/// Dihedral angle (degrees) below which, or above whose supplement, the
/// vertices of a tet are moved.
const SMOOTH_BELOW: f64 = 30.0;
/// The same for flips, which are cheap.
const FLIP_BELOW: f64 = 40.0;
/// A sliver on a curved face is peeled off below this angle.
const PEEL_BELOW: f64 = 15.0;
/// An element flatter than this is no element: the mesh is refused.
const FLAT: f64 = 0.05;
const ROUNDS: usize = 12;

/// A gain worth a change: relative, so a sliver may rise by small steps.
#[inline]
pub(crate) fn better(new: f64, old: f64) -> bool {
    new > old + 1e-3 * old.max(1e-4)
}

impl Mesher<'_> {
    pub(crate) fn improve(&mut self) -> Result<(), MeshError> {
        let (smooth, flip, peel) = (level(SMOOTH_BELOW), level(FLIP_BELOW), level(PEEL_BELOW));
        let mut near = vec![true; self.dt.pts.len()];
        for _ in 0..ROUNDS {
            let mut changed = vec![false; self.dt.pts.len()];
            for (i, v) in self.vertices_below(smooth, &near).into_iter().enumerate() {
                if i % 256 == 0 {
                    self.opts.check_stop()?;
                }
                if self.smooth_cheap(v) {
                    changed[v as usize] = true;
                }
            }
            self.spread(&changed, &mut near);
            for (i, t) in self.tets_below(flip, &near).into_iter().enumerate() {
                if i % 256 == 0 {
                    self.opts.check_stop()?;
                }
                self.flip_away(t, &mut changed);
                if let Some(e) = self.refusal.take() {
                    return Err(e);
                }
            }
            self.spread(&changed, &mut near);
            for (i, v) in self.vertices_below(smooth, &near).into_iter().enumerate() {
                if i % 256 == 0 {
                    self.opts.check_stop()?;
                }
                if self.smooth_search(v, smooth) {
                    changed[v as usize] = true;
                }
            }
            self.spread(&changed, &mut near);
            for (i, t) in self.tets_below(peel, &near).into_iter().enumerate() {
                if i % 256 == 0 {
                    self.opts.check_stop()?;
                }
                self.peel(t, &mut changed);
            }
            near.fill(false);
            self.spread(&changed, &mut near);
            if !changed.contains(&true) {
                break;
            }
        }
        // Peeling adds boundary triangles; they are in place already.
        self.queue.clear();
        self.recent.clear();
        self.check_flat()
    }

    /// Marks in `near` every vertex of a tet with a changed vertex: the
    /// vertices whose stars are not what they were.
    fn spread(&self, changed: &[bool], near: &mut [bool]) {
        for tet in self.dt.tets.iter().filter(|t| t.alive && t.inside) {
            if tet.v.iter().any(|&v| changed[v as usize]) {
                for &v in &tet.v {
                    near[v as usize] = true;
                }
            }
        }
    }

    /// Inside tets of a shape below `limit` with a vertex in `near`, worst
    /// first.
    fn tets_below(&self, limit: f64, near: &[bool]) -> Vec<u32> {
        let mut out: Vec<(f64, u32)> = Vec::new();
        for (t, tet) in self.dt.tets.iter().enumerate() {
            if tet.alive && tet.inside && tet.v.iter().any(|&v| near[v as usize]) {
                let q = shape(tet.v.map(|v| self.pt(v)));
                if q < limit {
                    out.push((q, t as u32));
                }
            }
        }
        out.sort_unstable_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
        out.into_iter().map(|(_, t)| t).collect()
    }

    /// The vertices of those tets, each once, worst first.
    fn vertices_below(&self, limit: f64, near: &[bool]) -> Vec<u32> {
        let mut seen = vec![false; self.dt.pts.len()];
        let mut out = Vec::new();
        for t in self.tets_below(limit, near) {
            for v in self.dt.tets[t as usize].v {
                if !std::mem::replace(&mut seen[v as usize], true) {
                    out.push(v);
                }
            }
        }
        out
    }

    /// No inside tet may be flat: its stiffness would be noise.
    fn check_flat(&self) -> Result<(), MeshError> {
        let limit = level(FLAT);
        for tet in self.dt.tets.iter().filter(|t| t.alive && t.inside) {
            if shape(tet.v.map(|v| self.pt(v))) < limit {
                return Err(self.fail_between(FailedIn::Quality, &tet.v, "an element stays flat"));
            }
        }
        Ok(())
    }
}
