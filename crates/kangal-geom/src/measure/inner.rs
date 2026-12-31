// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pieces the inner integral runs over along an extrusion
//! (docs/design/measure.md, "Exact and numeric").
//!
//! The area of an extruded side goes with the speed `|c'(u)|` of its profile, a
//! square root. Where a profile bends sharply against its parameter (the top of
//! a narrow parabola) one Gauss piece per knot span is too coarse for it.

use super::gauss;
use crate::spline::PlanarSpline;

/// A piece is long enough when halving it changes its length by no more than
/// this part of the whole.
const EXACT: f64 = 1e-14;

/// A piece is halved at most this often: next to a cusp the speed has a corner
/// that no halving removes, and what is left there is as short as the piece.
const HALVINGS: usize = 24;

/// The ends of the pieces of `x` over `[lo, hi]`: its knots, and between them
/// as many more as its length asks for.
pub(super) fn extrusion_breaks(x: &PlanarSpline, lo: f64, hi: f64) -> Vec<f64> {
    let length = |a: f64, b: f64| gauss(a, b, |u| [x.curve.d1(u).length()])[0];
    let spans = x.curve.breaks_in(lo, hi);
    let whole: f64 = spans.windows(2).map(|w| length(w[0], w[1])).sum();
    let mut out = vec![lo];
    for w in spans.windows(2) {
        // Pieces still to look at, the next one last.
        let mut open = vec![(w[0], w[1], 0)];
        while let Some((a, b, halved)) = open.pop() {
            let m = 0.5 * (a + b);
            let change = (length(a, m) + length(m, b) - length(a, b)).abs();
            if change > EXACT * whole && halved < HALVINGS {
                open.extend([(m, b, halved + 1), (a, m, halved + 1)]);
            } else {
                out.push(b);
            }
        }
    }
    out
}

/// The part of `breaks` within `[lo, hi]`, both ends included.
pub(super) fn within(breaks: &[f64], lo: f64, hi: f64) -> Vec<f64> {
    let inside = breaks.iter().copied().filter(|&u| u > lo && u < hi);
    let mut out = vec![lo];
    out.extend(inside);
    out.push(hi);
    out
}
