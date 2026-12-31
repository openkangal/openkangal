// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places at which cells are to be no larger than a size, any number of them: what a computed
//! flow asks for of the cells it is computed in again.

use glam::DVec3;

/// Points with a size, in a tree by their places.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Marks {
    points: Vec<(DVec3, f64)>,
    /// Of the points in each branch, by its middle point: a box about them and their least size.
    boxes: Vec<(DVec3, DVec3, f64)>,
}

impl Marks {
    /// The cells that hold these points become no larger than their sizes, m.
    pub fn new(mut points: Vec<(DVec3, f64)>) -> Marks {
        points.retain(|(p, size)| p.is_finite() && *size > 0.0);
        let mut boxes = vec![(DVec3::ZERO, DVec3::ZERO, 0.0); points.len()];
        branch(&mut points, &mut boxes);
        Marks { points, boxes }
    }

    pub fn is_empty(&self) -> bool {
        self.points.is_empty()
    }

    pub fn points(&self) -> &[(DVec3, f64)] {
        &self.points
    }

    /// The smallest size of all, m.
    pub fn least(&self) -> f64 {
        let all = self.points.iter().map(|p| p.1);
        all.fold(f64::INFINITY, f64::min)
    }

    /// Is a size below `size` asked for in the box?
    pub fn below(&self, (low, high): (DVec3, DVec3), size: f64) -> bool {
        self.asked(0, self.points.len(), (low, high), size)
    }

    fn asked(&self, from: usize, to: usize, (low, high): (DVec3, DVec3), size: f64) -> bool {
        if from >= to {
            return false;
        }
        let middle = (from + to) / 2;
        let (a, b, least) = self.boxes[middle];
        if least >= size || !(low.cmple(b).all() && high.cmpge(a).all()) {
            return false;
        }
        let (p, own) = self.points[middle];
        own < size && p.cmpge(low).all() && p.cmple(high).all()
            || self.asked(from, middle, (low, high), size)
            || self.asked(middle + 1, to, (low, high), size)
    }
}

/// Orders the points so that the middle one of each branch parts the others, and tells the box
/// of all of them.
fn branch(points: &mut [(DVec3, f64)], boxes: &mut [(DVec3, DVec3, f64)]) {
    if points.is_empty() {
        return;
    }
    let nothing = (DVec3::INFINITY, DVec3::NEG_INFINITY, f64::INFINITY);
    let own = points.iter().fold(nothing, |(a, b, s), (p, size)| {
        (a.min(*p), b.max(*p), s.min(*size))
    });
    let wide = own.1 - own.0;
    let axis = (0..3).fold(0, |a, b| if wide[b] > wide[a] { b } else { a });
    let middle = points.len() / 2;
    points.select_nth_unstable_by(middle, |a, b| a.0[axis].total_cmp(&b.0[axis]));
    boxes[middle] = own;
    let (low, rest) = points.split_at_mut(middle);
    let (low_boxes, rest_boxes) = boxes.split_at_mut(middle);
    branch(low, low_boxes);
    branch(&mut rest[1..], &mut rest_boxes[1..]);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The same answers as from asking every point.
    #[test]
    fn a_tree_misses_no_mark() {
        let at = |i: usize| {
            let part = |k: usize| ((i * k) % 101) as f64 / 101.0;
            DVec3::new(part(37), part(59), part(83))
        };
        let points: Vec<_> = (0..500)
            .map(|i| (at(i), 0.1 + 0.01 * (i % 7) as f64))
            .collect();
        let marks = Marks::new(points.clone());
        assert_eq!(marks.least(), 0.1);
        for i in 0..200 {
            let low = at(i + 1000);
            let high = low + DVec3::splat(0.05);
            let size = 0.095 + 0.01 * (i % 9) as f64;
            let within = |p: &DVec3| p.cmpge(low).all() && p.cmple(high).all();
            let plain = points.iter().any(|(p, s)| *s < size && within(p));
            assert_eq!(marks.below((low, high), size), plain, "{i}");
        }
        assert!(!Marks::default().below((DVec3::ZERO, DVec3::ONE), 1.0));
    }
}
