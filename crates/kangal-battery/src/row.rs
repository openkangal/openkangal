// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cells beside each other on two rails: how the current shares itself.
//!
//! The cells stand along the rails, each piece of rail between two of them
//! has a resistance. With `w` the voltage between the rails at a cell and
//! `s` the current in the rail behind it, `i = s[k-1] - s[k]`, and `w` of
//! the next cell is higher by what the two rails lose. That is one equation
//! with two neighbours for each cell.

use crate::pack::Feed;

/// A cell seen from the rails: `voltage = source - resistance * current`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Branch {
    pub source: f64,
    pub resistance: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shared {
    pub currents: Vec<f64>,
    /// Between the two ends the row is joined at, V.
    pub voltage: f64,
}

/// Shares `current` among `cells`; `rail`: ohm of a piece of one rail.
pub(crate) fn share(cells: &[Branch], rail: f64, feed: Feed, current: f64) -> Shared {
    let conducts: f64 = cells.iter().map(|c| 1.0 / c.resistance).sum();
    let least = 1e-9 * cells.len() as f64 / conducts;
    if rail <= least || cells.len() == 1 {
        let pushed: f64 = cells.iter().map(|c| c.source / c.resistance).sum();
        let voltage = (pushed - current) / conducts;
        return Shared {
            currents: (cells.iter())
                .map(|c| (c.source - voltage) / c.resistance)
                .collect(),
            voltage,
        };
    }
    let n = cells.len();
    let g = 0.5 / rail;
    // The current in the rail behind cell k is g (w[k+1] - w[k]) + even.
    let even = match feed {
        Feed::OneEnd => 0.0,
        Feed::BothEnds => 0.5 * current,
    };
    // i[k] - s[k-1] + s[k] = 0 with s of the first piece the whole current.
    let mut diagonal = vec![0.0; n];
    let mut right = vec![0.0; n];
    for (k, c) in cells.iter().enumerate() {
        diagonal[k] = -1.0 / c.resistance;
        right[k] = -c.source / c.resistance;
        if k == 0 {
            right[k] += current;
        } else {
            diagonal[k] -= g;
            right[k] += even;
        }
        if k + 1 < n {
            diagonal[k] -= g;
            right[k] -= even;
        }
    }
    // Both neighbours stand with g.
    for k in 1..n {
        let m = g / diagonal[k - 1];
        diagonal[k] -= m * g;
        right[k] -= m * right[k - 1];
    }
    let mut w = vec![0.0; n];
    w[n - 1] = right[n - 1] / diagonal[n - 1];
    for k in (0..n - 1).rev() {
        w[k] = (right[k] - g * w[k + 1]) / diagonal[k];
    }
    let currents: Vec<f64> = (cells.iter().zip(&w))
        .map(|(c, w)| (c.source - w) / c.resistance)
        .collect();
    let voltage = match feed {
        Feed::OneEnd => w[0],
        // The other rail loses what the cells before each piece gave.
        Feed::BothEnds => {
            let mut gathered = 0.0;
            let pieces = currents[..n - 1].iter().map(|i| {
                gathered += i;
                gathered
            });
            w[0] - rail * pieces.sum::<f64>()
        }
    };
    Shared { currents, voltage }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn branch(source: f64, resistance: f64) -> Branch {
        Branch { source, resistance }
    }

    /// Each loop of two neighbours adds up to nothing, whatever the solver.
    fn loops(cells: &[Branch], rail: f64, feed: Feed, current: f64) {
        let s = share(cells, rail, feed, current);
        assert!((s.currents.iter().sum::<f64>() - current).abs() < 1e-9);
        let own = |k: usize| cells[k].source - cells[k].resistance * s.currents[k];
        for k in 0..cells.len() - 1 {
            let before: f64 = s.currents[..=k].iter().sum();
            let behind = current - before;
            let rails = match feed {
                Feed::OneEnd => 2.0 * rail * behind,
                Feed::BothEnds => rail * (behind - before),
            };
            assert!((own(k + 1) - own(k) - rails).abs() < 1e-9, "{k} {feed:?}");
        }
    }

    #[test]
    fn unlike_cells_share_by_their_resistance_and_voltage() {
        let cells = [branch(4.0, 0.02), branch(3.9, 0.03)];
        let s = share(&cells, 0.0, Feed::OneEnd, 10.0);
        // (4.0 - 3.9 + 0.03 * 10) / 0.05
        assert!((s.currents[0] - 8.0).abs() < 1e-12);
        assert!((s.voltage - 3.84).abs() < 1e-12);
        // At rest the fuller one charges the other.
        let s = share(&cells, 0.0, Feed::OneEnd, 0.0);
        assert!((s.currents[0] - 2.0).abs() < 1e-12 && (s.currents[1] + 2.0).abs() < 1e-12);
    }

    #[test]
    fn rails_favour_the_cells_near_the_ends() {
        let cells = [branch(4.0, 0.02); 5];
        for feed in [Feed::OneEnd, Feed::BothEnds] {
            loops(&cells, 5e-4, feed, 30.0);
        }
        let unlike = [branch(4.0, 0.02), branch(3.8, 0.05), branch(4.1, 0.01)];
        loops(&unlike, 1e-3, Feed::OneEnd, -12.0);
        loops(&unlike, 1e-3, Feed::BothEnds, 12.0);
        let one = share(&cells, 5e-4, Feed::OneEnd, 30.0);
        assert!(one.currents.windows(2).all(|w| w[0] > w[1]));
        let both = share(&cells, 5e-4, Feed::BothEnds, 30.0);
        assert!((both.currents[0] - both.currents[4]).abs() < 1e-9);
        let spread = |s: &Shared| {
            let most = s.currents.iter().copied().fold(0.0, kangal_field::larger);
            most - s.currents.iter().copied().fold(f64::INFINITY, f64::min)
        };
        assert!(spread(&both) < 0.5 * spread(&one));
        // Next to no rail is the same as none.
        let near = share(&unlike, 1e-9, Feed::BothEnds, 12.0);
        let none = share(&unlike, 0.0, Feed::BothEnds, 12.0);
        assert!((near.voltage - none.voltage).abs() < 1e-6);
    }
}
