// SPDX-License-Identifier: AGPL-3.0-or-later
//! The linear step of all methods here: points that pull on each other with
//! given stiffnesses, each free to move along some directions only, brought
//! into balance along these.

use crate::net::NetError;
use glam::DVec3;
use kangal_linsolve::{Analysis, Coo};

/// Couplings of the points: `(a, b, stiffness)`.
pub(crate) type Couplings = Vec<(u32, u32, f64)>;

/// Up to three directions, at right angles and of length one, along which a
/// point moves.
pub(crate) type Ways = Vec<DVec3>;

/// A system whose structure stays the same from round to round: the same
/// couplings and the same number of ways for every point.
#[derive(Default)]
pub(crate) struct Equilibrium {
    analysis: Option<Analysis>,
}

impl Equilibrium {
    /// The moves after which every point is in balance along its ways:
    /// `Σ stiffness (x_b − x_a) + load_a = 0`.
    pub fn moves(
        &mut self,
        points: &[DVec3],
        couplings: &Couplings,
        loads: &[DVec3],
        ways: &[Ways],
    ) -> Result<Vec<DVec3>, NetError> {
        let mut first = Vec::with_capacity(points.len());
        let mut count = 0;
        for w in ways {
            first.push(count);
            count += w.len();
        }
        if count == 0 {
            return Ok(vec![DVec3::ZERO; points.len()]);
        }
        let mut pull = loads.to_vec();
        let mut k = Coo::new(count, count);
        for &(a, b, q) in couplings {
            let (a, b) = (a as usize, b as usize);
            let apart = (points[b] - points[a]) * q;
            pull[a] += apart;
            pull[b] -= apart;
            for (n, m, q) in [(a, a, q), (b, b, q), (a, b, -q), (b, a, -q)] {
                for (r, v) in ways[n].iter().enumerate() {
                    for (c, w) in ways[m].iter().enumerate() {
                        k.push(first[n] + r, first[m] + c, q * v.dot(*w));
                    }
                }
            }
        }
        let right: Vec<f64> = ways
            .iter()
            .zip(&pull)
            .flat_map(|(ways, pull)| ways.iter().map(|w| w.dot(*pull)))
            .collect();
        let k = k.to_csr();
        if self.analysis.is_none() {
            self.analysis = Some(Analysis::of(&k).map_err(|_| NetError::NotSettled)?);
        }
        let analysis = self.analysis.as_ref().ok_or(NetError::NotSettled)?;
        let factor = analysis
            .factor(&k, &|| false)
            .map_err(|_| NetError::NotSettled)?;
        let x = factor.solve(&right).map_err(|_| NetError::NotSettled)?;
        // Points moved by what is no number are of no shape.
        if x.iter().any(|x| !x.is_finite()) {
            return Err(NetError::NotSettled);
        }
        Ok(ways
            .iter()
            .zip(&first)
            .map(|(ways, first)| {
                let own = ways.iter().zip(&x[*first..]);
                own.map(|(w, x)| *w * *x).sum()
            })
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A point between two that are held.
    #[test]
    fn moves_that_are_no_numbers_are_refused() {
        let points = [DVec3::ZERO, DVec3::X, DVec3::X * 2.0];
        let couplings = vec![(0, 1, 1.0), (1, 2, 1.0)];
        let ways = [Vec::new(), vec![DVec3::Z], Vec::new()];
        let moved = |load: f64| {
            let loads = [DVec3::ZERO, DVec3::Z * load, DVec3::ZERO];
            Equilibrium::default().moves(&points, &couplings, &loads, &ways)
        };
        let moves = moved(4.0).ok().unwrap();
        assert!((moves[1] - DVec3::Z * 2.0).length() < 1e-12);
        assert!(matches!(moved(f64::NAN), Err(NetError::NotSettled)));
        assert!(matches!(moved(f64::INFINITY), Err(NetError::NotSettled)));
    }
}
