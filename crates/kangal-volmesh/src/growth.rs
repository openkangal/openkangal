// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mesh that grows far beyond what its sizes ask for is stopped, with the
//! place where it grows. Whatever the reason, a corner that cannot be meshed or a
//! fault of the mesher, it would otherwise take the memory of the computer long
//! before it reached the largest number of nodes.
//!
//! What the sizes ask for is counted on the mesh as it is: the area of the skin
//! over the square of the size and the volume over its cube. It is counted anew
//! each time the mesh has grown by half, so it costs next to nothing.
//!
//! Design: `docs/design/mesher-robustness.md`, "A mesh that grows without end".

use crate::failure::FailedIn;
use crate::mesher::{Mesher, On};
use crate::predicates::volume6;
use crate::MeshError;
use glam::DVec3;

/// So many times what the sizes ask for. A mesh normally ends below twice that.
pub(crate) const TIMES: f64 = 20.0;
/// And so many for each point the skin began with: every small edge has its own.
const FOR_EACH_START: usize = 30;
pub(crate) const AT_LEAST: usize = 20_000;

/// When the mesh is looked at again.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Growth {
    /// Points of the first skin.
    start: usize,
    next: usize,
}

/// Why it was stopped.
pub(crate) fn outgrown(now: usize, wanted: f64) -> String {
    format!(
        "stopped at {now} points where the sizes ask for about {wanted:.0}: \
         the elements get smaller without end"
    )
}

impl Mesher<'_> {
    /// The first skin is there: what it has was asked for by the part.
    pub(crate) fn growth_begins(&mut self) {
        let start = self.dt.pts.len();
        self.growth = Growth {
            start,
            next: FOR_EACH_START * start + AT_LEAST,
        };
    }

    /// An error once the mesh is far larger than its sizes ask for.
    pub(crate) fn check_growth(&mut self, stage: FailedIn) -> Result<(), MeshError> {
        let now = self.dt.pts.len();
        if now < self.growth.next {
            return Ok(());
        }
        let wanted = self.wanted_points();
        let base = FOR_EACH_START * self.growth.start + AT_LEAST;
        // Saturates for absurd sizes; the largest number of nodes ends those.
        let most = ((TIMES * wanted) as usize).saturating_add(base);
        if now > most {
            return Err(self.fail_between(stage, &[now as u32 - 1], outgrown(now, wanted)));
        }
        self.growth.next = (now + now / 2).min(most + 1);
        Ok(())
    }

    /// The points the sizes ask for on the skin and inside.
    fn wanted_points(&self) -> f64 {
        let on_skin = self.subs.iter().filter(|s| s.alive).map(|s| {
            let [a, b, c] = s.v.map(|v| self.pt(v));
            let area = 0.5 * (b - a).cross(c - a).length();
            area / self.size.at((a + b + c) / 3.0).powi(2)
        });
        let known = |v: u32| self.on[v as usize] != On::Super;
        let tets = self.dt.tets.iter().filter(|t| t.alive && t.inside);
        let inside = tets.filter(|t| t.v.into_iter().all(known)).map(|t| {
            let [a, b, c, d] = t.v.map(|v| self.pt(v));
            let middle: DVec3 = (a + b + c + d) * 0.25;
            volume6(a, b, c, d).abs() / 6.0 / self.size.at(middle).powi(3)
        });
        on_skin.sum::<f64>() + inside.sum::<f64>()
    }
}

#[cfg(test)]
#[path = "growth_tests.rs"]
mod tests;
