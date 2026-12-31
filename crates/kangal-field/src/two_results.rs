// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two results at once (docs/design/adjoint.md, "Two results"): their weighted
//! sum, or one of them held while the other gets better. Both stand on the
//! same pieces of the skin.

use crate::vec3::{norm, sub};
use crate::Sensitivity;

/// Pieces are the same when their middles are no farther apart than this part
/// of their size.
const SAME: f64 = 1e-6;

/// What holding the second result takes of the first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Holding {
    /// So many times the change of the second is taken off that of the first.
    pub times: f64,
    /// What is left of the first: the strength of its best way with the second
    /// held over that of its best way, 0 to 1.
    pub left: f64,
}

impl Sensitivity {
    /// Does `other` stand on the same pieces, in the same order?
    pub fn stands_on(&self, other: &Sensitivity) -> bool {
        let near = SAME * self.spacing();
        self.pieces.len() == other.pieces.len()
            && self.pieces.iter().zip(&other.pieces).all(|(a, b)| {
                (a.body, a.face) == (b.body, b.face) && norm(sub(a.centre, b.centre)) <= near
            })
    }

    /// The product of the two changes over the skin: how far this result
    /// changes when every piece moves outward by the `raw` of `other`.
    pub fn along(&self, other: &Sensitivity) -> f64 {
        self.change(|i| other.raw[i])
    }

    /// The sum of this result and `times` the other one, in the unit of this
    /// one. What is held or was left out for one of them is so for the sum.
    pub fn with(mut self, other: &Sensitivity, times: f64) -> Sensitivity {
        self.value += times * other.value;
        for (own, more) in self.raw.iter_mut().zip(&other.raw) {
            *own += times * more;
        }
        for f in &other.held {
            if !self.held.contains(f) {
                self.held.push(*f);
            }
        }
        let join = |own: &mut Vec<String>, more: &[String]| {
            for text in more {
                if !own.contains(text) {
                    own.push(text.clone());
                }
            }
        };
        join(&mut self.frozen, &other.frozen);
        join(&mut self.remarks, &other.remarks);
        self
    }

    /// How to go on with this result while `other` stays as it is, to first
    /// order: `g = dJ - (dJ.dH)/(dH.dH) dH`. `None` when `other` does not
    /// change with the skin at all, or this one does not.
    pub fn holding(&self, other: &Sensitivity) -> Option<Holding> {
        let (own, both, held) = (self.along(self), self.along(other), other.along(other));
        let is_there = |v: f64| v > 0.0 && v.is_finite();
        (is_there(own) && is_there(held)).then(|| Holding {
            times: both / held,
            left: (1.0 - both / own * (both / held)).max(0.0).sqrt(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::WallPiece;

    /// Pieces of 1, 2 and 4 mm².
    fn of(raw: [f64; 3], value: f64) -> Sensitivity {
        let piece = |n: usize| WallPiece {
            body: 0,
            face: n as u32,
            centre: [n as f64, 0.0, 0.0],
            area: [0.0, 0.0, f64::from(1 << n)],
        };
        Sensitivity {
            pieces: (0..3).map(piece).collect(),
            raw: raw.to_vec(),
            value,
            ..Sensitivity::default()
        }
    }

    #[test]
    fn a_held_result_does_not_change_along_the_way_that_is_left() {
        let (j, h) = (of([3.0, 1.0, -1.0], 10.0), of([1.0, 1.0, 1.0], 5.0));
        // j.h = 3 + 2 - 4 = 1, h.h = 7, j.j = 9 + 2 + 4 = 15.
        let holding = j.holding(&h).unwrap();
        assert!((holding.times - 1.0 / 7.0).abs() < 1e-15);
        assert!((holding.left - (1.0f64 - 1.0 / 105.0).sqrt()).abs() < 1e-15);
        let way = j.clone().with(&h, -holding.times);
        assert!(h.along(&way).abs() < 1e-14);
        // The first still gets larger that way, by what is left of it.
        let gain = j.along(&way);
        assert!((gain - 15.0 * holding.left.powi(2)).abs() < 1e-13, "{gain}");
    }

    #[test]
    fn a_sum_has_the_weights_and_all_that_is_held() {
        let (mut j, mut h) = (of([3.0, 1.0, -1.0], 10.0), of([1.0, 1.0, 1.0], 5.0));
        (j.held, h.held) = (vec![(0, 7)], vec![(0, 7), (0, 8)]);
        (j.frozen, h.frozen) = (vec!["a".into()], vec!["a".into(), "b".into()]);
        let sum = j.with(&h, 2.0);
        assert_eq!((sum.value, sum.raw), (20.0, vec![5.0, 3.0, 1.0]));
        assert_eq!(sum.held, [(0, 7), (0, 8)]);
        assert_eq!(sum.frozen, ["a", "b"]);
    }

    #[test]
    fn what_goes_together_leaves_nothing_and_what_stands_still_is_told() {
        let j = of([3.0, 1.0, -1.0], 10.0);
        let twice = of([6.0, 2.0, -2.0], 1.0);
        assert!(j.holding(&twice).unwrap().left < 1e-7);
        assert_eq!(j.holding(&of([0.0; 3], 1.0)), None);
        assert!(j.stands_on(&twice));
        let mut other = twice.clone();
        other.pieces[1].centre[1] = 0.1;
        assert!(!j.stands_on(&other));
    }
}
