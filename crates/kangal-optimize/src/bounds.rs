// SPDX-License-Identifier: AGPL-3.0-or-later
//! What points that were refused say about others: those farther out in the
//! same direction are refused too, and are not worth a computation. A refusal
//! speaks only of points with the same choices.

use crate::place::{chosen, distance2, same_choices};
use crate::propose::SAME;

/// The bounds learnt so far.
#[derive(Clone, Debug, Default)]
pub(crate) struct Bounds(Vec<Bound>);

/// A refused place, and for each variable the way that led to it from the
/// nearest good point: 1, -1, or 0 where both have the same value.
#[derive(Clone, Debug)]
struct Bound {
    at: Vec<f64>,
    way: Vec<f64>,
}

impl Bound {
    fn new(refused: &[f64], good: &[Vec<f64>]) -> Option<Bound> {
        let near =
            |a: &&Vec<f64>, b: &&Vec<f64>| distance2(a, refused).total_cmp(&distance2(b, refused));
        let alike = good.iter().filter(|g| same_choices(g, refused));
        let from = alike.min_by(near)?;
        let way = |(to, from): (&f64, &f64)| match to - from {
            d if d.abs() <= SAME => 0.0,
            d => d.signum(),
        };
        let own = Bound {
            at: refused.to_vec(),
            way: refused.iter().zip(from).map(way).collect(),
        };
        // A good point behind it: the place is refused by itself, like a
        // radius a blend cannot be made with. It says nothing of others.
        let alone = own.way.iter().all(|w| *w == 0.0) || good.iter().any(|g| own.is_behind(g));
        (!alone).then_some(own)
    }

    /// Is `p` at least as far out in every variable that led here?
    fn is_behind(&self, p: &[f64]) -> bool {
        let own = p.iter().zip(&self.at).zip(&self.way);
        own.into_iter().all(|((p, at), way)| match chosen(*at) {
            Some(_) => p == at,
            None => (p - at) * way >= 0.0,
        })
    }
}

impl Bounds {
    pub fn of(refused: &[Vec<f64>], good: &[Vec<f64>]) -> Bounds {
        let all = refused.iter();
        Bounds(all.filter_map(|r| Bound::new(r, good)).collect())
    }

    pub fn exclude(&self, p: &[f64]) -> bool {
        self.0.iter().any(|b| b.is_behind(p))
    }

    /// Does `p` lie nearer to a bound than to any of the `good` points? The
    /// border is somewhere between the two: a try on the good side of the
    /// middle halves what is open and is likely to give values, a try beside
    /// the bound is likely to be one more refusal.
    pub fn is_near(&self, p: &[f64], good: &[Vec<f64>]) -> bool {
        let to_good = good.iter().map(|g| distance2(p, g));
        let to_good = to_good.fold(f64::INFINITY, f64::min);
        self.0.iter().any(|b| distance2(p, &b.at) < to_good)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_refusal_bounds_what_lies_behind_it() {
        let good = [vec![0.6]];
        let b = Bounds::of(&[vec![0.2]], &good);
        assert!(b.exclude(&[0.2]) && b.exclude(&[0.0]));
        assert!(!b.exclude(&[0.3]) && !b.exclude(&[1.0]));
        // Without a good point there is no direction yet.
        assert!(!Bounds::of(&[vec![0.2]], &[]).exclude(&[0.1]));
    }

    #[test]
    fn near_a_bound_ends_half_way_to_the_good_points() {
        let good = [vec![0.6], vec![0.9]];
        let b = Bounds::of(&[vec![0.2]], &good);
        assert!(b.is_near(&[0.3], &good) && !b.is_near(&[0.5], &good));
        // A place refused by itself keeps nobody away.
        let good = [vec![0.6], vec![0.1]];
        let b = Bounds::of(&[vec![0.3]], &good);
        assert!(!b.is_near(&[0.3], &good));
    }

    #[test]
    fn a_good_point_behind_a_refusal_lifts_the_bound() {
        let good = [vec![0.6], vec![0.1]];
        // The nearest good point is 0.1: the way goes up from there.
        assert!(!Bounds::of(&[vec![0.2]], &good).exclude(&[0.05]));
        let good = [vec![0.3], vec![0.0]];
        assert!(!Bounds::of(&[vec![0.2]], &good).exclude(&[0.1]));
    }

    #[test]
    fn a_refusal_says_nothing_of_other_choices() {
        let [a, b] = [0, 1].map(crate::place::choice);
        let good = [vec![0.6, a], vec![0.1, b]];
        let own = Bounds::of(&[vec![0.2, a]], &good);
        assert!(own.exclude(&[0.1, a]) && !own.exclude(&[0.3, a]));
        assert!(!own.exclude(&[0.1, b]));
        // No good point with this choice: nothing is known of it.
        assert!(!Bounds::of(&[vec![0.2, a]], &good[1..]).exclude(&[0.1, a]));
    }

    #[test]
    fn with_two_variables_only_the_corner_behind_is_out() {
        let good = [vec![0.5, 0.5]];
        let b = Bounds::of(&[vec![0.2, 0.7]], &good);
        assert!(b.exclude(&[0.1, 0.9]));
        assert!(!b.exclude(&[0.1, 0.6]) && !b.exclude(&[0.3, 0.9]));
        // The same second value: only the first one led there.
        let b = Bounds::of(&[vec![0.2, 0.5]], &good);
        assert!(b.exclude(&[0.1, 0.9]) && b.exclude(&[0.1, 0.1]));
    }
}
