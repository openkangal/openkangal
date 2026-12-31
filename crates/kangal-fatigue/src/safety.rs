// SPDX-License-Identifier: AGPL-3.0-or-later
//! The factor on the loads at which a wanted life is just reached.

/// The factors searched; outside them the answer is 0 or infinite.
pub(crate) const SEARCHED: (f64, f64) = (1e-6, 1e9);

/// The largest factor for which `damage` is within `allowed`; it must grow
/// with the factor. By halving on the logarithmic scale, to rounding.
pub(crate) fn largest_factor(allowed: f64, damage: impl Fn(f64) -> f64) -> f64 {
    factor_below(SEARCHED.1, allowed, damage).unwrap_or(f64::INFINITY)
}

/// The same when only factors below `most` matter; `None`: `most` holds too.
pub(crate) fn factor_below(most: f64, allowed: f64, damage: impl Fn(f64) -> f64) -> Option<f64> {
    let holds = |x: f64| damage(x.exp()) <= allowed;
    let (mut low, mut high) = (SEARCHED.0.ln(), most.ln());
    if !holds(low) {
        return Some(0.0);
    }
    if holds(high) {
        return None;
    }
    while high - low > 1e-12 {
        let middle = 0.5 * (low + high);
        if holds(middle) {
            low = middle;
        } else {
            high = middle;
        }
    }
    Some(low.exp())
}
