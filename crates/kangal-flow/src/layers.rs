// SPDX-License-Identifier: AGPL-3.0-or-later
//! How high the flat cells along a wall are: the first, how much higher each next one is, and
//! how many. Two of these follow from the height of all of them together.

use std::collections::BTreeSet;

/// Flat cells along walls, the lowest at the wall.
#[derive(Clone, Debug, PartialEq)]
pub struct Layers {
    /// The height of the first, m.
    pub first: f64,
    /// How many times as high the next one is.
    pub growth: f64,
    pub count: u32,
    /// The faces of the walls that have them; `None`: all.
    pub faces: Option<BTreeSet<u32>>,
}

impl Layers {
    pub const MOST: u32 = 60;

    /// The height of all of them together, m.
    pub fn total(&self) -> f64 {
        total(self.first, self.growth, self.count)
    }

    pub(crate) fn is_usable(&self) -> bool {
        self.first.is_finite()
            && self.first > 0.0
            && (1.0..=5.0).contains(&self.growth)
            && (1..=Self::MOST).contains(&self.count)
            && self.total().is_finite()
    }

    pub(crate) fn has(&self, face: u32) -> bool {
        self.faces.as_ref().is_none_or(|f| f.contains(&face))
    }

    /// Where the layers end, as parts of the height of all: from 0 at the wall to 1.
    pub(crate) fn levels(&self) -> Vec<f64> {
        let all = self.total();
        let inner = (0..self.count).map(|k| total(self.first, self.growth, k) / all);
        inner.chain([1.0]).collect()
    }

    /// On all walls, from a first one of this height up to `high`, no layer more than `most`
    /// times as high as the one before.
    pub fn up_to(first: f64, high: f64, most: f64) -> Option<Layers> {
        let good = first > 0.0 && high.is_finite() && most > 1.0 && most.is_finite();
        if !good {
            return None;
        }
        let high = high.max(first);
        let count = (1.0 + high * (most - 1.0) / first).ln() / most.ln();
        // What the rounding adds is no layer more.
        let count = (count - 1e-9).ceil().clamp(1.0, f64::from(Self::MOST)) as u32;
        Some(Layers {
            first,
            growth: growth(first, high, count)?.clamp(1.0, 5.0),
            count,
            faces: None,
        })
    }
}

fn total(first: f64, growth: f64, count: u32) -> f64 {
    (0..count).map(|k| first * growth.powi(k as i32)).sum()
}

/// How many times as high each layer has to be as the one before, for `count` of them to be
/// `high` together. `None`: no growth from a tenth to ten does it.
pub fn growth(first: f64, high: f64, count: u32) -> Option<f64> {
    if count < 2 {
        return (count == 1).then_some(1.0);
    }
    let (mut low, mut above) = (0.1, 10.0);
    if !(total(first, low, count) <= high && total(first, above, count) >= high) {
        return None;
    }
    for _ in 0..200 {
        let middle = 0.5 * (low + above);
        if total(first, middle, count) < high {
            low = middle;
        } else {
            above = middle;
        }
    }
    Some(0.5 * (low + above))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is(found: f64, wanted: f64) {
        assert!((found / wanted - 1.0).abs() < 2e-6, "{found} {wanted}");
    }

    /// By the sum of a geometric row, worked out apart from this code.
    #[test]
    fn three_of_the_heights_give_the_fourth() {
        let own = Layers {
            first: 0.01,
            growth: 1.2,
            count: 20,
            faces: None,
        };
        is(own.total(), 1.866880);
        let levels = own.levels();
        assert_eq!((levels.len(), levels[0], levels[20]), (21, 0.0, 1.0));
        is((levels[20] - levels[19]) * own.total(), 0.319480);
        let q = growth(0.01, 1.0, 15).unwrap();
        is(q, 1.239037);
        is(0.01 * q.powi(14), 0.200992);
        let found = Layers::up_to(0.01, 1.0, 1.2).unwrap();
        assert_eq!(found.count, 17);
        is(found.growth, 1.194137);
    }

    #[test]
    fn heights_that_make_no_sense_are_refused() {
        assert!(Layers::up_to(0.0, 1.0, 1.2).is_none());
        assert!(Layers::up_to(0.1, f64::NAN, 1.2).is_none());
        assert_eq!(growth(1.0, 1.0, 0), None);
        // One layer is as high as it is.
        assert_eq!(Layers::up_to(0.1, 0.05, 1.2).unwrap().count, 1);
        let wrong = Layers {
            first: 0.1,
            growth: 0.5,
            count: 3,
            faces: None,
        };
        assert!(!wrong.is_usable());
    }
}
