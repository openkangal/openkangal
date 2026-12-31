// SPDX-License-Identifier: AGPL-3.0-or-later
//! The radius law of a variable radius fillet (docs/design/fillet-variable.md).
//!
//! The radius is given at points along the chain (its end vertices and
//! any number of points between) and varies with the arc length between
//! them. Each span is a quintic Hermite polynomial: its value, slope and
//! second derivative at both ends fix it, so the law is continuous with
//! its slope (and, where both neighbours agree, its curvature).
//!
//! Measured against reference values (the cases `du1_*` of
//! `kangal-commands/tests/reference_values`):
//! - **Cubic** between two radii is the quintic smooth step (no slope and
//!   no second derivative at either end); at a point between, the slope is
//!   twice the harmonic mean of the two neighbouring spans' mean slopes.
//! - **Linear** between two radii is a straight line; at a point between,
//!   the slope is the harmonic mean of the neighbouring mean slopes, and
//!   at the chain's ends the span's own mean slope.
//!
//! The second derivatives at points between come from the cubic Hermite
//! spans either side (their harmonic mean; at a linear law's ends three
//! quarters of the span's): the rule behind the reference values is not
//! known, and this one keeps the removed volume within 0.3 % of them in
//! the measured cases.
//! Where the radius rises on one side and falls on the other the slope
//! and the second derivative there are zero.

/// How the radius varies between its points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LawKind {
    /// Smoothly: no slope at the chain's ends (the default).
    #[default]
    Cubic,
    /// Linearly between two points; with points between, smoothed there.
    Linear,
}

/// The radius as a function of the arc length along a chain.
#[derive(Clone, Debug)]
pub(crate) struct RadiusLaw {
    /// Arc lengths of the points, ascending.
    at: Vec<f64>,
    /// Radius, slope and second derivative at each point.
    r: Vec<f64>,
    m: Vec<f64>,
    a: Vec<f64>,
    /// The chain's length when it is closed (the law repeats after it).
    period: Option<f64>,
}

/// The harmonic mean of two values of the same sign; zero otherwise.
fn harmonic(x: f64, y: f64) -> f64 {
    if x * y <= 0.0 {
        0.0
    } else {
        2.0 * x * y / (x + y)
    }
}

impl RadiusLaw {
    /// The law through `points` (arc length, radius). Open chains (`period`
    /// `None`) need a point at each end; closed ones at least one point.
    /// The points are sorted; two at the same arc length keep the first.
    pub(crate) fn new(
        points: &[(f64, f64)],
        kind: LawKind,
        period: Option<f64>,
    ) -> Option<RadiusLaw> {
        let mut pts: Vec<(f64, f64)> = points.to_vec();
        if let Some(p) = period {
            for x in &mut pts {
                x.0 = x.0.rem_euclid(p);
            }
        }
        pts.sort_by(|x, y| x.0.total_cmp(&y.0));
        pts.dedup_by(|x, y| (x.0 - y.0).abs() <= 1e-9);
        if pts.is_empty() || pts.iter().any(|x| !(x.1.is_finite() && x.1 > 0.0)) {
            return None;
        }
        let n = pts.len();
        let at: Vec<f64> = pts.iter().map(|x| x.0).collect();
        let r: Vec<f64> = pts.iter().map(|x| x.1).collect();
        if period.is_none() && n < 2 {
            return None;
        }
        if n == 1 {
            return Some(RadiusLaw {
                at,
                r,
                m: vec![0.0],
                a: vec![0.0],
                period,
            });
        }
        // Spans: i from point i to point i + 1 (closed: the last one wraps).
        let spans = if period.is_some() { n } else { n - 1 };
        let len = |i: usize| -> f64 {
            if i + 1 < n {
                at[i + 1] - at[i]
            } else {
                at[0] + period.unwrap_or(0.0) - at[i]
            }
        };
        let rise = |i: usize| r[(i + 1) % n] - r[i];
        let h: Vec<f64> = (0..spans).map(len).collect();
        if h.iter().any(|&x| x <= 1e-9) {
            return None;
        }
        let d: Vec<f64> = (0..spans).map(|i| rise(i) / h[i]).collect();
        // Slopes.
        let mut m = vec![0.0; n];
        for (i, mi) in m.iter_mut().enumerate() {
            let before = if i > 0 {
                Some(i - 1)
            } else if period.is_some() {
                Some(spans - 1)
            } else {
                None
            };
            let after = (i < spans).then_some(i);
            *mi = match (before, after) {
                (Some(b), Some(f)) => {
                    let hm = harmonic(d[b], d[f]);
                    match kind {
                        LawKind::Cubic => 2.0 * hm,
                        LawKind::Linear => hm,
                    }
                }
                (None, Some(f)) => match kind {
                    LawKind::Cubic => 0.0,
                    LawKind::Linear => d[f],
                },
                (Some(b), None) => match kind {
                    LawKind::Cubic => 0.0,
                    LawKind::Linear => d[b],
                },
                (None, None) => 0.0,
            };
        }
        // Second derivatives of the cubic Hermite spans at their ends.
        let start2 = |i: usize| (6.0 * d[i] - 4.0 * m[i] - 2.0 * m[(i + 1) % n]) / h[i];
        let end2 = |i: usize| (-6.0 * d[i] + 2.0 * m[i] + 4.0 * m[(i + 1) % n]) / h[i];
        let mut a = vec![0.0; n];
        for (i, ai) in a.iter_mut().enumerate() {
            let before = if i > 0 {
                Some(i - 1)
            } else if period.is_some() {
                Some(spans - 1)
            } else {
                None
            };
            let after = (i < spans).then_some(i);
            *ai = match (before, after) {
                (Some(b), Some(f)) => harmonic(end2(b), start2(f)),
                (None, Some(f)) => match kind {
                    LawKind::Cubic => 0.0,
                    LawKind::Linear => 0.75 * start2(f),
                },
                (Some(b), None) => match kind {
                    LawKind::Cubic => 0.0,
                    LawKind::Linear => 0.75 * end2(b),
                },
                (None, None) => 0.0,
            };
        }
        Some(RadiusLaw {
            at,
            r,
            m,
            a,
            period,
        })
    }

    /// The radius at arc length `s` (clamped to the ends of an open chain).
    pub(crate) fn radius(&self, s: f64) -> f64 {
        let n = self.at.len();
        if n == 1 {
            return self.r[0];
        }
        let (i, j, x0, h) = match self.period {
            Some(p) => {
                let s = s.rem_euclid(p);
                match self.at.iter().rposition(|&x| x <= s) {
                    Some(i) if i + 1 < n => (i, i + 1, self.at[i], self.at[i + 1] - self.at[i]),
                    Some(i) => (i, 0, self.at[i], self.at[0] + p - self.at[i]),
                    // Before the first point: on the wrapping span.
                    None => (
                        n - 1,
                        0,
                        self.at[n - 1] - p,
                        self.at[0] + p - self.at[n - 1],
                    ),
                }
            }
            None => {
                let s = s.clamp(self.at[0], self.at[n - 1]);
                let i = self.at[..n - 1].iter().rposition(|&x| x <= s).unwrap_or(0);
                (i, i + 1, self.at[i], self.at[i + 1] - self.at[i])
            }
        };
        let t = match self.period {
            Some(p) => ((s - x0).rem_euclid(p) / h).clamp(0.0, 1.0),
            None => ((s.clamp(self.at[0], self.at[n - 1]) - x0) / h).clamp(0.0, 1.0),
        };
        let (t2, t3) = (t * t, t * t * t);
        let (t4, t5) = (t3 * t, t3 * t2);
        let h00 = 1.0 - 10.0 * t3 + 15.0 * t4 - 6.0 * t5;
        let h10 = t - 6.0 * t3 + 8.0 * t4 - 3.0 * t5;
        let h20 = 0.5 * t2 - 1.5 * t3 + 1.5 * t4 - 0.5 * t5;
        let h01 = 10.0 * t3 - 15.0 * t4 + 6.0 * t5;
        let h11 = -4.0 * t3 + 7.0 * t4 - 3.0 * t5;
        let h21 = 0.5 * t3 - t4 + 0.5 * t5;
        self.r[i] * h00
            + self.m[i] * h * h10
            + self.a[i] * h * h * h20
            + self.r[j] * h01
            + self.m[j] * h * h11
            + self.a[j] * h * h * h21
    }

    /// The smallest and largest radius (sampled).
    #[allow(dead_code)]
    pub(crate) fn range(&self) -> (f64, f64) {
        let (lo, hi) = match self.period {
            Some(p) => (0.0, p),
            None => (self.at[0], self.at[self.at.len() - 1]),
        };
        (0..=512).fold((f64::INFINITY, 0.0_f64), |(a, b), i| {
            let r = self.radius(lo + (hi - lo) * i as f64 / 512.0);
            (a.min(r), b.max(r))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// ∫ r² ds over an open law: the material a fillet of a right-angled
    /// straight edge removes is (1 − π/4) times it.
    fn square_integral(law: &RadiusLaw, len: f64) -> f64 {
        let n = 20_000;
        (0..n)
            .map(|i| {
                let r = law.radius((i as f64 + 0.5) / n as f64 * len);
                r * r
            })
            .sum::<f64>()
            * len
            / n as f64
    }

    /// The block 60 × 40 × 20 of the reference cases, its vertical edge filleted
    /// from 3 (bottom) to 8 (top): the reference volumes.
    fn removed(volume: f64) -> f64 {
        (48_000.0 - volume) / (1.0 - std::f64::consts::FRAC_PI_4)
    }

    #[test]
    fn two_radii_are_as_measured_linear_and_cubic() {
        let lin = RadiusLaw::new(&[(0.0, 3.0), (20.0, 8.0)], LawKind::Linear, None).unwrap();
        let cub = RadiusLaw::new(&[(20.0, 8.0), (0.0, 3.0)], LawKind::Cubic, None).unwrap();
        assert!((lin.radius(5.0) - 4.25).abs() < 1e-12);
        assert!((cub.radius(10.0) - 5.5).abs() < 1e-12);
        // du1_variable_linear and q10b_step_variable_fillet.
        let rel = |a: f64, b: f64| (a - b).abs() / b;
        assert!(rel(square_integral(&lin, 20.0), removed(47_861.222_958_954_6)) < 1e-4);
        assert!(rel(square_integral(&cub, 20.0), removed(47_854.952_088_175_6)) < 1e-4);
    }

    #[test]
    fn a_point_between_stays_near_the_reference() {
        let rel = |a: f64, b: f64| (a - b).abs() / b;
        for (kind, mid, reference) in [
            (LawKind::Linear, (10.0, 4.0), 47_899.657_661_400_1),
            (LawKind::Cubic, (10.0, 4.0), 47_885.551_905_143),
            (LawKind::Cubic, (5.0, 6.0), 47_799.027_098_265_9),
        ] {
            let law = RadiusLaw::new(&[(0.0, 3.0), mid, (20.0, 8.0)], kind, None).unwrap();
            assert!((law.radius(mid.0) - mid.1).abs() < 1e-12);
            let got = square_integral(&law, 20.0);
            assert!(
                rel(got, removed(reference)) < 4e-3,
                "{kind:?} {mid:?}: {got} vs {}",
                removed(reference)
            );
        }
    }

    #[test]
    fn a_closed_law_repeats_and_one_point_is_constant() {
        let one = RadiusLaw::new(&[(3.0, 2.0)], LawKind::Cubic, Some(10.0)).unwrap();
        assert_eq!(one.radius(7.0), 2.0);
        let two = RadiusLaw::new(&[(0.0, 2.0), (5.0, 4.0)], LawKind::Cubic, Some(10.0)).unwrap();
        for s in [0.0, 1.0, 2.5, 5.0, 7.5, 9.99] {
            assert!((two.radius(s) - two.radius(s + 10.0)).abs() < 1e-12);
            assert!(
                (two.radius(s) - two.radius(10.0 - s)).abs() < 1e-9,
                "symmetric at {s}"
            );
        }
        assert!((two.radius(5.0) - 4.0).abs() < 1e-12);
        let (lo, hi) = two.range();
        assert!((lo - 2.0).abs() < 1e-9 && (hi - 4.0).abs() < 1e-9);
        assert!(RadiusLaw::new(&[(0.0, 2.0)], LawKind::Cubic, None).is_none());
        assert!(RadiusLaw::new(&[(0.0, 2.0), (1.0, -1.0)], LawKind::Cubic, None).is_none());
    }
}
