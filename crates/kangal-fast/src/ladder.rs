// SPDX-License-Identifier: AGPL-3.0-or-later
//! A network as a ladder (Cauer): stores to the ground with resistances
//! between them, from the heated end. Its rungs are places in turn, so another
//! body can be joined to its far end; a [`Network`] cannot be cut or joined.
//!
//! The ladder is the only symmetric matrix of three diagonals with the poles
//! of the network and its parts in the first place. It is found by orthogonal
//! steps (Lanczos 1950), which stay exact where dividing the polynomials loses
//! all digits from about eight terms on.

use crate::dense::dot;
use crate::Network;

/// A store and the resistance from it to the next one; the last goes to where
/// the heat leaves.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rung {
    pub store: f64,
    pub resistance: f64,
}

/// `network` as a ladder; none: it has terms without a resistance or two of
/// one time.
pub fn ladder(network: &Network) -> Option<Vec<Rung>> {
    let poles: Vec<f64> = network.time.iter().map(|t| 1.0 / t).collect();
    let parts: Vec<f64> = network
        .resistance
        .iter()
        .zip(&poles)
        .map(|(r, l)| r * l)
        .collect();
    let whole: f64 = parts.iter().sum();
    if poles.is_empty() || !parts.iter().all(|p| *p > 0.0 && p.is_finite()) {
        return None;
    }
    let mut q: Vec<f64> = parts.iter().map(|p| (p / whole).sqrt()).collect();
    let mut done: Vec<Vec<f64>> = Vec::new();
    let mut out: Vec<Rung> = Vec::new();
    let mut beside = 0.0;
    for n in 0..poles.len() {
        let mut next: Vec<f64> = poles.iter().zip(&q).map(|(l, q)| l * q).collect();
        let own = dot(&next, &q);
        done.push(q);
        let (store, through) = match out.last() {
            None => (1.0 / whole, own / whole),
            Some(last) => {
                let before = 1.0 / last.resistance;
                let store = before * before / (beside * beside * last.store);
                (store, own * store - before)
            }
        };
        if !(store > 0.0 && through > 0.0) {
            return None;
        }
        out.push(Rung {
            store,
            resistance: 1.0 / through,
        });
        // Twice: once leaves what rounding made.
        for _ in 0..2 {
            for d in &done {
                let along = dot(&next, d);
                next.iter_mut().zip(d).for_each(|(v, d)| *v -= along * d);
            }
        }
        beside = dot(&next, &next).sqrt();
        if n + 1 < poles.len() && !(beside > 1e-14 * poles.iter().copied().fold(0.0, f64::max)) {
            return None;
        }
        q = next.iter().map(|v| v / beside).collect();
    }
    let sum: f64 = out.iter().map(|r| r.resistance).sum();
    ((sum / network.whole() - 1.0).abs() < 1e-6).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_terms_become_the_known_ladder() {
        let own = Network {
            resistance: vec![1.0, 2.0, 3.0],
            time: vec![0.1, 1.0, 10.0],
        };
        let known = [
            (0.081_301, 1.482_799),
            (0.442_071, 2.178_021),
            (3.683_032, 2.339_180),
        ];
        let found = ladder(&own).unwrap();
        for (r, (store, resistance)) in found.iter().zip(known) {
            assert!((r.store - store).abs() < 1e-6, "{r:?}");
            assert!((r.resistance - resistance).abs() < 1e-6, "{r:?}");
        }
        assert!((1.0 / found[0].store - 12.3).abs() < 1e-12);
    }

    #[test]
    fn twelve_terms_over_six_factors_of_ten_still_have_a_ladder() {
        let own = Network {
            resistance: (1..=12).map(|i| 0.1 * f64::from(i % 5 + 1)).collect(),
            time: (0..12).map(|i| 1e-4 * 3.5f64.powi(i)).collect(),
        };
        let found = ladder(&own).unwrap();
        let sum: f64 = found.iter().map(|r| r.resistance).sum();
        assert!((sum - own.whole()).abs() < 1e-9);
        let twice = Network {
            resistance: vec![1.0, 1.0],
            time: vec![2.0, 2.0],
        };
        assert!(ladder(&twice).is_none());
    }
}
