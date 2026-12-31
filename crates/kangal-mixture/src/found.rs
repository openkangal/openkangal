// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fibre found back from tests of a ply whose resin and share are known,
//! by the least squares of Gauss and Newton.

use crate::inclusion::Inclusions;
use crate::stuff::{Constants, Stuff};

/// `E1, E2, n12, G12, G23`.
pub const PLY_VALUES: usize = 5;
type Five = [f64; PLY_VALUES];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FoundFibre {
    /// `E1, E2, n12, G12, G23`.
    pub fibre: Five,
    /// How much each of them moves, as a part of itself, when the value of the
    /// ply it hangs on most is off by one per cent.
    pub moves: Five,
    /// The largest part by which the ply made of it misses a test.
    pub rest: f64,
}

const ROUNDS: usize = 40;
const STEP: f64 = 1e-5;
const SETTLED: f64 = 1e-8;
/// A miss above this says the tests are those of no such ply.
const MISSED: f64 = 1e-3;

/// All but the ratio are looked for by their logarithm.
fn plain(x: &Five) -> Five {
    [x[0].exp(), x[1].exp(), x[2], x[3].exp(), x[4].exp()]
}

/// `x` with `m x = v`; none when the rows say too little.
fn solved(mut m: [Five; PLY_VALUES], mut v: Five) -> Option<Five> {
    for c in 0..PLY_VALUES {
        let pivot = (c..PLY_VALUES).max_by(|a, b| m[*a][c].abs().total_cmp(&m[*b][c].abs()))?;
        m.swap(c, pivot);
        v.swap(c, pivot);
        let own = m[c][c];
        let is_usable = own.abs() > 1e-10;
        if !is_usable {
            return None;
        }
        for r in (0..PLY_VALUES).filter(|r| *r != c) {
            let by = m[r][c] / own;
            for k in c..PLY_VALUES {
                m[r][k] -= by * m[c][k];
            }
            v[r] -= by * v[c];
        }
    }
    Some(std::array::from_fn(|i| v[i] / m[i][i]))
}

/// The fibre whose ply with the part `share` of it in `resin` has the values
/// `ply`. None: no fibre gives them.
pub fn fibre_of(resin: &Stuff, share: f64, ply: &Five) -> Option<FoundFibre> {
    let one_way = Inclusions {
        share,
        slender: f64::INFINITY,
    };
    // The five misses, each as a part of the test.
    let misses = |x: &Five| -> Option<Five> {
        let fibre = Stuff::new(&Constants::round(plain(x)), 1.0)?;
        let own = one_way.mixed(resin, &fibre)?.constants()?.five();
        Some(std::array::from_fn(|i| own[i] / ply[i] - 1.0))
    };
    let size = |r: &Five| r.iter().map(|v| v * v).sum::<f64>();
    let even = resin.constants()?;
    // To begin with: the rule of mixtures along it, and something stiffer
    // than the resin in all else.
    let along = (ply[0] - (1.0 - share) * even.young[0]) / share;
    let start = |of_ply: f64, of_resin: f64| (2.0 * of_ply).max(1.5 * of_resin).ln();
    let mut x = [
        along.max(even.young[0]).ln(),
        start(ply[1], even.young[1]),
        0.25,
        start(ply[3], even.shear[2]),
        start(ply[4], even.shear[0]),
    ];
    let mut missed = misses(&x)?;
    let mut slopes = [[0.0; PLY_VALUES]; PLY_VALUES];
    for _ in 0..ROUNDS {
        for k in 0..PLY_VALUES {
            let beside = |by: f64| {
                let mut other = x;
                other[k] += by;
                misses(&other)
            };
            let (more, less) = (beside(STEP)?, beside(-STEP)?);
            for (r, row) in slopes.iter_mut().enumerate() {
                row[k] = (more[r] - less[r]) / (2.0 * STEP);
            }
        }
        let way = solved(slopes, missed)?;
        let mut by = 1.0;
        let next = loop {
            let there: Five = std::array::from_fn(|i| x[i] - by * way[i]);
            match misses(&there) {
                Some(m) if size(&m) <= size(&missed) => break Some((there, m)),
                _ if by < 1e-6 => break None,
                _ => by *= 0.5,
            }
        };
        let Some((there, m)) = next else { break };
        let change = (0..PLY_VALUES).map(|i| (there[i] - x[i]).abs());
        let change = change.fold(0.0, f64::max);
        (x, missed) = (there, m);
        if change < SETTLED {
            break;
        }
    }
    let rest = missed.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let is_met = rest <= MISSED;
    if !is_met {
        return None;
    }
    let fibre = plain(&x);
    let mut moves = [0.0f64; PLY_VALUES];
    for test in 0..PLY_VALUES {
        let mut off = [0.0; PLY_VALUES];
        off[test] = 0.01;
        let way = solved(slopes, off)?;
        for (i, m) in moves.iter_mut().enumerate() {
            let part = if i == 2 { way[i] / fibre[2] } else { way[i] };
            *m = m.max(part.abs());
        }
    }
    Some(FoundFibre { fibre, moves, rest })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inclusion::tests::near;

    #[test]
    fn the_fibre_of_a_carbon_ply_comes_back() {
        let resin = Stuff::new(&Constants::even(3500.0, 0.35), 1200.0).unwrap();
        let ply = [
            139_422.7918,
            7858.3425,
            0.254_762_769_3,
            4184.3682,
            2752.8559,
        ];
        let own = fibre_of(&resin, 0.6, &ply).unwrap();
        let want = [230_000.0, 15_000.0, 0.2, 20_000.0, 5800.0];
        for (got, want) in own.fibre.iter().zip(want) {
            near(*got, want, 1e-5);
        }
        assert!(own.rest < 1e-7, "{}", own.rest);
        // Two per cent of the stiffness across the ply are 5.6 of the fibre's,
        // while the one along it follows its test.
        assert!(
            own.moves[1] > 0.02 && own.moves[0] < 0.012,
            "{:?}",
            own.moves
        );
        // Softer across than any fibre in this resin.
        let odd = [139_422.0, 700.0, 0.25, 4184.0, 2752.0];
        assert!(fibre_of(&resin, 0.6, &odd).is_none());
    }
}
