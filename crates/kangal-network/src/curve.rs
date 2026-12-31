// SPDX-License-Identifier: AGPL-3.0-or-later
//! A value over time, or any value over another: straight between points,
//! as at the ends before and after them.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Curve(Vec<[f64; 2]>);

impl Curve {
    pub fn constant(v: f64) -> Curve {
        Curve(vec![[0.0, v]])
    }

    /// Points by rising x; two at one x are a jump. `None` when there are
    /// none, one is no number or they go back.
    pub fn new(points: Vec<[f64; 2]>) -> Option<Curve> {
        let numbers = points.iter().flatten().all(|v| v.is_finite());
        let forward = points.windows(2).all(|w| w[1][0] >= w[0][0]);
        (!points.is_empty() && numbers && forward).then_some(Curve(points))
    }

    /// At a jump the value before it.
    pub fn at(&self, x: f64) -> f64 {
        let i = self.0.partition_point(|p| p[0] < x);
        let Some(after) = self.0.get(i) else {
            return self.0.last().map_or(0.0, |p| p[1]);
        };
        if i == 0 {
            return after[1];
        }
        let before = self.0[i - 1];
        before[1] + (after[1] - before[1]) * (x - before[0]) / (after[0] - before[0])
    }

    /// Where it bends or jumps.
    pub fn knots(&self) -> impl Iterator<Item = f64> + '_ {
        self.0.iter().map(|p| p[0])
    }

    /// The area under it from its first point to `x`, below zero before it.
    pub fn area(&self, x: f64) -> f64 {
        let Some(first) = self.0.first() else {
            return 0.0;
        };
        if x <= first[0] {
            return (x - first[0]) * first[1];
        }
        let mut sum = 0.0;
        for w in self.0.windows(2) {
            let end = w[1][0].min(x);
            if end > w[0][0] {
                let high = if x < w[1][0] { self.at(x) } else { w[1][1] };
                sum += 0.5 * (w[0][1] + high) * (end - w[0][0]);
            }
        }
        let last = self.0[self.0.len() - 1];
        sum + (x - last[0]).max(0.0) * last[1]
    }

    /// Every value times `factor`.
    pub fn times(&self, factor: f64) -> Curve {
        Curve(self.0.iter().map(|p| [p[0], p[1] * factor]).collect())
    }

    pub fn values(&self) -> impl Iterator<Item = f64> + '_ {
        self.0.iter().map(|p| p[1])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_runs_straight_between_points_and_jumps() {
        let c = Curve::new(vec![[0.0, 1.0], [2.0, 3.0], [2.0, 10.0], [4.0, 10.0]]).unwrap();
        assert_eq!(c.at(-1.0), 1.0);
        assert_eq!(c.at(0.0), 1.0);
        assert_eq!(c.at(1.0), 2.0);
        assert_eq!(c.at(2.0), 3.0);
        assert_eq!(c.at(2.000_001), 10.0);
        assert_eq!(c.at(9.0), 10.0);
        assert!(Curve::new(vec![[1.0, 0.0], [0.0, 0.0]]).is_none());
        assert!(Curve::new(Vec::new()).is_none());
    }
}
