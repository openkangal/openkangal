// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which outline is cut first (docs/design/tool-paths.md, "Inside before
//! outside"): a piece that is cut free may move, so what lies in it comes
//! before.

use crate::piece::{distance, Ring};
use glam::DVec2;

/// Does `ring` go round `p`?
fn goes_round(ring: &Ring, p: DVec2) -> bool {
    let mut inside = false;
    let Some(mut a) = ring.first().map(|s| s.start()) else {
        return false;
    };
    for b in ring.iter().flat_map(|s| s.chords(1e-3)) {
        if (a.y > p.y) != (b.y > p.y) {
            let x = a.x + (p.y - a.y) / (b.y - a.y) * (b.x - a.x);
            inside ^= x > p.x;
        }
        a = b;
    }
    inside
}

/// The order of `ways`: the deepest inside others first, among equals always
/// the nearest to where the last one was.
pub fn order(ways: &[Ring]) -> Vec<usize> {
    let depth = |i: usize| {
        let p = ways[i].first().map(|s| s.start());
        let round = |j: &usize| *j != i && p.is_some_and(|p| goes_round(&ways[*j], p));
        (0..ways.len()).filter(round).count()
    };
    let mut left: Vec<(usize, usize)> = (0..ways.len()).map(|i| (depth(i), i)).collect();
    let mut at = DVec2::ZERO;
    let mut out = Vec::with_capacity(left.len());
    while !left.is_empty() {
        let far = |i: usize| distance(std::slice::from_ref(&ways[i]), at);
        let next = (0..left.len())
            .min_by(|a, b| {
                let (a, b) = (left[*a], left[*b]);
                b.0.cmp(&a.0).then(far(a.1).total_cmp(&far(b.1)))
            })
            .unwrap_or(0);
        let (_, i) = left.remove(next);
        if let Some(s) = ways[i].first() {
            at = s.start();
        }
        out.push(i);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::piece::tests::{plate, polygon};

    #[test]
    fn what_lies_inside_is_cut_before_what_is_round_it() {
        let square =
            |x: f64, y: f64, a: f64| polygon(&[(x, y), (x + a, y), (x + a, y + a), (x, y + a)]);
        // The plate, a far opening, a near one, and a small piece in the far one.
        let ways = [
            plate(),
            square(60.0, 20.0, 20.0),
            square(10.0, 10.0, 5.0),
            square(65.0, 25.0, 5.0),
        ];
        assert_eq!(order(&ways), [3, 1, 2, 0]);
        assert_eq!(order(&ways[..3]), [2, 1, 0]);
    }
}
