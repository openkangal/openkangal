// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the steps so far say of how the changes themselves change.
//!
//! Down the steepest way alone the steps only flatten the place with the largest
//! stress until its neighbours have as much, and go from one to the other from
//! then on. With what was learnt from each step (J. Nocedal, "Updating
//! quasi-Newton matrices with limited storage", Math. Comp. 35 (1980)) the
//! faces move as a whole.

/// A step whose changes turned less than this (cosine) says nothing.
const SEEN: f64 = 1e-3;

pub(super) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

/// The steps that were kept: the way, and by how much the changes differed after
/// it.
#[derive(Default)]
pub(super) struct Course {
    steps: Vec<(Vec<f64>, Vec<f64>)>,
}

impl Course {
    pub(super) fn is_new(&self) -> bool {
        self.steps.is_empty()
    }

    pub(super) fn forget(&mut self) {
        self.steps.clear();
    }

    pub(super) fn learn(&mut self, way: Vec<f64>, change: Vec<f64>) {
        let size = (dot(&way, &way) * dot(&change, &change)).sqrt();
        // The other way round it would lead uphill.
        if dot(&way, &change) > SEEN * size {
            self.steps.push((way, change));
        }
    }

    /// The way after which the changes would differ by `by`; `by` itself while
    /// nothing is known.
    pub(super) fn way_for(&self, by: &[f64]) -> Vec<f64> {
        let mut out = by.to_vec();
        let add = |out: &mut [f64], v: &[f64], times: f64| {
            out.iter_mut().zip(v).for_each(|(o, v)| *o += times * v);
        };
        let mut parts = Vec::with_capacity(self.steps.len());
        for (way, change) in self.steps.iter().rev() {
            let part = dot(way, &out) / dot(way, change);
            add(&mut out, change, -part);
            parts.push(part);
        }
        if let Some((way, change)) = self.steps.last() {
            let soft = dot(way, change) / dot(change, change);
            out.iter_mut().for_each(|o| *o *= soft);
        }
        for ((way, change), part) in self.steps.iter().zip(parts.iter().rev()) {
            let own = dot(change, &out) / dot(way, change);
            add(&mut out, way, part - own);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_along_every_axis_show_the_whole_bowl() {
        // The changes of x² + 5 y² + x y: 2 x + y and x + 10 y.
        let change = |w: &[f64]| vec![2.0 * w[0] + w[1], w[0] + 10.0 * w[1]];
        let mut course = Course::default();
        assert_eq!(course.way_for(&[3.0, 4.0]), [3.0, 4.0]);
        // Two ways that do not see each other in this bowl.
        for way in [vec![1.0, 0.0], vec![-0.5, 1.0]] {
            let by = change(&way);
            course.learn(way, by);
        }
        let way = course.way_for(&change(&[0.7, -0.3]));
        assert!((way[0] - 0.7).abs() < 1e-12 && (way[1] + 0.3).abs() < 1e-12);
        // What leads uphill is not learnt.
        course.forget();
        course.learn(vec![1.0, 0.0], vec![-1.0, 0.0]);
        assert!(course.is_new());
    }
}
