// SPDX-License-Identifier: AGPL-3.0-or-later
//! A skin that does not swing past its sections ([`super::SkinSpec::held`]):
//! between two sections a cubic whose direction at each is held by both
//! neighbours, so tangent all along but bent anew at the sections.
//!
//! The direction at a section is the travel there (the way all points go
//! together) and, beside it, the harmonic mean of the ways before and after:
//! never more than twice the smaller of them, and none where they go against
//! each other.

use glam::DVec3;

/// The slopes of every control column (a point per section) at every section,
/// whose parameters are `v`: three sections or more.
pub(super) fn slopes(columns: &[Vec<DVec3>], v: &[f64]) -> Vec<Vec<DVec3>> {
    let n = v.len();
    let ways: Vec<Vec<DVec3>> = columns
        .iter()
        .map(|c| {
            (1..n)
                .map(|k| (c[k] - c[k - 1]) / (v[k] - v[k - 1]))
                .collect()
        })
        .collect();
    let travel: Vec<DVec3> = (0..n)
        .map(|k| {
            let both = |w: &Vec<DVec3>| w[k.saturating_sub(1)] + w[k.min(n - 2)];
            let sum: DVec3 = ways.iter().map(both).sum();
            sum.normalize_or_zero()
        })
        .collect();
    ways.iter()
        .map(|w| {
            let inner = |k: usize| {
                let (a, b, t) = (w[k - 1], w[k], travel[k]);
                let (along_a, along_b) = (a.dot(t), b.dot(t));
                t * mean(along_a, along_b) + mean3(a - t * along_a, b - t * along_b)
            };
            let mut at: Vec<DVec3> = (0..n)
                .map(|k| {
                    if k == 0 || k == n - 1 {
                        DVec3::ZERO
                    } else {
                        inner(k)
                    }
                })
                .collect();
            // Free at the ends: no bend there.
            at[0] = 1.5 * w[0] - 0.5 * at[1];
            at[n - 1] = 1.5 * w[n - 2] - 0.5 * at[n - 2];
            at
        })
        .collect()
}

/// The harmonic mean of two slopes of one sign, else none.
pub(super) fn mean(a: f64, b: f64) -> f64 {
    if a * b > 0.0 {
        2.0 * a * b / (a + b)
    } else {
        0.0
    }
}

/// The same of vectors: 0 where they are opposite or one is none.
fn mean3(a: DVec3, b: DVec3) -> DVec3 {
    let (la, lb) = (a.length(), b.length());
    if la + lb > 0.0 {
        (a * lb + b * la) / (la + lb)
    } else {
        DVec3::ZERO
    }
}

/// The knots of the cubics between the parameters `v`.
pub(super) fn knots(v: &[f64]) -> Vec<f64> {
    let n = v.len();
    let mut out = vec![v[0]; 4];
    for &x in &v[1..n - 1] {
        out.extend([x, x]);
    }
    out.extend([v[n - 1]; 4]);
    out
}

/// The control points of the cubics through `values` with the derivatives
/// `d` at the parameters `v`.
pub(super) fn controls(values: &[[f64; 4]], d: &[[f64; 4]], v: &[f64]) -> Vec<[f64; 4]> {
    let n = v.len();
    let beside = |k: usize, h: f64| std::array::from_fn(|i| values[k][i] + d[k][i] * h / 3.0);
    let mut out = vec![values[0]];
    for k in 1..n {
        let h = v[k] - v[k - 1];
        out.push(beside(k - 1, h));
        out.push(beside(k, -h));
    }
    out.push(values[n - 1]);
    out
}

#[cfg(test)]
mod tests {
    use super::super::*;
    use crate::bspline::Bspline;
    use std::f64::consts::TAU;

    /// A wide ring, then narrow ones: the free skin swings through the axis,
    /// the held one stays between the sections it runs between.
    #[test]
    fn a_held_skin_stays_between_its_sections() {
        let rings = [(0.0, 30.0), (90.0, 45.0), (110.0, 12.0), (200.0, 10.0)];
        let sections: Vec<Section> = rings
            .iter()
            .map(|&(z, r)| {
                let c = DVec3::Z * z;
                let ring = Bspline::circle_arc(c, DVec3::X, DVec3::Y, r, 0.0, TAU);
                Section::new(vec![ring.unwrap()])
            })
            .collect();
        let lowest = |held: bool| {
            let spec = SkinSpec {
                held,
                ..SkinSpec::default()
            };
            let made = skin(&sections, &spec).unwrap();
            for (k, &(z, r)) in rings.iter().enumerate() {
                let p = made.surface.eval(glam::DVec2::new(0.3, made.sections[k]));
                assert!((p.x.hypot(p.y) - r).abs() < 1e-9 && (p.z - z).abs() < 1e-9);
            }
            (0..=400)
                .map(|k| {
                    let p = made.surface.eval(glam::DVec2::new(0.0, k as f64 / 400.0));
                    p.x * sections[0].segments[0].start().x.signum()
                })
                .fold(f64::INFINITY, f64::min)
        };
        assert!(lowest(false) < 9.0, "{}", lowest(false));
        assert!(lowest(true) > 9.99, "{}", lowest(true));
    }
}
