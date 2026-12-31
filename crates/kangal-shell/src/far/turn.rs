// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turns of any size as vectors, and how their vectors change with spins
//! (docs/design/shells-and-beams.md, "Bent far").

use glam::{DMat3, DQuat, DVec3};

/// `v × ·` as a matrix.
pub(super) fn skew(v: DVec3) -> DMat3 {
    DMat3::from_cols(
        DVec3::new(0.0, v.z, -v.y),
        DVec3::new(-v.z, 0.0, v.x),
        DVec3::new(v.y, -v.x, 0.0),
    )
}

/// `a bᵀ`.
fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}

/// The vector of a turn, shorter than half a turn, also of tiny ones.
pub(super) fn vector(q: DQuat) -> DVec3 {
    let q = if q.w < 0.0 { -q } else { q };
    let v = DVec3::new(q.x, q.y, q.z);
    let sin = v.length();
    if sin < 1e-6 {
        // `2 asin(s) / s`.
        return v * (2.0 + sin * sin / 3.0);
    }
    v * (2.0 * sin.atan2(q.w) / sin)
}

/// The turn of a vector.
pub(super) fn turn(v: DVec3) -> DQuat {
    let half = 0.5 * v.length();
    let by = if half < 1e-6 {
        0.5 - half * half / 12.0
    } else {
        0.5 * half.sin() / half
    };
    let s = v * by;
    DQuat::from_xyzw(s.x, s.y, s.z, half.cos()).normalize()
}

/// `(1 - q/2 cot(q/2)) / q²` and its slope over `q`, over `q`.
fn parts(q: f64) -> [f64; 2] {
    let eta = if q < 0.01 {
        1.0 / 12.0 + q * q / 720.0
    } else {
        let half = 0.5 * q;
        (1.0 - half * half.cos() / half.sin()) / (q * q)
    };
    // The long form is a difference of numbers alike to `q⁶`: only for turns that
    // leave it digits.
    let mu = if q < 0.5 {
        let s = q * q;
        let last = 1.0 / 5_987_520.0 + s * 691.0 / 130_767_436_800.0;
        1.0 / 360.0 + s * (1.0 / 7560.0 + s * (1.0 / 201_600.0 + s * last))
    } else {
        let below = 4.0 * q.powi(4) * (0.5 * q).sin().powi(2);
        (q * q + 4.0 * q.cos() + q * q.sin() - 4.0) / below
    };
    [eta, mu]
}

/// The change of the vector `t` of a turn with a spin.
pub(super) fn from_spin(t: DVec3) -> DMat3 {
    let s = skew(t);
    DMat3::IDENTITY - s * 0.5 + s * s * parts(t.length())[0]
}

/// The change of `from_spin(t)ᵀ m` with a spin, for a moment `m` that stays.
pub(super) fn of_moment(t: DVec3, m: DVec3) -> DMat3 {
    let [eta, mu] = parts(t.length());
    let s = skew(t);
    let first = DMat3::IDENTITY * t.dot(m) + outer(t, m) - outer(m, t) * 2.0;
    (first * eta + s * s * outer(m, t) * mu - skew(m) * 0.5) * from_spin(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vectors_and_turns_go_both_ways() {
        for size in [1e-12, 1e-7, 1e-3, 1.0, 3.0] {
            let v = DVec3::new(0.6, -0.48, 0.64) * size;
            let back = vector(turn(v));
            assert!((back - v).length() < 1e-14 * size.max(1e-2), "{size}");
        }
    }

    /// Against differences.
    #[test]
    fn slopes_of_a_turn() {
        let (t, m) = (DVec3::new(0.7, -0.4, 1.1), DVec3::new(3.0, 1.0, -2.0));
        let step = 1e-6;
        let at = |k: usize, by: f64| vector(turn(DVec3::AXES[k] * by) * turn(t));
        let (h, l) = (from_spin(t), of_moment(t, m));
        for k in 0..3 {
            let slope = (at(k, step) - at(k, -step)) / (2.0 * step);
            assert!((slope - h.col(k)).length() < 1e-8, "{k}");
            let of = |t: DVec3| from_spin(t).transpose() * m;
            let slope = (of(at(k, step)) - of(at(k, -step))) / (2.0 * step);
            assert!(
                (slope - l.col(k)).length() < 1e-7,
                "{k} {slope} {}",
                l.col(k)
            );
        }
        // The short forms go over into the long ones.
        for (q, k) in [(0.01, 0), (0.5, 1)] {
            let [a, b] = [q - 1e-9, q + 1e-9].map(|q| parts(q)[k]);
            assert!((a / b - 1.0).abs() < 1e-8, "{a} {b}");
        }
    }
}
