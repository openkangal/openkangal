// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is done with tables of scattering parameters: other references,
//! networks one behind the other, fixtures taken out, ports closed and joined,
//! samples held to what they may send out, and what they say of a transistor or
//! along a line. References are real resistances; how waves count for complex
//! ones has two definitions, so they are not taken.
//! After D. M. Pozar, Microwave Engineering, 4th ed., chapter 4; the change of
//! references is derived in `docs/design/waves.md`, "Tables of networks".

mod along;
mod matching;
mod poles;
mod repair;
mod tables;
mod transistor;

pub use along::{along, Along};
pub use matching::{best_over_band, in_two_parts, TwoParts};
pub use poles::{fit, Fit};
pub use repair::{held, largest_out};
pub use tables::{chained, joined, on_common, resampled, taken_out, Taken};
pub use transistor::{Circle, Match, Transistor};

use crate::vector::{NOTHING, ONE};
use crate::Matrix;
use faer::c64;

fn good(all: &[f64]) -> bool {
    all.iter().all(|r| *r > 0.0 && r.is_finite())
}

/// `s` with each port referred to a resistance of `to` instead of `from`,
/// ohm. No impedance is formed: of a through line there is none.
pub fn referred(s: &Matrix, from: &[f64], to: &[f64]) -> Option<Matrix> {
    let n = s.size;
    if from.len() != n || to.len() != n || !good(from) || !good(to) {
        return None;
    }
    let g = |i: usize| (to[i] - from[i]) / (to[i] + from[i]);
    let a = |i: usize| 2.0 * (from[i] * to[i]).sqrt() / (from[i] + to[i]);
    let one = |i: usize, j: usize| if i == j { ONE } else { NOTHING };
    let less = Matrix::of(n, |i, j| s.at(i, j) - one(i, j) * g(i));
    let rest = Matrix::of(n, |i, j| one(i, j) - s.at(i, j) * g(i));
    let out = less.times(&rest.inverse()?);
    Some(Matrix::of(n, |i, j| out.at(i, j) * (a(j) / a(i))))
}

/// From impedances, ohm.
pub fn from_impedances(z: &Matrix, refer: &[f64]) -> Option<Matrix> {
    let n = z.size;
    if refer.len() != n || !good(refer) {
        return None;
    }
    let own = |i: usize, j: usize| z.at(i, j) / (refer[i] * refer[j]).sqrt();
    let one = |i: usize, j: usize| if i == j { ONE } else { NOTHING };
    let less = Matrix::of(n, |i, j| own(i, j) - one(i, j));
    let more = Matrix::of(n, |i, j| own(i, j) + one(i, j));
    // Both have the same vectors.
    more.solve(&less)
}

/// The waves at port 1 from those at port 2; `None` when nothing comes
/// through.
pub(crate) fn chain(s: &Matrix) -> Option<Matrix> {
    let through = s.at(1, 0);
    if s.size != 2 || !(through.norm() > 0.0) {
        return None;
    }
    let det = s.at(0, 0) * s.at(1, 1) - s.at(0, 1) * through;
    let all = [-det, s.at(0, 0), -s.at(1, 1), ONE];
    Some(Matrix::of(2, |i, j| all[2 * i + j] / through))
}

pub(crate) fn unchain(t: &Matrix) -> Option<Matrix> {
    let last = t.at(1, 1);
    if !(last.norm() > 0.0) {
        return None;
    }
    let det = t.at(0, 0) * last - t.at(0, 1) * t.at(1, 0);
    let all = [t.at(0, 1), det, ONE, -t.at(1, 0)];
    Some(Matrix::of(2, |i, j| all[2 * i + j] / last))
}

/// The network behind each other in one.
pub fn in_a_row(a: &Matrix, b: &Matrix) -> Option<Matrix> {
    unchain(&chain(a)?.times(&chain(b)?))
}

fn without(s: &Matrix, gone: &[usize]) -> Vec<usize> {
    (0..s.size).filter(|i| !gone.contains(i)).collect()
}

/// Port `k` ended by what throws back `echo`; the others keep their order.
pub fn closed(s: &Matrix, k: usize, echo: c64) -> Option<Matrix> {
    if s.size < 2 || k >= s.size {
        return None;
    }
    let back = ONE - s.at(k, k) * echo;
    if !(back.norm() > 1e-12) {
        return None;
    }
    let left = without(s, &[k]);
    let of = |i: usize, j: usize| {
        let (i, j) = (left[i], left[j]);
        s.at(i, j) + s.at(i, k) * echo * s.at(k, j) / back
    };
    Some(Matrix::of(left.len(), of))
}

/// Ports `k` and `m` of the same reference joined to each other: both vanish.
pub fn looped(s: &Matrix, k: usize, m: usize) -> Option<Matrix> {
    if s.size < 3 || k >= s.size || m >= s.size || k == m {
        return None;
    }
    let left = without(s, &[k, m]);
    // What goes into one comes out of the other.
    let [ka, kb] = [ONE - s.at(m, k), -s.at(m, m)];
    let [ma, mb] = [-s.at(k, k), ONE - s.at(k, m)];
    let det = ka * mb - kb * ma;
    if !(det.norm() > 1e-12) {
        return None;
    }
    let of = |i: usize, j: usize| {
        let (i, j) = (left[i], left[j]);
        let (first, second) = (s.at(m, j), s.at(k, j));
        let into_k = (first * mb - kb * second) / det;
        let into_m = (ka * second - ma * first) / det;
        s.at(i, j) + s.at(i, k) * into_k + s.at(i, m) * into_m
    };
    Some(Matrix::of(left.len(), of))
}

/// Two networks side by side, as one with the ports of both.
pub fn beside(a: &Matrix, b: &Matrix) -> Matrix {
    let n = a.size;
    Matrix::of(n + b.size, |i, j| match (i < n, j < n) {
        (true, true) => a.at(i, j),
        (false, false) => b.at(i - n, j - n),
        _ => NOTHING,
    })
}

/// A piece of line of impedance `own` and an angle, rad, between two ports of
/// `refer` ohm.
pub fn line(own: f64, angle: f64, refer: f64) -> Matrix {
    let (sin, cos) = angle.sin_cos();
    let (b, c) = (
        c64::new(0.0, own * sin / refer),
        c64::new(0.0, sin * refer / own),
    );
    let all = ONE * (2.0 * cos) + b + c;
    Matrix::of(2, |i, j| {
        if i == j {
            (b - c) / all
        } else {
            ONE * 2.0 / all
        }
    })
}

#[cfg(test)]
#[path = "../network_tests.rs"]
mod tests;
