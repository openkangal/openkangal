// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values over the charge of a cell, and over charge and temperature.

/// Straight between its points, the first value before and the last behind
/// them.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    points: Vec<[f64; 2]>,
}

impl Curve {
    /// `None` unless there is a point and the first numbers rise.
    pub fn new(points: Vec<[f64; 2]>) -> Option<Curve> {
        let finite = points.iter().flatten().all(|v| v.is_finite());
        let rises = points.windows(2).all(|w| w[0][0] < w[1][0]);
        (finite && rises && !points.is_empty()).then_some(Curve { points })
    }

    pub fn constant(v: f64) -> Curve {
        Curve {
            points: vec![[0.0, v]],
        }
    }

    pub fn points(&self) -> &[[f64; 2]] {
        &self.points
    }

    pub fn at(&self, x: f64) -> f64 {
        let p = &self.points;
        let next = p.partition_point(|q| q[0] <= x);
        match next {
            0 => p[0][1],
            n if n == p.len() => p[n - 1][1],
            n => {
                let ([x0, a], [x1, b]) = (p[n - 1], p[n]);
                a + (b - a) * (x - x0) / (x1 - x0)
            }
        }
    }

    /// How steep it is at `x`; 0 outside its points.
    pub fn slope(&self, x: f64) -> f64 {
        let p = &self.points;
        let next = p.partition_point(|q| q[0] <= x);
        // At the last point the piece before it counts.
        let n = if next == p.len() && p.len() > 1 && x <= p[p.len() - 1][0] {
            next - 1
        } else {
            next
        };
        if n == 0 || n == p.len() {
            return 0.0;
        }
        (p[n][1] - p[n - 1][1]) / (p[n][0] - p[n - 1][0])
    }

    /// The area under it from `a` to `b`.
    pub fn sum(&self, a: f64, b: f64) -> f64 {
        if b < a {
            return -self.sum(b, a);
        }
        let mut cuts = vec![a];
        cuts.extend(
            self.points
                .iter()
                .map(|p| p[0])
                .filter(|x| *x > a && *x < b),
        );
        cuts.push(b);
        let piece = |w: &[f64]| 0.5 * (self.at(w[0]) + self.at(w[1])) * (w[1] - w[0]);
        cuts.windows(2).map(piece).sum()
    }

    fn all(&self, holds: impl Fn(f64) -> bool) -> bool {
        self.points.iter().all(|p| holds(p[1]))
    }
}

/// A curve over the charge at each of some temperatures, K; straight between
/// them and constant outside.
#[derive(Clone, Debug, PartialEq)]
pub struct Map {
    rows: Vec<(f64, Curve)>,
}

impl Map {
    /// `None` unless the temperatures rise.
    pub fn new(rows: Vec<(f64, Curve)>) -> Option<Map> {
        let rises = rows.windows(2).all(|w| w[0].0 < w[1].0);
        let above = rows.iter().all(|r| r.0 > 0.0 && r.0.is_finite());
        (rises && above && !rows.is_empty()).then_some(Map { rows })
    }

    pub fn constant(v: f64) -> Map {
        Map {
            rows: vec![(300.0, Curve::constant(v))],
        }
    }

    pub fn at(&self, charge: f64, kelvin: f64) -> f64 {
        let next = self.rows.partition_point(|r| r.0 <= kelvin);
        match next {
            0 => self.rows[0].1.at(charge),
            n if n == self.rows.len() => self.rows[n - 1].1.at(charge),
            n => {
                let (low, high) = (&self.rows[n - 1], &self.rows[n]);
                let part = (kelvin - low.0) / (high.0 - low.0);
                let [a, b] = [low, high].map(|r| r.1.at(charge));
                a + (b - a) * part
            }
        }
    }

    /// The temperatures it was measured at, from the lowest to the highest;
    /// `None`: at one only.
    pub fn range(&self) -> Option<[f64; 2]> {
        let ends = [self.rows[0].0, self.rows[self.rows.len() - 1].0];
        (ends[0] < ends[1]).then_some(ends)
    }

    pub(crate) fn all(&self, holds: impl Fn(f64) -> bool + Copy) -> bool {
        self.rows.iter().all(|r| r.1.all(holds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn between_and_outside_the_points() {
        let c = Curve::new(vec![[0.0, 1.0], [0.5, 2.0], [1.0, 4.0]]).unwrap();
        assert_eq!(
            [-1.0, 0.25, 0.75, 2.0].map(|x| c.at(x)),
            [1.0, 1.5, 3.0, 4.0]
        );
        assert_eq!(
            [0.2, 0.7, 1.0, 1.5].map(|x| c.slope(x)),
            [2.0, 4.0, 4.0, 0.0]
        );
        assert!((c.sum(0.25, 0.75) - (0.4375 + 0.625)).abs() < 1e-12);
        assert_eq!(c.sum(0.75, 0.25), -c.sum(0.25, 0.75));
        assert!(Curve::new(vec![[0.0, 1.0], [0.0, 2.0]]).is_none());
        let m = Map::new(vec![
            (280.0, Curve::constant(4.0)),
            (300.0, Curve::constant(2.0)),
        ]);
        let m = m.unwrap();
        assert_eq!([270.0, 285.0, 310.0].map(|t| m.at(0.5, t)), [4.0, 3.5, 2.0]);
        assert_eq!(m.range(), Some([280.0, 300.0]));
        assert_eq!(Map::constant(1.0).range(), None);
    }
}
