// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which joints of neighbouring sections belong together: corners and places
//! where only the bend jumps, paired in order with the least sum of what tells
//! them apart. A joint without a partner is no coupling, not a refusal.

use super::super::continuity::curvature_vector;
use super::super::BsplineCurve;
use std::f64::consts::TAU;

/// A turn that counts as a corner.
const CORNER: f64 = 0.5 * std::f64::consts::PI / 180.0;

/// A jump of bend counts from this share of a circle's as long as the section.
const BEND_BREAK: f64 = 0.1;

/// What leaving a joint without a partner costs.
const SKIP: f64 = 4.0;

/// What pairing a corner with a jump of bend costs.
const UNLIKE: f64 = 4.0;

/// Places this far apart, as a share of the outline, or turns of this
/// difference cost 1.
const SHARE: f64 = 0.1;
const TURN: f64 = std::f64::consts::PI / 6.0;

/// A joint that may be coupled.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Break {
    /// Between curve `joint - 1` and curve `joint`.
    pub joint: usize,
    /// Its share of the outline's length.
    pub share: f64,
    /// The turn there; 0 where only the bend jumps.
    pub turn: f64,
}

/// The corners and the jumps of bend of a section's curves of these lengths.
pub(super) fn breaks(segs: &[BsplineCurve], lengths: &[f64]) -> Vec<Break> {
    let whole: f64 = lengths.iter().sum();
    let size = whole / TAU;
    let bend = |c: &BsplineCurve, last: bool| {
        let [a, b] = c.domain();
        // Just inside: at a knot the derivatives may be those of the next span.
        let t = if last {
            b - 1e-9 * (b - a)
        } else {
            a + 1e-9 * (b - a)
        };
        let [_, d1, d2] = c.ders(t);
        curvature_vector(d1, d2)
    };
    let mut before = 0.0;
    let mut out = Vec::new();
    for joint in 1..segs.len() {
        before += lengths[joint - 1];
        let (a, b) = (&segs[joint - 1], &segs[joint]);
        let ways = [a.end_tangent(), b.start_tangent()].map(|t| t.normalize_or_zero());
        let turn = ways[0].angle_between(ways[1]);
        let corner = turn > CORNER;
        if corner || (bend(a, true) - bend(b, false)).length() * size > BEND_BREAK {
            out.push(Break {
                joint,
                share: before / whole,
                turn: if corner { turn } else { 0.0 },
            });
        }
    }
    out
}

fn cost(a: &Break, b: &Break) -> f64 {
    let kinds = if (a.turn > 0.0) == (b.turn > 0.0) {
        0.0
    } else {
        UNLIKE
    };
    ((a.share - b.share) / SHARE).powi(2) + ((a.turn - b.turn) / TURN).powi(2) + kinds
}

/// The pairs of `a` and `b` in order, by their places in the lists, and what
/// they cost.
pub(super) fn paired(a: &[Break], b: &[Break]) -> (Vec<(usize, usize)>, f64) {
    let (n, m) = (a.len(), b.len());
    let mut best = vec![vec![0.0; m + 1]; n + 1];
    for i in 0..=n {
        for j in 0..=m {
            best[i][j] = match (i, j) {
                (0, _) => SKIP * j as f64,
                (_, 0) => SKIP * i as f64,
                _ => (best[i - 1][j - 1] + cost(&a[i - 1], &b[j - 1]))
                    .min(best[i - 1][j] + SKIP)
                    .min(best[i][j - 1] + SKIP),
            };
        }
    }
    let (mut i, mut j) = (n, m);
    let mut pairs = Vec::new();
    while i > 0 && j > 0 {
        if best[i][j] == best[i - 1][j - 1] + cost(&a[i - 1], &b[j - 1]) {
            pairs.push((i - 1, j - 1));
            i -= 1;
            j -= 1;
        } else if best[i][j] == best[i - 1][j] + SKIP {
            i -= 1;
        } else {
            j -= 1;
        }
    }
    pairs.reverse();
    (pairs, best[n][m])
}

/// The joints of every section that are coupled with one of each other section,
/// as many and in one order in all of them.
pub(super) fn joints(sections: &[Vec<Break>]) -> Vec<Vec<usize>> {
    let first = &sections[0];
    // Per joint of the first section its partner so far.
    let mut rows: Vec<Vec<usize>> = (0..first.len()).map(|k| vec![k]).collect();
    for w in sections.windows(2) {
        let (pairs, _) = paired(&w[0], &w[1]);
        rows.retain_mut(|row| {
            let own = row[row.len() - 1];
            let next = pairs.iter().find(|p| p.0 == own);
            row.extend(next.map(|p| p.1));
            next.is_some()
        });
    }
    (sections.iter().enumerate())
        .map(|(k, s)| rows.iter().map(|row| s[row[k]].joint).collect())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(items: &[(f64, f64)]) -> Vec<Break> {
        (items.iter().enumerate())
            .map(|(k, &(share, turn))| Break {
                joint: k + 1,
                share,
                turn,
            })
            .collect()
    }

    #[test]
    fn a_corner_between_two_bends_is_left_alone() {
        let a = row(&[(0.1945, 0.0), (0.5, 0.0), (0.6945, 0.0)]);
        let b = row(&[(0.2801, 0.0), (0.40, 1.0), (0.5, 0.0), (0.7801, 0.0)]);
        let (pairs, sum) = paired(&a, &b);
        assert_eq!(pairs, vec![(0, 0), (1, 2), (2, 3)]);
        assert!((sum - 5.465472).abs() < 1e-9, "{sum}");
        // A third section without the middle joint: two lines are left.
        let c = row(&[(0.27, 0.0), (0.77, 0.0)]);
        let all = joints(&[a, b, c]);
        assert_eq!(all, vec![vec![1, 3], vec![1, 4], vec![1, 2]]);
    }
}
