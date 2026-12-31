// SPDX-License-Identifier: AGPL-3.0-or-later
//! Points of a blend's two curves coupled by hand
//! (docs/design/gsd-offset-extrapolate-blend.md §3): the second curve is run
//! by a smooth increasing map that brings every pair to one cross curve.

use crate::gsd_surface::coupled::Along;

/// How near each other (as a share of the curve) two pairs may lie.
const APART: f64 = 1e-3;

/// How far beyond the turn a round map is carried, in knots: an end fades by
/// a factor of 0.27 from knot to knot.
const ROUND_KNOTS: usize = 18;

/// The map of the blend's parameter to the second curve's, both in `[0, 1]`,
/// that takes the first of every pair to its second. A pair at the start or
/// the end of both says nothing. The error is a pair (its place in `pairs`)
/// that lies on the other side of another one on the second curve.
pub(super) fn warp(pairs: &[[f64; 2]], closed: bool) -> Result<Along, usize> {
    let at_end = |v: f64| v < APART || v > 1.0 - APART;
    let mut knots: Vec<(usize, [f64; 2])> = (pairs.iter().copied().enumerate())
        .filter(|(_, [a, b])| !(at_end(*a) && at_end(*b)))
        .collect();
    if knots.is_empty() {
        return Ok(Along::identity());
    }
    knots.sort_by(|a, b| a.1[0].total_cmp(&b.1[0]));
    let mut last = [0.0, 0.0];
    for (k, p) in &knots {
        let inside = p.iter().all(|&v| !at_end(v));
        if !inside || p[0] - last[0] < APART || p[1] - last[1] < APART {
            return Err(*k);
        }
        last = *p;
    }
    let one: Vec<[f64; 2]> = std::iter::once([0.0, 0.0])
        .chain(knots.into_iter().map(|k| k.1))
        .collect();
    let mut all = Vec::new();
    if closed {
        // Round again on both sides, so the map has no kink at the start.
        let turns = (ROUND_KNOTS / one.len() + 1) as i32;
        for turn in -turns..=turns {
            all.extend(one.iter().map(|p| p.map(|v| v + f64::from(turn))));
        }
        all.push([f64::from(turns) + 1.0; 2]);
    } else {
        all = one;
        all.push([1.0, 1.0]);
    }
    let [x, y] = [0, 1].map(|i| all.iter().map(|p| p[i]).collect());
    Ok(Along::through(x, y, [0.0, 1.0]))
}
