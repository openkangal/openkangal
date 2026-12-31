// SPDX-License-Identifier: AGPL-3.0-or-later
//! The raw material of a piece, and what a price for a kilogram, a metre, an
//! area or a piece of stock makes of it (docs/design/cost.md, "Material").

use kangal_base::price::{Per, Unknown};

/// What is bought for one piece.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Blank {
    /// The box the part is cut from, mm; the last side of a sheet is its
    /// thickness. 0: it has no shape, such as grains.
    pub size: [f64; 3],
    pub sheet: bool,
    /// kg, with what is cut off.
    pub weight: f64,
    /// The part of a sheet that becomes pieces, 0 to 1.
    pub nest: f64,
}

/// `a` goes so many times into `b`; a `b` of 0 is as large as needed.
fn times(b: f64, a: f64) -> f64 {
    match b > 0.0 {
        true => (b / a + 1e-9).floor(),
        false => 1.0,
    }
}

/// What a blank of these sides takes up along the open sides of the stock.
fn needed(sides: &[f64], open: impl Fn(usize) -> bool) -> f64 {
    let along = sides.iter().enumerate().filter(|(i, _)| open(*i));
    along.map(|(_, s)| s).product()
}

/// The most blanks of the ways to lay them that fit and need the least.
fn most<const N: usize>(ways: [[f64; 3]; N], of: impl Fn([f64; 3]) -> (f64, f64)) -> f64 {
    let fit = ways.map(of).into_iter().filter(|(_, count)| *count >= 1.0);
    let best = fit.min_by(|a, b| a.0.total_cmp(&b.0).then(b.1.total_cmp(&a.1)));
    best.map_or(0.0, |(_, count)| count)
}

impl Blank {
    /// Without a shape, only a weight.
    pub fn loose(weight: f64) -> Blank {
        Blank {
            weight,
            nest: 1.0,
            ..Blank::default()
        }
    }

    /// The blanks that come out of a piece of stock, cut square to its sides.
    /// A side of the stock that is open is no longer than one blank needs: of
    /// a bar told by its length alone the blanks come one after the other,
    /// not stood side by side on their smallest face.
    fn out_of(&self, stock: [f64; 3]) -> f64 {
        let [a, b, c] = self.size;
        let open = |i: usize| stock[i] <= 0.0;
        if self.sheet {
            let same = stock[2] <= 0.0 || (stock[2] - c).abs() < 1e-6 * c.max(1.0);
            if !same {
                return 0.0;
            }
            return most([[a, b, c], [b, a, c]], |w| {
                let along = times(stock[0], w[0]) * times(stock[1], w[1]);
                (needed(&w[..2], open), along)
            });
        }
        let ways = [
            [a, b, c],
            [a, c, b],
            [b, a, c],
            [b, c, a],
            [c, a, b],
            [c, b, a],
        ];
        most(ways, |w| {
            let count = (0..3).map(|i| times(stock[i], w[i])).product();
            (needed(&w, open), count)
        })
    }

    /// How much of what is priced goes into one piece.
    pub fn takes(&self, per: Per) -> Result<f64, Unknown> {
        let shaped = self.size.iter().all(|s| *s > 0.0);
        let mut sides = self.size;
        sides.sort_by(f64::total_cmp);
        match per {
            Per::Kilogram => Ok(self.weight),
            Per::Piece => Ok(1.0),
            _ if !shaped => Err(Unknown::Per),
            Per::Metre => Ok(sides[2] / 1000.0),
            Per::SquareMetre if self.sheet => Ok(self.size[0] * self.size[1] * 1e-6 / self.nest),
            Per::SquareMetre => Ok(sides[2] * sides[1] * 1e-6),
            Per::Stock(size) => match self.out_of(size) {
                n if n >= 1.0 => Ok(1.0 / n),
                _ => Err(Unknown::Fit),
            },
            Per::Hour => Err(Unknown::Per),
        }
    }
}
