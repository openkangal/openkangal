// SPDX-License-Identifier: AGPL-3.0-or-later
//! Do the slopes that came with the values go with them? A surface finds out
//! slopes that scatter, but not those that are wrong everywhere in the same
//! way: these are found by what they foretell from one point to the next.

use crate::place::{distance2, gap, same_choices};
use crate::surface::Column;

/// How often the slopes told the way from a point to its neighbour better
/// than saying that nothing changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Foretold {
    pub right: usize,
    pub of: usize,
}

/// Fewer say nothing.
const ENOUGH: usize = 4;

impl Foretold {
    /// Are the slopes to be used? Until there is enough to go by they are.
    pub fn helps(self) -> bool {
        self.of < ENOUGH || 2 * self.right >= self.of
    }

    pub(crate) fn of(points: &[Vec<f64>], column: Column) -> Foretold {
        let slopes = |n: usize| column.slopes.get(n).and_then(Option::as_deref);
        let mut out = Foretold::default();
        for (n, p) in points.iter().enumerate() {
            // From one choice to another no slope leads.
            let is_near = |m: &usize| *m != n && same_choices(p, &points[*m]);
            let others = (0..points.len()).filter(is_near);
            let far = |m: &usize| distance2(p, &points[*m]);
            let Some(m) = others.min_by(|a, b| far(a).total_cmp(&far(b))) else {
                continue;
            };
            let along = |s: &[f64]| -> f64 {
                let way = p.iter().zip(&points[m]).map(|(a, b)| gap(*a, *b));
                s.iter().zip(way).map(|(s, w)| s * w).sum()
            };
            let told: Vec<f64> = [n, m].into_iter().filter_map(slopes).map(along).collect();
            if told.is_empty() {
                continue;
            }
            let told = told.iter().sum::<f64>() / told.len() as f64;
            let seen = column.values[n] - column.values[m];
            out.of += 1;
            out.right += usize::from((seen - told).abs() <= seen.abs());
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::choice;

    #[test]
    fn slopes_are_dropped_when_they_foretell_the_wrong_way() {
        let points: Vec<Vec<f64>> = (0..6).map(|n| vec![0.2 * f64::from(n)]).collect();
        let values: Vec<f64> = points.iter().map(|p| p[0] * p[0]).collect();
        let of = |by: f64, count: usize| {
            let slope = |p: &Vec<f64>| Some(vec![by * 2.0 * p[0]]);
            let slopes: Vec<_> = points.iter().map(slope).collect();
            let column = Column {
                values: &values[..count],
                slopes: &slopes[..count],
            };
            Foretold::of(&points[..count], column)
        };
        assert_eq!(of(1.0, 6), Foretold { right: 6, of: 6 });
        // Half as much again is still the right way.
        assert!(of(1.5, 6).helps());
        assert!(!of(-1.0, 6).helps());
        assert!(of(-1.0, 3).helps(), "too few to say");
        let none = Column {
            values: &values,
            slopes: &[],
        };
        assert_eq!(Foretold::of(&points, none).of, 0);
    }

    #[test]
    fn slopes_foretell_nothing_from_one_choice_to_another() {
        let points = [0, 1].map(|n| vec![0.5, choice(n)]);
        let slopes = [Some(vec![1.0, 0.0]), Some(vec![1.0, 0.0])];
        let column = Column {
            values: &[1.0, 7.0],
            slopes: &slopes,
        };
        assert_eq!(Foretold::of(&points, column).of, 0);
    }
}
