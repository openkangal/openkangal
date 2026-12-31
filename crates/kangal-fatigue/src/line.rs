// SPDX-License-Identifier: AGPL-3.0-or-later
//! An S-N curve in logarithms: cycles of a stress and stress of a life.

use crate::curve::{Below, SnCurve};

/// A checked curve in logarithms, ready to be asked often.
#[derive(Clone, Debug)]
pub(crate) struct Line {
    /// `[ln cycles, ln amplitude]`.
    points: Vec<[f64; 2]>,
    /// Slope `d ln N / d ln S` above the first point, negative.
    above: f64,
    /// The same below the last point; `None`: no damage there.
    below: Option<f64>,
}

impl Line {
    /// `curve` must have passed its check.
    pub fn new(curve: &SnCurve, below: Below) -> Line {
        let points: Vec<[f64; 2]> = (curve.points.iter())
            .map(|p| [p[0].ln(), p[1].ln()])
            .collect();
        let slopes: Vec<f64> = (points.windows(2))
            .filter(|w| w[1][1] < w[0][1])
            .map(|w| (w[1][0] - w[0][0]) / (w[1][1] - w[0][1]))
            .collect();
        let (first, last) = (slopes[0], slopes[slopes.len() - 1]);
        let below = match below {
            Below::NoDamage => None,
            Below::AsCurve if curve.limit => None,
            Below::AsCurve | Below::SameSlope => Some(last),
            Below::Flatter => Some(2.0 * last + 1.0),
        };
        Line {
            points,
            above: first,
            below,
        }
    }

    fn last(&self) -> [f64; 2] {
        self.points[self.points.len() - 1]
    }

    /// Cycles to failure under `amplitude`; infinite below a limit.
    pub fn cycles(&self, amplitude: f64) -> f64 {
        if amplitude <= 0.0 {
            return f64::INFINITY;
        }
        let s = amplitude.ln();
        let (first, last) = (self.points[0], self.last());
        if s > first[1] {
            return (first[0] + self.above * (s - first[1])).exp();
        }
        // A stress on the limit itself fails after the cycles of its point;
        // rounding must not decide that.
        if s < last[1] - 1e-12 {
            return (self.below).map_or(f64::INFINITY, |k| (last[0] + k * (s - last[1])).exp());
        }
        let i = (self.points.iter())
            .position(|p| p[1] <= s)
            .unwrap_or(self.points.len() - 1);
        if i == 0 || self.points[i][1] == s {
            return self.points[i][0].exp();
        }
        let (a, b) = (self.points[i - 1], self.points[i]);
        (a[0] + (b[0] - a[0]) * (s - a[1]) / (b[1] - a[1])).exp()
    }

    /// The amplitude that fails after `cycles`; past an endurance limit the
    /// limit.
    pub fn amplitude(&self, cycles: f64) -> f64 {
        let n = cycles.ln();
        let (first, last) = (self.points[0], self.last());
        if n < first[0] {
            return (first[1] + (n - first[0]) / self.above).exp();
        }
        if n >= last[0] {
            return (self.below)
                .map_or(last[1], |k| last[1] + (n - last[0]) / k)
                .exp();
        }
        let i = self.points.partition_point(|p| p[0] <= n);
        let (a, b) = (self.points[i - 1], self.points[i]);
        (a[1] + (b[1] - a[1]) * (n - a[0]) / (b[0] - a[0])).exp()
    }

    /// The cycles of the first point.
    pub fn first(&self) -> f64 {
        self.points[0][0].exp()
    }

    /// The stress of the first point: above it the curve is a guess.
    pub fn top(&self) -> f64 {
        self.points[0][1].exp()
    }
}
