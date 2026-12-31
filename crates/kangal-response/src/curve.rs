// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values by a table: over time or frequency.

use crate::ResponseError;

/// How a table is read between its points.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Interpolation {
    #[default]
    Linear,
    /// Straight in a diagram with logarithmic axes, as test spectra are
    /// drawn. All values must be above zero.
    Log,
}

/// A table of points by rising `x`. Two points at the same `x` make a jump.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    points: Vec<[f64; 2]>,
    interpolation: Interpolation,
}

impl Curve {
    pub fn new(
        points: Vec<[f64; 2]>,
        interpolation: Interpolation,
    ) -> Result<Curve, ResponseError> {
        let finite = |p: &[f64; 2]| p.iter().all(|v| v.is_finite());
        if points.is_empty() || !points.iter().all(finite) {
            return Err(ResponseError::BadValue("a table without usable points"));
        }
        if points.windows(2).any(|w| w[1][0] < w[0][0]) {
            return Err(ResponseError::BadValue("a table whose first column falls"));
        }
        let positive = |p: &[f64; 2]| p[0] > 0.0 && p[1] > 0.0;
        if interpolation == Interpolation::Log && !points.iter().all(positive) {
            return Err(ResponseError::BadValue(
                "a value of zero or less in a table with logarithmic axes",
            ));
        }
        Ok(Curve {
            points,
            interpolation,
        })
    }

    /// The same value everywhere.
    pub fn constant(value: f64) -> Curve {
        Curve {
            points: vec![[0.0, value]],
            interpolation: Interpolation::Linear,
        }
    }

    pub fn points(&self) -> &[[f64; 2]] {
        &self.points
    }

    /// Does it jump at `x`? Asked of the points themselves: the value read at the end
    /// of a piece differs from its point by rounding.
    pub fn jumps_at(&self, x: f64) -> bool {
        let from = self.points.partition_point(|p| p[0] < x);
        let to = self.points.partition_point(|p| p[0] <= x);
        to > from + 1 && self.points[from][1] != self.points[to - 1][1]
    }

    /// The first and the last `x`.
    pub fn range(&self) -> [f64; 2] {
        [self.points[0][0], self.points[self.points.len() - 1][0]]
    }

    /// The value at `x`; before and after the table that of its ends. At a
    /// jump the value after it.
    pub fn at(&self, x: f64) -> f64 {
        self.read(self.points.partition_point(|p| p[0] <= x), x)
    }

    /// The same, at a jump the value before it.
    pub fn before(&self, x: f64) -> f64 {
        self.read(self.points.partition_point(|p| p[0] < x), x)
    }

    /// The value at `x` in the piece that ends at point `next`.
    fn read(&self, next: usize, x: f64) -> f64 {
        let Some(from) = next.checked_sub(1).map(|i| self.points[i]) else {
            return self.points[0][1];
        };
        let Some(to) = self.points.get(next) else {
            return from[1];
        };
        match self.interpolation {
            Interpolation::Linear => {
                let part = (x - from[0]) / (to[0] - from[0]);
                from[1] + part * (to[1] - from[1])
            }
            Interpolation::Log => {
                let part = (x / from[0]).ln() / (to[0] / from[0]).ln();
                from[1] * (part * (to[1] / from[1]).ln()).exp()
            }
        }
    }

    pub(crate) fn is_never_negative(&self) -> bool {
        self.points.iter().all(|p| p[1] >= 0.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `0.5 + (-0.2 - 0.5)` is not -0.2 to the last digit, and yet no jump.
    #[test]
    fn only_two_points_in_one_place_are_a_jump() {
        let of = |points: &[[f64; 2]]| Curve::new(points.to_vec(), Default::default()).unwrap();
        let way = of(&[[0.0, 0.0], [1.3e-4, 0.5], [2.9e-4, -0.2]]);
        assert!(way.points().iter().all(|p| !way.jumps_at(p[0])));
        let steps = of(&[[0.0, 0.0], [0.0, 1.0], [2.0, 1.0], [2.0, 1.0], [3.0, 4.0]]);
        let jumps = [0.0, 1.0, 2.0, 3.0, 4.0].map(|x| steps.jumps_at(x));
        assert_eq!(jumps, [true, false, false, false, false]);
    }
}
