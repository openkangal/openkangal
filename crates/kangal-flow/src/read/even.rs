// SPDX-License-Identifier: AGPL-3.0-or-later
//! What strikes a wall, laid on its pieces by their area (docs/design/flow-ice.md, *The catch*).

use super::near::Near;
use crate::{Mesh, Place};
use glam::DVec3;
use std::collections::BTreeMap;

/// A wall cuts cells anywhere, so beside whole pieces lie some of a thousandth of their area.
/// Given to the piece with the nearest middle, a sliver would get as much as a whole one and seem
/// struck fifty times over. So an amount goes to all pieces around its place, each by its area
/// and the less the farther off: a sliver then has the share of its neighbours.
pub struct EvenWalls {
    of: BTreeMap<u32, Wall>,
}

/// Pieces of one wall.
struct Wall {
    near: Near,
    /// Their numbers in `Mesh::bounds`.
    numbers: Vec<u32>,
    area: Vec<f64>,
    way: Vec<DVec3>,
    /// The side of the whole pieces around each, m.
    wide: Vec<f64>,
    /// How much more or less than by its area a piece is given, see [`Wall::settle`].
    part: Vec<f64>,
}

/// The whole pieces around one are the largest of so many.
const FEW: usize = 8;
/// An amount is laid so many of their sides around its place: at 1.5 the share of single pieces
/// is off by 9 % on a rod, at 2 by 5 %, and beyond it the edge of the catch blurs.
const REACH: f64 = 2.0;
/// Rounds of [`Wall::settle`]: more do not make it better.
const ROUNDS: usize = 4;

/// A piece of a wall: its number in `Mesh::bounds`, its middle, and its area out of the fluid.
type Piece = (u32, DVec3, DVec3);

impl EvenWalls {
    /// The walls of `mesh` that are `asked` for.
    pub fn new(mesh: &Mesh, asked: impl Fn(u32) -> bool) -> EvenWalls {
        let mut own: BTreeMap<u32, Vec<Piece>> = BTreeMap::new();
        for (i, b) in mesh.bounds.iter().enumerate() {
            match b.place {
                Place::Wall(w) if asked(w) => {
                    let piece = (i as u32, mesh.bound_centre(b), b.area);
                    own.entry(w).or_default().push(piece);
                }
                _ => {}
            }
        }
        EvenWalls {
            of: (own.into_iter())
                .map(|(w, pieces)| (w, Wall::new(&pieces)))
                .collect(),
        }
    }

    /// The side of the whole pieces around `p` of a wall, m.
    pub fn wide(&self, wall: u32, p: DVec3) -> Option<f64> {
        let own = self.of.get(&wall)?;
        Some(own.wide[own.near.nearest(p)? as usize])
    }

    /// Lays `amount` on the wall around `p`: `put` gets numbers of pieces and what each is given,
    /// `amount` in all. Amounts beside this one lie up to `apart` m from it. False: the wall has
    /// no piece.
    pub fn lay(
        &self,
        wall: u32,
        p: DVec3,
        apart: f64,
        amount: f64,
        put: &mut dyn FnMut(usize, f64),
    ) -> bool {
        let Some(own) = self.of.get(&wall) else {
            return false;
        };
        let all = own.given(p, apart);
        for (k, part) in &all {
            put(own.numbers[*k as usize] as usize, amount * part);
        }
        !all.is_empty()
    }

    /// Amounts that struck single pieces, by their numbers, laid even; the sum stays.
    pub fn evened(&self, amounts: &[f64]) -> Vec<f64> {
        let mut out = amounts.to_vec();
        for own in self.of.values() {
            for i in &own.numbers {
                out[*i as usize] = 0.0;
            }
        }
        for own in self.of.values() {
            for (k, i) in own.numbers.iter().enumerate() {
                let amount = amounts[*i as usize];
                if amount == 0.0 {
                    continue;
                }
                for (to, part) in own.given(own.near.point(k as u32), 0.0) {
                    out[own.numbers[to as usize] as usize] += amount * part;
                }
            }
        }
        out
    }
}

impl Wall {
    fn new(pieces: &[Piece]) -> Wall {
        let near = Near::new(pieces.iter().map(|p| p.1).collect());
        let area: Vec<f64> = pieces.iter().map(|p| p.2.length()).collect();
        let wide = |p: &Piece| {
            let few = near.few(p.1, FEW.min(pieces.len()));
            kangal_field::largest(few.iter().map(|n| area[n.1 as usize])).sqrt()
        };
        let mut own = Wall {
            wide: pieces.iter().map(wide).collect(),
            numbers: pieces.iter().map(|p| p.0).collect(),
            way: pieces.iter().map(|p| p.2.normalize_or_zero()).collect(),
            part: vec![1.0; pieces.len()],
            area,
            near,
        };
        own.settle();
        own
    }

    /// What lies even must come out even: at the rim of a wall fewer pieces lie around a place,
    /// and those in the middle would get too much. The parts are found by laying each piece's own
    /// area and correcting by what comes.
    fn settle(&mut self) {
        let rows: Vec<Vec<(u32, f64)>> = (0..self.area.len())
            .map(|i| self.around(self.near.point(i as u32), 0.0))
            .collect();
        for _ in 0..ROUNDS {
            let mut got = vec![0.0; self.area.len()];
            for (row, area) in rows.iter().zip(&self.area) {
                let of = |(k, w): &(u32, f64)| w * self.part[*k as usize];
                let whole: f64 = row.iter().map(of).sum();
                if whole > 0.0 {
                    for one in row {
                        got[one.0 as usize] += area * of(one) / whole;
                    }
                }
            }
            for ((part, got), area) in self.part.iter_mut().zip(&got).zip(&self.area) {
                if *got > 0.0 {
                    *part *= area / got;
                }
            }
        }
    }

    /// The pieces around `p`, by area and distance.
    fn around(&self, p: DVec3, apart: f64) -> Vec<(u32, f64)> {
        let Some((away, first)) = self.near.few(p, 1).first().copied() else {
            return Vec::new();
        };
        // The nearest one is always well within.
        let reach = (self.wide[first as usize].max(apart).powi(2)).max(away);
        let reach = (REACH * REACH * reach).max(f64::MIN_POSITIVE);
        // The other side of a thin edge of the same face is not struck.
        let way = self.way[first as usize];
        (self.near.within(p, reach).into_iter())
            .filter(|n| n.1 == first || self.way[n.1 as usize].dot(way) > 0.0)
            .map(|(d, k)| (k, self.area[k as usize] * (1.0 - d / reach).powi(2)))
            .collect()
    }

    /// The pieces around `p` with the part of an amount each gets, one in all.
    fn given(&self, p: DVec3, apart: f64) -> Vec<(u32, f64)> {
        let mut all = self.around(p, apart);
        for (k, w) in &mut all {
            *w *= self.part[*k as usize];
        }
        let whole: f64 = all.iter().map(|a| a.1).sum();
        if whole > 0.0 {
            all.iter_mut().for_each(|a| a.1 /= whole);
            return all;
        }
        // Pieces without area: none is lost all the same.
        all.truncate(1);
        all.iter_mut().for_each(|a| a.1 = 1.0);
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A strip of 8.08 by 12 whose pieces are 1 and 0.01 wide in turn.
    fn strip() -> EvenWalls {
        let mut pieces: Vec<Piece> = Vec::new();
        let mut from = 0.0;
        for i in 0..16 {
            let wide = if i % 2 == 0 { 1.0 } else { 0.01 };
            for j in 0..12 {
                let at = DVec3::new(from + 0.5 * wide, f64::from(j) + 0.5, 0.0);
                pieces.push((pieces.len() as u32, at, DVec3::Z * wide));
            }
            from += wide;
        }
        EvenWalls {
            of: BTreeMap::from([(3, Wall::new(&pieces))]),
        }
    }

    /// Shares of the pieces under water that falls by `law` on 32 by 48 places.
    fn struck(on: &EvenWalls, law: impl Fn(f64) -> f64) -> (Vec<f64>, f64) {
        let own = &on.of[&3];
        let (mut out, mut whole) = (vec![0.0; own.area.len()], 0.0);
        for i in 0..32 {
            for j in 0..48 {
                let x = (f64::from(i) + 0.5) / 32.0;
                let p = DVec3::new(8.08 * x, (f64::from(j) + 0.5) / 4.0, 0.0);
                let amount = law(x) * 8.08 * 12.0 / (32.0 * 48.0);
                whole += amount;
                assert!(on.lay(3, p, 0.25, amount, &mut |k, a| out[k] += a));
            }
        }
        let sum: f64 = out.iter().sum();
        assert!((sum / whole - 1.0).abs() < 1e-12, "{sum} {whole}");
        let share = out.iter().zip(&own.area).map(|(a, s)| a / s);
        (share.collect(), whole)
    }

    /// By the nearest middle the slivers would have shares of 50. Worked out apart: 0.968 to
    /// 1.063 for even water, and off by 0.039 at most where it grows along the strip.
    #[test]
    fn a_sliver_is_struck_like_its_neighbours() {
        let on = strip();
        let (even, _) = struck(&on, |_| 1.0);
        assert!(even.iter().all(|s| (s - 1.0).abs() < 0.07), "{even:?}");
        let (slope, _) = struck(&on, |x| x);
        for (k, s) in slope.iter().enumerate() {
            let x = on.of[&3].near.point(k as u32).x / 8.08;
            assert!((s - x).abs() < 0.045, "{s} {x}");
        }
    }

    #[test]
    fn what_struck_one_sliver_lies_even_and_whole() {
        let on = strip();
        let mut amounts = vec![0.0; 193];
        // A sliver in the middle, and a number that is no piece of the wall.
        (amounts[7 * 12 + 6], amounts[192]) = (2.0, 5.0);
        let out = on.evened(&amounts);
        assert!((out[..192].iter().sum::<f64>() - 2.0).abs() < 1e-12 && out[192] == 5.0);
        let deepest =
            kangal_field::largest(out[..192].iter().zip(&on.of[&3].area).map(|(a, s)| a / s));
        assert!(deepest < 2.0, "{deepest}");
        assert!(!on.lay(4, DVec3::ZERO, 0.0, 1.0, &mut |_, _| {}));
    }

    /// Two sides of one thin leaf: the far one stays dry.
    #[test]
    fn the_other_side_of_a_leaf_is_not_struck() {
        let one = |n: u32, x: f64, z: f64| {
            let way = if z > 0.0 { DVec3::Z } else { DVec3::NEG_Z };
            (n, DVec3::new(x, 0.0, z), way)
        };
        let pieces = [
            one(0, 0.0, 0.1),
            one(1, 1.0, 0.1),
            one(2, 0.0, -0.1),
            one(3, 1.0, -0.1),
        ];
        let own = Wall::new(&pieces);
        let given = own.given(DVec3::new(0.4, 0.0, 0.1), 0.0);
        assert!(
            given.len() == 2 && given.iter().all(|g| g.0 < 2),
            "{given:?}"
        );
    }
}
