// SPDX-License-Identifier: AGPL-3.0-or-later
//! All plies of a layup as cloths.

use super::build::Laid;
use glam::DVec3;
use kangal_kernel::parallel;
use kangal_layup::{Cloth, LayupError};

impl Laid {
    /// Every ply as a cloth laid from `seed`. Plies of one shape and one
    /// direction lie on each other as one, so each such cloth is laid once: a
    /// laminate has many plies and few directions.
    pub fn drape_all(&self, seed: DVec3, mesh: f64) -> Vec<Result<Cloth, LayupError>> {
        let same = |a: usize, b: usize| {
            self.plies[a].layer.angle == self.plies[b].layer.angle
                && self.pieces[a] == self.pieces[b]
        };
        let count = self.plies.len();
        let first: Vec<usize> = (0..count)
            .map(|n| (0..n).find(|m| same(*m, n)).unwrap_or(n))
            .collect();
        let own: Vec<usize> = (0..count).filter(|n| first[*n] == *n).collect();
        let laid = parallel::map(own.len(), |k| self.drape(own[k], seed, mesh));
        let of = |n: &usize| own.iter().position(|o| o == n).unwrap_or(0);
        first.iter().map(|n| laid[of(n)].clone()).collect()
    }
}

/// Every ply as a cloth laid from `seed`.
pub fn cloths(laid: &Laid, seed: DVec3, mesh: f64) -> Result<Vec<Cloth>, LayupError> {
    laid.drape_all(seed, mesh).into_iter().collect()
}
