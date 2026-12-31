// SPDX-License-Identifier: AGPL-3.0-or-later
//! Formulas to check a found shape with by hand.

/// A chain that hangs between two points of the same height.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Chain {
    /// The `a` of `z = a (cosh(x / a) − 1)`.
    pub parameter: f64,
    pub length: f64,
    /// The pull in the middle and at the ends for a weight of 1 per length.
    pub pull: [f64; 2],
}

/// The chain over `span` that hangs down by `rise` (Bernoulli, Huygens and
/// Leibniz 1691). `None` unless both are positive.
pub fn chain(span: f64, rise: f64) -> Option<Chain> {
    if !(span > 0.0 && rise > 0.0 && span.is_finite() && rise.is_finite()) {
        return None;
    }
    let half = 0.5 * span;
    // `t = half / a` with `(cosh t − 1) / t = rise / half`, which only grows.
    let ratio = rise / half;
    let over = |t: f64| (t.cosh() - 1.0) / t - ratio;
    let (mut low, mut high) = (0.0, 1.0);
    while over(high) < 0.0 {
        high *= 2.0;
    }
    while high - low > 1e-15 * high {
        let middle = 0.5 * (low + high);
        if middle <= low || middle >= high {
            break;
        }
        if over(middle) < 0.0 {
            low = middle;
        } else {
            high = middle;
        }
    }
    let a = half / high;
    Some(Chain {
        parameter: a,
        length: 2.0 * a * high.sinh(),
        pull: [a, a + rise],
    })
}

/// The radius of a film of `tension` under `pressure` (Young and Laplace
/// 1805): `2 T / p`.
pub fn ball_radius(tension: f64, pressure: f64) -> f64 {
    2.0 * tension / pressure
}

/// How far two rings of `radius` may be apart for a film to hang between
/// them: `1.3255 R`; a wider gap tears it.
pub fn widest_gap(radius: f64) -> f64 {
    1.325_486_8 * radius
}
