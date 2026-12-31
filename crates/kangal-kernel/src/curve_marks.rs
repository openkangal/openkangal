// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a curvature comb is looked at for (docs/design/gsd-offset-extrapolate-blend.md
//! §5, "Curvature Analysis"): the places where a curve bends most, and those
//! where it turns from bending one way to bending the other. Found on the
//! curve, between the teeth.

use crate::bspline::{comb_sample, CombSample};
use crate::curve::Curve;
use crate::golden::highest;
use glam::DVec3;

/// The marks of a curve.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CurveMarks {
    /// Where it bends more than on both sides, along the curve.
    pub peaks: Vec<CombSample>,
    /// Where it turns over: a point of inflection, or the middle of the
    /// straight stretch between two bends.
    pub turns: Vec<DVec3>,
    /// Where it bends most, its ends among the places; `None`: straight.
    pub most: Option<CombSample>,
}

/// Readings in each piece of a curve, and of a whole one at the least and at
/// the most.
const IN_PIECE: usize = 12;
const LEAST: usize = 96;
const MOST: usize = 4000;
/// A peak stands out by this part of the largest curvature; less is a tremor
/// of a fitted curve.
const STANDS_OUT: f64 = 0.01;
/// Below this part of it a curve is straight.
const STRAIGHT: f64 = 1e-6;
/// Curvatures below this are none (1/mm).
const FLAT: f64 = 1e-12;

/// The marks of `curve` between `t0` and `t1`.
pub fn curve_marks(curve: &Curve, t0: f64, t1: f64) -> CurveMarks {
    if matches!(curve, Curve::Line(_)) || !(t1 > t0) {
        return CurveMarks::default();
    }
    let read = |t: f64| comb_sample(t, [curve.eval(t), curve.d1(t), curve.d2(t)]);
    let samples: Vec<CombSample> = places(curve, t0, t1).into_iter().filter_map(read).collect();
    let bend = |t: f64| read(t).map_or(f64::NEG_INFINITY, |s| s.curvature);
    let largest = samples.iter().map(|s| s.curvature).fold(0.0, f64::max);
    if largest <= FLAT {
        return CurveMarks::default();
    }
    let refined = |k: usize| {
        let (a, b) = (k.saturating_sub(1), (k + 1).min(samples.len() - 1));
        let (t, value) = highest(samples[a].t, samples[b].t, bend);
        let found = read(t).filter(|_| value > samples[k].curvature);
        found.unwrap_or(samples[k])
    };
    let peaks: Vec<CombSample> = tops(&samples, STANDS_OUT * largest)
        .into_iter()
        .map(refined)
        .collect();
    let top = (0..samples.len())
        .max_by(|&a, &b| samples[a].curvature.total_cmp(&samples[b].curvature))
        .map(refined);
    // The peaks are among the candidates: the highest sample need not lie
    // under the highest one.
    let most =
        (peaks.iter().copied().chain(top)).max_by(|a, b| a.curvature.total_cmp(&b.curvature));
    CurveMarks {
        turns: turns(curve, &samples, STRAIGHT * largest),
        peaks,
        most,
    }
}

/// Where the curve is read: evenly in every piece of it.
fn places(curve: &Curve, t0: f64, t1: f64) -> Vec<f64> {
    let breaks = match curve {
        Curve::Bspline(b) => b.breaks(),
        Curve::Spline(s) => s.curve.breaks(),
        _ => Vec::new(),
    };
    let period = curve.period().filter(|_| !breaks.is_empty());
    let turns = period.map_or(vec![0.0], |p| vec![-p, 0.0, p]);
    let mut cuts: Vec<f64> = (turns.iter())
        .flat_map(|turn| breaks.iter().map(move |b| b + turn))
        .filter(|b| *b > t0 && *b < t1)
        .chain([t0, t1])
        .collect();
    cuts.sort_by(f64::total_cmp);
    let slim = 1e-9 * (t1 - t0);
    cuts.dedup_by(|b, a| *b - *a <= slim);
    let pieces = (cuts.len() - 1).max(1);
    let each = IN_PIECE
        .max(LEAST.div_ceil(pieces))
        .min(MOST.div_ceil(pieces));
    let mut out = vec![cuts[0]];
    for w in cuts.windows(2) {
        out.extend((1..=each).map(|k| w[0] + (w[1] - w[0]) * k as f64 / each as f64));
    }
    out
}

/// The samples that stand `by` above what lies on both sides of them; the ends
/// do not count.
fn tops(samples: &[CombSample], by: f64) -> Vec<usize> {
    let value = |k: usize| samples[k].curvature;
    let mut out = Vec::new();
    let (mut best, mut lowest, mut rises) = (0, 0.0, true);
    for k in 1..samples.len() {
        if rises {
            if value(k) > value(best) {
                best = k;
            } else if value(k) < value(best) - by {
                if best > 0 {
                    out.push(best);
                }
                (rises, lowest) = (false, value(k));
            }
        } else if value(k) < lowest {
            lowest = value(k);
        } else if value(k) > lowest + by {
            (rises, best) = (true, k);
        }
    }
    out
}

/// Where the direction it bends to turns over, between samples bent more than
/// `straight`.
fn turns(curve: &Curve, samples: &[CombSample], straight: f64) -> Vec<DVec3> {
    let across = |t: f64| curve.d1(t).cross(curve.d2(t));
    let bent: Vec<&CombSample> = samples.iter().filter(|s| s.curvature > straight).collect();
    let mut out = Vec::new();
    for w in bent.windows(2) {
        let (before, after) = (across(w[0].t), across(w[1].t));
        if before.dot(after) >= 0.0 {
            continue;
        }
        // The last place that bends the first way, and the first one that
        // bends the other: the same one unless it is straight between them.
        let border = |keeps: &dyn Fn(f64) -> bool| {
            let (mut a, mut b) = (w[0].t, w[1].t);
            for _ in 0..50 {
                let t = 0.5 * (a + b);
                *(if keeps(t) { &mut a } else { &mut b }) = t;
            }
            0.5 * (a + b)
        };
        let small = |t: f64| {
            comb_sample(t, [curve.eval(t), curve.d1(t), curve.d2(t)])
                .is_none_or(|s| s.curvature <= FLAT)
        };
        let from = border(&|t| !small(t) && across(t).dot(before) > 0.0);
        let to = border(&|t| small(t) || across(t).dot(before) > 0.0);
        out.push(curve.eval(0.5 * (from + to)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bspline::BsplineCurve;
    use crate::curve::{Circle, Ellipse};
    use std::f64::consts::TAU;

    /// An ellipse bends most at the ends of its long axis: a / b².
    #[test]
    fn the_ends_of_an_ellipse_are_its_peaks() {
        let ellipse = Curve::Ellipse(Ellipse {
            center: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
            a: 20.0,
            b: 10.0,
        });
        // Cut open away from the ends of both axes.
        let marks = curve_marks(&ellipse, 1.0, 1.0 + TAU);
        assert_eq!(marks.peaks.len(), 2);
        for p in &marks.peaks {
            assert!((p.curvature - 0.2).abs() < 1e-12);
            assert!((p.point.x.abs() - 20.0).abs() < 1e-9);
        }
        assert!(marks.turns.is_empty());
        assert!((marks.most.unwrap().curvature - 0.2).abs() < 1e-12);
    }

    #[test]
    fn a_circle_has_a_radius_and_no_marks() {
        let circle = Curve::Circle(Circle {
            center: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
            radius: 4.0,
        });
        let marks = curve_marks(&circle, 0.0, TAU);
        assert!(marks.peaks.is_empty() && marks.turns.is_empty());
        assert!((marks.most.unwrap().curvature - 0.25).abs() < 1e-12);
    }

    /// `y = x³ − 3x` turns over at x = 0, off the middle of its range.
    #[test]
    fn a_cubic_turns_over_where_it_should() {
        // The control values of x³ − 3x over [a, b], by its polar form.
        let (a, b): (f64, f64) = (-2.0, 3.0);
        let form = |r: f64, s: f64, t: f64| r * s * t - (r + s + t);
        let points = [[a, a, a], [a, a, b], [a, b, b], [b, b, b]]
            .map(|[r, s, t]| DVec3::new((r + s + t) / 3.0, form(r, s, t), 0.0));
        let curve = BsplineCurve::bezier(points.to_vec(), None).unwrap();
        let [t0, t1] = curve.domain();
        let marks = curve_marks(&Curve::Bspline(curve.into()), t0, t1);
        assert_eq!(marks.turns.len(), 1);
        assert!(marks.turns[0].length() < 1e-9, "{:?}", marks.turns[0]);
        // It bends most beside its two extremes, at x = -1 and 1.
        assert_eq!(marks.peaks.len(), 2);
    }
}
