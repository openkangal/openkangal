// SPDX-License-Identifier: AGPL-3.0-or-later
//! Vectors whose parts swing, each with its own phase.

use faer::c64;
use kangal_field::vec3::V3;

pub type C3 = [c64; 3];

/// `√-1`.
pub const J: c64 = c64 { re: 0.0, im: 1.0 };
pub(crate) const NOTHING: c64 = c64 { re: 0.0, im: 0.0 };
pub(crate) const ONE: c64 = c64 { re: 1.0, im: 0.0 };

/// Adds `factor` times the real vector `b` to `a`.
pub(crate) fn add(a: &mut C3, factor: c64, b: V3) {
    for (a, b) in a.iter_mut().zip(b) {
        *a += factor * b;
    }
}

/// Adds `factor` times `b` to `a`.
pub(crate) fn add_c(a: &mut C3, factor: c64, b: C3) {
    for (a, b) in a.iter_mut().zip(b) {
        *a += factor * b;
    }
}

/// `n × a`.
pub(crate) fn cross(n: V3, a: C3) -> C3 {
    [
        a[2] * n[1] - a[1] * n[2],
        a[0] * n[2] - a[2] * n[0],
        a[1] * n[0] - a[0] * n[1],
    ]
}

/// Without taking the conjugate of either.
pub(crate) fn dot(a: V3, b: C3) -> c64 {
    b[0] * a[0] + b[1] * a[1] + b[2] * a[2]
}

/// The square of the length.
pub(crate) fn square(a: C3) -> f64 {
    a.iter().map(|v| v.norm_sqr()).sum()
}

/// The part of `a` along a face with the unit normal `n`.
pub(crate) fn along(n: V3, a: C3) -> C3 {
    let out = dot(n, a);
    let mut t = a;
    add(&mut t, -out, n);
    t
}

/// The real part of `½ (e × conj h) · n`: the mean power through a unit of
/// area.
pub(crate) fn power(e: C3, h: C3, n: V3) -> f64 {
    let h = h.map(|v| v.conj());
    let c = [
        e[1] * h[2] - e[2] * h[1],
        e[2] * h[0] - e[0] * h[2],
        e[0] * h[1] - e[1] * h[0],
    ];
    0.5 * dot(n, c).re
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wave_carries_its_power_along_its_way() {
        let e = [ONE * 2.0, NOTHING, NOTHING];
        let h = [NOTHING, ONE * 0.5, NOTHING];
        assert!((power(e, h, [0.0, 0.0, 1.0]) - 0.5).abs() < 1e-15);
        // A quarter of a turn between them: none on average.
        let h = h.map(|v| v * J);
        assert!(power(e, h, [0.0, 0.0, 1.0]).abs() < 1e-15);
        assert_eq!(cross([0.0, 0.0, 1.0], e), [NOTHING, ONE * 2.0, NOTHING]);
        assert_eq!(along([1.0, 0.0, 0.0], e), [NOTHING; 3]);
    }
}
