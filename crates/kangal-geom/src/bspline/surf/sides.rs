// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sides of a B-spline surface's parameter rectangle, as far as telling
//! at once that a point is not near one (docs/design/surface-fitting.md §5).
//!
//! Every point of a face's boundary is asked whether it lies on a side of the
//! rectangle, thousands of times where a face is measured. A side lies in the
//! boxes of its spans' control points; the surface through hundreds of fillet
//! sections has as many spans. Runs of them are boxed together once.

use super::*;
use std::sync::OnceLock;

/// The boxes of runs of [`RUN`] spans, per direction and end.
#[derive(Clone, Default)]
pub(super) struct Sides(OnceLock<[[Runs; 2]; 2]>);

type Runs = Vec<(DVec3, DVec3)>;

/// Spans boxed together.
const RUN: usize = 24;

impl BsplineSurface {
    /// Whether the side of the parameter rectangle at the low (`end` 0) or
    /// high end of direction `dir` is surely farther from `p` than `within`:
    /// each span of it lies in the box of its own control points, those of
    /// the outermost row (where the knots are clamped; the weights are
    /// positive).
    pub(super) fn side_beyond(&self, dir: usize, end: usize, p: DVec3, within: f64) -> bool {
        let (knots, degree, count) = (&self.knots[dir], self.degree[dir], self.count[dir]);
        let clamped = match end {
            0 => knots[0] == knots[degree],
            _ => knots[count] == knots[count + degree],
        };
        if !clamped {
            return false;
        }
        let beyond =
            |(lo, hi): (DVec3, DVec3)| (lo - p).max(p - hi).max(DVec3::ZERO).length() > within;
        let q = self.degree[1 - dir];
        let spans = self.count[1 - dir] - q;
        let runs = self.cache.sides.0.get_or_init(|| {
            [0, 1].map(|dir| {
                let q = self.degree[1 - dir];
                let spans = self.count[1 - dir] - q;
                [0, 1].map(|end| {
                    (0..spans)
                        .step_by(RUN)
                        .map(|k| self.side_box(dir, end, k, (k + RUN).min(spans) - 1 + q))
                        .collect()
                })
            })
        });
        runs[dir][end].iter().enumerate().all(|(i, &run)| {
            let from = i * RUN;
            beyond(run)
                || (from..(from + RUN).min(spans))
                    .all(|k| beyond(self.side_box(dir, end, k, k + q)))
        })
    }

    /// The box of the control points `first..=last` of a side.
    fn side_box(&self, dir: usize, end: usize, first: usize, last: usize) -> (DVec3, DVec3) {
        let row = if end == 0 { 0 } else { self.count[dir] - 1 };
        let at = |k: usize| match dir {
            0 => self.points[row * self.count[1] + k],
            _ => self.points[k * self.count[1] + row],
        };
        (first + 1..=last)
            .map(at)
            .fold((at(first), at(first)), |(lo, hi), x| (lo.min(x), hi.max(x)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A strip of many spans in waves: the runs say what every span says.
    #[test]
    fn runs_of_spans_say_what_the_spans_say() {
        let n = 130;
        let points: Vec<DVec3> = (0..n)
            .flat_map(|i| {
                let x = i as f64;
                [0.0, 4.0].map(|y| DVec3::new(x, y, 3.0 * (0.2 * x).sin()))
            })
            .collect();
        let inner = (1..n - 3).map(|k| k as f64);
        let last = (n - 3) as f64;
        let along: Vec<f64> = [0.0; 4].into_iter().chain(inner).chain([last; 4]).collect();
        let knots = [along, vec![0.0, 0.0, 1.0, 1.0]];
        let s = BsplineSurface::new([3, 1], knots, [n, 2], points, None).unwrap();
        let mut seen = [0, 0];
        for k in 0..400 {
            let x = 0.33 * k as f64;
            let p = DVec3::new(x, 0.01 * (k % 7) as f64, 3.0 * (0.2 * x).sin());
            for (dir, end) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                for within in [1e-6, 0.05, 3.0] {
                    let q = s.degree[1 - dir];
                    let plain = (0..s.count[1 - dir] - q).all(|k| {
                        let (lo, hi) = s.side_box(dir, end, k, k + q);
                        (lo - p).max(p - hi).max(DVec3::ZERO).length() > within
                    });
                    assert_eq!(s.side_beyond(dir, end, p, within), plain);
                    seen[usize::from(plain)] += 1;
                }
            }
        }
        assert!(seen[0] > 100 && seen[1] > 100, "{seen:?}");
    }
}
