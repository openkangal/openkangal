// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plane waves that can leave a pattern: those whose field along it
//! repeats as the pattern does.

use super::Cell;
use crate::model::Medium;
use crate::WaveError;
use faer::c64;
use std::f64::consts::TAU;

/// A wave counts at an end when more than this is left of it there: 1 %.
const DEAD: f64 = 4.6;
/// Nearer than this part of the wave number to running along the pattern, a
/// wave is taken to run at this angle to it.
const GRAZES: f64 = 1e-4;
/// More waves than this at one end are refused.
const MOST: usize = 400;

/// How the electric field of a plane wave stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Field {
    /// Along the pattern, across the way of the wave.
    Across,
    /// In the plane of the wave and the way through the pattern.
    Within,
}

/// A plane wave at one end of the cell. Its field along the end is
/// `e exp(-j K · x) / √area`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Order {
    /// 0: at the low end along Z, 1: at the high one.
    pub end: usize,
    /// Its number along both sides of the cell; 0 and 0 goes on as the wave
    /// that comes.
    pub number: [i32; 2],
    pub field: Field,
    /// Its wave number along the pattern, 1/mm.
    pub along: [f64; 2],
    /// And through it, away from it.
    pub through: c64,
    /// Magnetic over electric field along the pattern, times `Z0`.
    pub admittance: c64,
    pub direction: [f64; 2],
}

impl Order {
    /// Does it carry power away, and not die out?
    pub fn goes(&self) -> bool {
        self.through.re > 0.0 && self.through.im.abs() < 1e-9 * self.through.re
    }

    /// rad from Z, of one that goes away.
    pub fn angle(&self) -> Option<f64> {
        let [x, y] = self.along;
        self.goes().then(|| x.hypot(y).atan2(self.through.re))
    }
}

/// All that count at one end when the wave that comes has the wave number
/// `coming` along the pattern; `named`: where the field points when a wave
/// goes straight through.
pub(super) fn orders(
    cell: &Cell,
    end: usize,
    medium: &Medium,
    k: f64,
    coming: [f64; 2],
    named: [f64; 2],
) -> Result<Vec<Order>, WaveError> {
    let permittivity = medium.permittivity_at(k);
    let square = permittivity * (medium.permeability * k * k);
    let ([a, b], shift) = (cell.sides, cell.shift);
    let reach = (square.re.max(0.0) + (DEAD / cell.clear[end]).powi(2)).sqrt();
    let from = coming[0].hypot(coming[1]);
    let most = [a, b.hypot(shift)].map(|side| ((reach + from) * side / TAU).ceil() as i32);
    let steps = [[TAU / a, -TAU * shift / (a * b)], [0.0, TAU / b]];
    let mut out = Vec::new();
    for p in -most[0]..=most[0] {
        for q in -most[1]..=most[1] {
            let along =
                [0, 1].map(|i| coming[i] + f64::from(p) * steps[0][i] + f64::from(q) * steps[1][i]);
            let size = along[0].hypot(along[1]);
            let mut through = (square - size * size).sqrt();
            if through.im > 0.0 {
                through = -through;
            }
            if through.norm() < GRAZES * k {
                through = c64::new(GRAZES * k, 0.0);
            }
            if -through.im * cell.clear[end] >= DEAD && [p, q] != [0, 0] {
                continue;
            }
            let way = match size > 1e-9 * k {
                true => along.map(|v| v / size),
                false => named,
            };
            for field in [Field::Across, Field::Within] {
                let (direction, admittance) = match field {
                    Field::Across => ([-way[1], way[0]], through / (k * medium.permeability)),
                    Field::Within => (way, permittivity * k / through),
                };
                out.push(Order {
                    end,
                    number: [p, q],
                    field,
                    along,
                    through,
                    admittance,
                    direction,
                });
            }
        }
        if out.len() > MOST {
            let what = "a cell so large against the wave that hundreds of waves leave it";
            return Err(WaveError::BadValue(what.into()));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CELL: Cell = Cell {
        low: [0.0; 2],
        sides: [1.2, 0.1],
        shift: 0.0,
        ends: [0.0, 1.0],
        open: [true; 2],
        clear: [10.0; 2],
    };

    fn numbers(cell: &Cell, index: f64) -> Vec<i32> {
        let k = TAU;
        let coming = [k * 10f64.to_radians().sin(), 0.0];
        let medium = Medium::insulator(index * index, 0.0);
        let all = orders(cell, 0, &medium, k, coming, [1.0, 0.0]).unwrap();
        let of = |o: &Order| (o.goes() && o.field == Field::Across).then_some(o.number[0]);
        all.iter().filter_map(of).collect()
    }

    /// Ten degrees on 1.2 wave lengths: `sin + p / 1.2` between ±1 and ±1.5.
    #[test]
    fn the_waves_that_leave_a_grating() {
        assert_eq!(numbers(&CELL, 1.0), [-1, 0]);
        assert_eq!(numbers(&CELL, 1.5), [-2, -1, 0, 1]);
    }

    /// Away from the pattern waves die out, near it they count.
    #[test]
    fn what_dies_out_is_left_out() {
        let near = Cell {
            clear: [0.05; 2],
            ..CELL
        };
        let of = |c: &Cell| {
            let medium = Medium::EMPTY;
            orders(c, 1, &medium, TAU, [0.0; 2], [1.0, 0.0]).unwrap()
        };
        // -1, 0 and 1 along the long side, two fields each.
        assert_eq!(of(&CELL).len(), 6);
        assert!(of(&near).len() > 20);
        // Straight through, the names say where the fields point.
        let main = of(&CELL).into_iter().find(|o| o.number == [0, 0]).unwrap();
        assert_eq!(main.direction.map(|v| v + 0.0), [0.0, 1.0]);
        assert_eq!(main.angle(), Some(0.0));
    }
}
