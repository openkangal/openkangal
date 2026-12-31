// SPDX-License-Identifier: AGPL-3.0-or-later
//! Polynomials by their numbers, the constant one first.

use crate::vector::{NOTHING, ONE};
use faer::c64;
use std::f64::consts::TAU;

pub(super) fn value(p: &[c64], x: c64) -> c64 {
    p.iter().rev().fold(NOTHING, |sum, c| sum * x + c)
}

pub(super) fn slope(p: &[c64]) -> Vec<c64> {
    let each = p.iter().enumerate().skip(1);
    each.map(|(i, c)| c * i as f64).collect()
}

pub(super) fn times(a: &[c64], b: &[c64]) -> Vec<c64> {
    let mut out = vec![NOTHING; a.len() + b.len() - 1];
    for (i, a) in a.iter().enumerate() {
        for (j, b) in b.iter().enumerate() {
            out[i + j] += a * b;
        }
    }
    out
}

/// `a + f b`.
pub(super) fn plus(a: &[c64], f: c64, b: &[c64]) -> Vec<c64> {
    let at = |p: &[c64], i: usize| p.get(i).copied().unwrap_or(NOTHING);
    (0..a.len().max(b.len()))
        .map(|i| at(a, i) + f * at(b, i))
        .collect()
}

pub(super) fn of_roots(roots: &[c64]) -> Vec<c64> {
    roots.iter().fold(vec![ONE], |p, r| times(&p, &[-*r, ONE]))
}

/// All at once (O. Aberth, Math. Comput. 27 (1973) 339). Roots that fall
/// together come out less exact.
pub(super) fn roots(p: &[c64]) -> Vec<c64> {
    let Some(n) = p.iter().rposition(|c| c.norm() > 0.0) else {
        return Vec::new();
    };
    let p = &p[..=n];
    let most = p[..n].iter().map(|c| (c / p[n]).norm());
    // No root is further out than this.
    let bound = (1..=n)
        .zip(most.rev())
        .map(|(k, c)| c.powf(1.0 / k as f64))
        .fold(0.0, kangal_field::larger);
    if n == 0 || bound == 0.0 {
        return vec![NOTHING; n];
    }
    let d = slope(p);
    let begin = |i: usize| c64::from_polar(bound, TAU * i as f64 / n as f64 + 0.4);
    let mut at: Vec<c64> = (0..n).map(begin).collect();
    for _ in 0..500 {
        let mut most = 0.0f64;
        for i in 0..n {
            let v = value(p, at[i]);
            if v.norm() == 0.0 {
                continue;
            }
            let newton = v / value(&d, at[i]);
            let others = (0..n).filter(|j| *j != i);
            let push = others.fold(NOTHING, |s, j| s + ONE / (at[i] - at[j]));
            let step = newton / (ONE - newton * push);
            if step.re.is_finite() && step.im.is_finite() {
                at[i] -= step;
                most = kangal_field::larger(most, step.norm());
            }
        }
        if most < 1e-15 * bound {
            break;
        }
    }
    at
}
