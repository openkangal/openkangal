// SPDX-License-Identifier: AGPL-3.0-or-later
//! The observed order of convergence: the power of the element size with
//! which the error falls.
//!
//! The mesher works to a target size, not to a grid, so the size of a mesh
//! is taken from its number of elements: `h ~ elements^(-1/3)`.
//!
//! Theory for parabolic elements on a smooth problem: 2 for stresses, 3 to 4
//! for displacements away from corners. Values that are averages over many
//! nodes scatter around that, because the meshes are not nested.

/// Errors below this are rounding: no order can be read from them.
pub const ROUNDING: f64 = 1e-9;

/// An observed order, and what it was read from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Observed {
    /// From the errors against an exact reference at the two finest sizes.
    Reference(f64),
    /// From the differences between three sizes, for a reference that is an
    /// approximation itself.
    Differences(f64),
}

impl Observed {
    pub fn value(self) -> f64 {
        let (Observed::Reference(p) | Observed::Differences(p)) = self;
        p
    }
}

/// The size a mesh of `elements` stands for, to a common factor.
fn size(elements: usize) -> f64 {
    (elements as f64).powf(-1.0 / 3.0)
}

/// The order from relative errors, given as `(elements, error)` coarse to
/// fine. `None` with fewer than two meshes of different size, or when an
/// error is only rounding.
pub fn from_errors(runs: &[(usize, f64)]) -> Option<Observed> {
    let [.., (n1, e1), (n2, e2)] = *runs else {
        return None;
    };
    if n2 <= n1 || !(e1 > ROUNDING && e2 > ROUNDING) || !(e1 + e2).is_finite() {
        return None;
    }
    Some(Observed::Reference(
        (e1 / e2).ln() / (size(n1) / size(n2)).ln(),
    ))
}

/// The order from values, given as `(elements, value)` coarse to fine: the
/// `p` for which the last three follow `v + c h^p`. `None` when they do not
/// approach from one side, or `p` is not between 0.1 and 10.
pub fn from_values(runs: &[(usize, f64)]) -> Option<Observed> {
    let [.., (n1, v1), (n2, v2), (n3, v3)] = *runs else {
        return None;
    };
    if n2 <= n1 || n3 <= n2 {
        return None;
    }
    let small = ROUNDING * v3.abs();
    let (d1, d2) = (v2 - v1, v3 - v2);
    if !(d1.abs() > small && d2.abs() > small && d1 * d2 > 0.0) {
        return None;
    }
    let (h1, h2, h3) = (size(n1) / size(n3), size(n2) / size(n3), 1.0f64);
    // Rises with `p`, so halving the interval finds its value.
    let ratio = |p: f64| (h1.powf(p) - h2.powf(p)) / (h2.powf(p) - h3);
    let want = d1 / d2;
    let (mut lo, mut hi) = (0.1, 10.0);
    if !(ratio(lo) <= want && want <= ratio(hi)) {
        return None;
    }
    for _ in 0..60 {
        let mid = 0.5 * (lo + hi);
        if ratio(mid) < want {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    Some(Observed::Differences(0.5 * (lo + hi)))
}

#[cfg(test)]
#[path = "order_tests.rs"]
mod tests;
