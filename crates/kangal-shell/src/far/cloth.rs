// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cloth or foil that folds where it would be pressed
//! (docs/design/shells-and-beams.md, "Bent far"; after Roddeman 1987).
//!
//! Pulled both ways it answers as the material does. Slack, it does not answer.
//! Else it is folded and pulls along one direction only: the folds take a strain
//! across it that leaves no stress there, and the direction is that in which this
//! pull has no shear beside it.

use glam::{DMat3, DVec3};

/// What is left of the stiffness against the directions that do not pull, so that
/// the equations keep an answer.
const LEFT: f64 = 1e-4;
/// Directions tried in half a turn.
const TRIED: usize = 180;
/// Strains below this are rounding.
const NOTHING: f64 = 1e-13;

pub(super) type Three = [[f64; 3]; 3];

pub(super) struct Pull {
    /// `n11, n22, n12`.
    pub pull: [f64; 3],
    pub slope: Three,
}

fn times(c: &Three, e: [f64; 3]) -> [f64; 3] {
    c.map(|row| row[0] * e[0] + row[1] * e[1] + row[2] * e[2])
}

/// `c⁻¹ n`.
pub(super) fn solved(c: &Three, n: [f64; 3]) -> [f64; 3] {
    // Symmetric: rows are columns.
    let own = DMat3::from_cols_array_2d(c);
    (own.inverse() * DVec3::from(n)).to_array()
}

/// The strain that folds across a pull at the angle `v` give.
fn across(v: f64) -> [f64; 3] {
    let (s, c) = v.sin_cos();
    [s * s, c * c, -2.0 * s * c]
}

/// The stress when folds give way across `v`, and the share of the folds.
fn folded(c: &Three, e: [f64; 3], v: f64) -> ([f64; 3], f64) {
    let m = across(v);
    let own = times(c, m);
    let stiff: f64 = m.iter().zip(own).map(|(m, o)| m * o).sum();
    let pressed: f64 = times(c, e).iter().zip(m).map(|(s, m)| s * m).sum();
    let by = (-pressed / stiff).max(0.0);
    (times(c, [0, 1, 2].map(|i| e[i] + by * m[i])), by)
}

/// How the stress grows with the strain while the folds stay without stress across
/// and the pull without shear beside it; `over` is the pull over the share of the
/// folds, by which their direction resists turning.
fn when_folded(c: &Three, v: f64, over: f64) -> Three {
    let (sin, cos) = v.sin_cos();
    let m = across(v);
    // The way `m` changes with the angle.
    let turns = [
        2.0 * sin * cos,
        -2.0 * sin * cos,
        2.0 * (sin * sin - cos * cos),
    ];
    let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let (a, b) = (times(c, m), times(c, turns));
    let (aa, ab, bb) = (dot(m, a), dot(m, b), dot(turns, b) + 2.0 * over);
    let whole = aa * bb - ab * ab;
    let mut out = *c;
    for i in 0..3 {
        for j in 0..3 {
            let both = bb * a[i] * a[j] - ab * (a[i] * b[j] + b[i] * a[j]) + aa * b[i] * b[j];
            out[i][j] -= both / whole;
        }
    }
    out
}

/// The shear beside a pull at the angle `v`.
fn beside(s: [f64; 3], v: f64) -> f64 {
    let (sin, cos) = v.sin_cos();
    (s[1] - s[0]) * sin * cos + s[2] * (cos * cos - sin * sin)
}

/// The pull along `v`.
fn along(s: [f64; 3], v: f64) -> f64 {
    let (sin, cos) = v.sin_cos();
    s[0] * cos * cos + s[1] * sin * sin + 2.0 * s[2] * sin * cos
}

/// The answer to the strain `e` (`e11, e22` and the whole shear) of a cloth that
/// has the stiffness `c` when it is taut.
pub(super) fn pulled(c: &Three, e: [f64; 3]) -> Pull {
    let taut = times(c, e);
    let (middle, half) = (0.5 * (taut[0] + taut[1]), 0.5 * (taut[0] - taut[1]));
    let still = e.iter().all(|e| e.abs() < NOTHING);
    if still || middle - half.hypot(taut[2]) >= 0.0 {
        return Pull {
            pull: taut,
            slope: *c,
        };
    }
    let slack = c.map(|row| row.map(|v| LEFT * v));
    let largest = 0.5 * (e[0] + e[1]) + (0.5 * (e[0] - e[1])).hypot(0.5 * e[2]);
    let none = || Pull {
        pull: times(&slack, e),
        slope: slack,
    };
    if largest <= 0.0 {
        return none();
    }
    let step = std::f64::consts::PI / TRIED as f64;
    let shear = |v: f64| beside(folded(c, e, v).0, v);
    let mut best: Option<(f64, f64)> = None;
    let start = shear(0.0);
    let mut before = start;
    for k in 1..=TRIED {
        let (mut low, mut high) = ((k - 1) as f64 * step, k as f64 * step);
        // Half a turn on it is the first direction again: one that lies on it must
        // not be lost to rounding.
        let now = if k == TRIED { start } else { shear(high) };
        if (before <= 0.0) != (now <= 0.0) {
            let sign = before;
            for _ in 0..60 {
                let mean = 0.5 * (low + high);
                match (shear(mean) <= 0.0) == (sign <= 0.0) {
                    true => low = mean,
                    false => high = mean,
                }
            }
            let v = 0.5 * (low + high);
            let (s, by) = folded(c, e, v);
            let pull = along(s, v);
            // Folds have to be there, and the other root presses.
            if by > 0.0 && best.is_none_or(|b| pull > b.1) {
                best = Some((v, pull));
            }
        }
        before = now;
    }
    let Some((v, pull)) = best.filter(|b| b.1 > 0.0) else {
        return none();
    };
    let (s, by) = folded(c, e, v);
    let mut slope = when_folded(c, v, pull / by);
    for (row, slack) in slope.iter_mut().zip(&slack) {
        row.iter_mut().zip(slack).for_each(|(k, s)| *k += s);
    }
    let rest = times(&slack, e);
    Pull {
        pull: [0, 1, 2].map(|i| s[i] + rest[i]),
        slope,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn even(young: f64, nu: f64) -> Three {
        let by = young / (1.0 - nu * nu);
        [
            [by, nu * by, 0.0],
            [nu * by, by, 0.0],
            [0.0, 0.0, 0.5 * by * (1.0 - nu)],
        ]
    }

    fn near(got: [f64; 3], want: [f64; 3], size: f64) {
        for (g, w) in got.iter().zip(want) {
            // What is left against pressing.
            assert!((g - w).abs() < 3.0 * LEFT * size, "{got:?} {want:?}");
        }
    }

    /// Pulled one way and pressed the other it pulls as a strip: `E e1`.
    #[test]
    fn it_only_pulls() {
        let c = even(210_000.0, 0.3);
        near(
            pulled(&c, [1e-3, -5e-4, 0.0]).pull,
            [210.0, 0.0, 0.0],
            210.0,
        );
        // Pure shear: 105 MPa at 45 degrees.
        near(pulled(&c, [0.0, 0.0, 1e-3]).pull, [52.5; 3], 105.0);
        near(pulled(&c, [-1e-3, -2e-3, 1e-4]).pull, [0.0; 3], 420.0);
        let taut = pulled(&c, [1e-3, 1e-3, 0.0]);
        assert_eq!(taut.slope, c);
        assert!((taut.pull[0] - 300.0).abs() < 1e-9);
    }

    /// A cloth stiffer one way: 10.05468 MPa at 2.43591 degrees.
    #[test]
    fn a_woven_cloth_folds() {
        let by = 1.0 / (1.0 - 0.09 * 0.1);
        let c = [
            [10_000.0 * by, 300.0 * by, 0.0],
            [300.0 * by, 1000.0 * by, 0.0],
            [0.0, 0.0, 500.0],
        ];
        let v = 2.43591f64.to_radians();
        let (s, co) = v.sin_cos();
        let want = [co * co, s * s, s * co].map(|p| 10.05468 * p);
        near(pulled(&c, [1e-3, -2e-3, 1e-3]).pull, want, 10.0);
    }

    /// Against differences: taut, folded and slack, also where the folds turn.
    #[test]
    fn its_stiffness_is_the_slope_of_the_pull() {
        let woven = [
            [10_091.0, 302.7, 0.0],
            [302.7, 1009.1, 0.0],
            [0.0, 0.0, 500.0],
        ];
        for c in [even(210_000.0, 0.3), woven] {
            for e in [
                [1e-3, 8e-4, 2e-4],
                [1e-3, -5e-4, 2e-4],
                [1e-3, -2e-3, 1e-3],
                [-4e-4, 9e-4, -7e-4],
                [-1e-3, -2e-3, 1e-4],
            ] {
                let slope = pulled(&c, e).slope;
                let step = 1e-8;
                for j in 0..3 {
                    let at = |by: f64| {
                        let mut e = e;
                        e[j] += by;
                        pulled(&c, e).pull
                    };
                    let (more, less) = (at(step), at(-step));
                    for i in 0..3 {
                        let want = (more[i] - less[i]) / (2.0 * step);
                        let off = (slope[i][j] - want).abs() / c[0][0];
                        assert!(off < 1e-6, "{e:?} {i} {j}: {} {want}", slope[i][j]);
                    }
                }
            }
        }
    }
}
