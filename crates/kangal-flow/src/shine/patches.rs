// SPDX-License-Identifier: AGPL-3.0-or-later
//! Light through clear gas: patches of the boundary that see each other, and the heat that is
//! thrown to and fro between them.

use super::{Piece, SIGMA};
use std::sync::Arc;

/// Rounds of throwing to and fro at most, and how near is near enough, over what is sent.
const ROUNDS: usize = 500;
const NEAR: f64 = 1e-8;

/// The boundary in patches, each with one value of what arrives.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Patches {
    /// The patch of each piece of the boundary; `u32::MAX`: of none.
    pub of: Vec<u32>,
    /// The area of each, m²: that of its pieces, where it has any.
    pub own: Vec<f64>,
    /// By rows: the area of each times the part of its view another one fills, m²; the same
    /// there and back.
    pub seen: Arc<Vec<f64>>,
    /// The same with what is far away: with it each row makes the area.
    pub outside: Vec<f64>,
    /// How warm that is, K.
    pub around: f64,
    /// Of each: the part of what arrives that it takes up.
    pub shines: Vec<f64>,
    /// Those without pieces that are black and have a temperature, K, such as openings.
    pub given: Vec<Option<f64>>,
}

/// What passes between the patches.
#[derive(Clone, Debug, Default)]
pub(super) struct Thrown {
    /// At each patch, W.
    arrives: Vec<f64>,
    /// From each, W/m².
    leaves: Vec<f64>,
}

/// W/m² of a black body.
fn black(t: f64) -> f64 {
    SIGMA * t.powi(4)
}

impl Patches {
    pub(super) fn fits(&self, pieces: usize) -> bool {
        let n = self.own.len();
        let within = |p: &u32| *p == u32::MAX || (*p as usize) < n;
        self.of.len() == pieces
            && self.of.iter().all(within)
            && self.seen.len() == n * n
            && [self.outside.len(), self.shines.len(), self.given.len()] == [n; 3]
            && self.own.iter().all(|a| *a > 0.0)
            && self.around > 0.0
    }

    /// What each patch sends out by itself, W.
    fn sends(&self, pieces: &[Piece], sizes: &[f64], warm: &[f64]) -> Vec<f64> {
        let mut out: Vec<f64> = (self.given.iter().zip(&self.own))
            .map(|(t, a)| t.map_or(0.0, |t| a * black(t)))
            .collect();
        for (i, p) in self.of.iter().enumerate() {
            if let (Piece::Wall(e), true) = (pieces[i], *p != u32::MAX) {
                out[*p as usize] += e * sizes[i] * black(warm[i]);
            }
        }
        out
    }

    /// Throws all to and fro until it rests, from what passed before.
    pub(super) fn follow(
        &self,
        pieces: &[Piece],
        sizes: &[f64],
        warm: &[f64],
        thrown: &mut Thrown,
    ) {
        let n = self.own.len();
        let sends = self.sends(pieces, sizes, warm);
        let far = black(self.around);
        let Thrown { arrives, leaves } = thrown;
        arrives.resize(n, 0.0);
        let leave =
            |i: usize, arrives: f64| (sends[i] + (1.0 - self.shines[i]) * arrives) / self.own[i];
        *leaves = (0..n).map(|i| leave(i, arrives[i])).collect();
        let whole = sends.iter().sum::<f64>() + far * self.outside.iter().sum::<f64>();
        for _ in 0..ROUNDS {
            let mut moved = 0.0;
            for i in 0..n {
                let row = &self.seen[i * n..(i + 1) * n];
                let seen: f64 = row.iter().zip(&*leaves).map(|(a, j)| a * j).sum();
                let new = seen + self.outside[i] * far;
                moved += (new - arrives[i]).abs();
                arrives[i] = new;
                leaves[i] = leave(i, new);
            }
            if moved <= NEAR * whole {
                break;
            }
        }
    }

    /// Net into piece `i` of this temperature, W/m², and by how much less for each K it is
    /// warmer.
    pub(super) fn into(&self, i: usize, pieces: &[Piece], t: f64, thrown: &Thrown) -> [f64; 2] {
        let p = self.of[i] as usize;
        match (pieces[i], thrown.arrives.get(p)) {
            (Piece::Wall(e), Some(all)) => {
                let own = black(t);
                [e * (all / self.own[p] - own), 4.0 * e * own / t]
            }
            _ => [0.0; 2],
        }
    }

    /// What openings and what is far away take up, less what they send, W.
    pub(super) fn lost(&self, thrown: &Thrown) -> f64 {
        let far = black(self.around);
        let outside = self.outside.iter().zip(&thrown.leaves);
        let outside: f64 = outside.map(|(a, leaves)| a * (leaves - far)).sum();
        let openings = self.given.iter().zip(&thrown.arrives).zip(&self.own);
        let openings: f64 = openings
            .filter_map(|((t, arrives), a)| t.map(|t| arrives - a * black(t)))
            .sum();
        outside + openings
    }
}
