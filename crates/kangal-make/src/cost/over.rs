// SPDX-License-Identifier: AGPL-3.0-or-later
//! The cost of a piece over a price or over the count
//! (docs/design/cost.md, "What if"), and where another way of making it
//! becomes the cheaper one.
//!
//! Over a price the cost is a straight line, over the count a straight line
//! in 1/n: two values of it say all, and a crossing is exact.

use super::Estimate;
use crate::shop::{Limit, Shop};
use kangal_base::price::Price;

/// What changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    Price(Limit),
    Pieces,
}

/// One way of making the part, at the prices of its shop.
#[derive(Clone, Copy, Debug)]
pub struct Choice<'a> {
    pub estimate: &'a Estimate,
    pub shop: &'a Shop,
}

/// Where two ways cost the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crossing {
    pub at: f64,
    /// Beyond it the second one is the cheaper.
    pub then_second: bool,
}

impl Choice<'_> {
    /// The cost of a piece at `x`; none: a price is not known.
    pub fn at(&self, along: Along, x: f64) -> Option<f64> {
        match along {
            Along::Pieces => {
                let other = self.estimate.of_pieces(x);
                other.priced(self.shop).total().whole()
            }
            Along::Price(limit) => {
                let mut shop = self.shop.clone();
                let price = Price {
                    amount: Some(x),
                    ..self.shop.price(limit)
                };
                shop.set_price(limit, price);
                self.estimate.priced(&shop).total().whole()
            }
        }
    }

    /// Does it cost another amount when `along` changes?
    pub fn follows(&self, along: Along) -> bool {
        let lines = &self.estimate.lines;
        match along {
            Along::Price(l) => lines.iter().any(|line| line.charge.prices().contains(&l)),
            Along::Pieces => {
                let once = |c: &super::Charge| {
                    matches!(c, super::Charge::Batch(_) | super::Charge::Once(_))
                };
                lines.iter().any(|line| once(&line.charge))
            }
        }
    }
}

/// Where `first` and `second` cost the same between `lo` and `hi`; none: they
/// never do there, always do, or one is not known. Counts are whole: the
/// first one from which on the other is the cheaper.
pub fn crossing(
    first: Choice,
    second: Choice,
    along: Along,
    [lo, hi]: [f64; 2],
) -> Option<Crossing> {
    let more = |x: f64| Some(first.at(along, x)? - second.at(along, x)?);
    let (a, b) = (more(lo)?, more(hi)?);
    let straight = |x: f64| match along {
        Along::Pieces => 1.0 / x.max(1.0),
        Along::Price(_) => x,
    };
    // On the crossing itself at `lo` counts, at `hi` it does not.
    if !(a <= 0.0 && b > 0.0 || a >= 0.0 && b < 0.0) {
        return None;
    }
    let (u, v) = (straight(lo), straight(hi));
    let at = u + (v - u) * a / (a - b);
    let at = match along {
        Along::Price(_) => at,
        // Just on the crossing neither is the cheaper yet.
        Along::Pieces => (1.0 / at + 1e-9).floor() + 1.0,
    };
    Some(Crossing {
        at,
        then_second: b > 0.0,
    })
}

/// The cheapest of `all` from `lo` to `hi`: from where on it is which. Ways
/// whose cost is not known are left out.
pub fn cheapest(all: &[Choice], along: Along, [lo, hi]: [f64; 2]) -> Vec<(f64, usize)> {
    let known = |x: f64| {
        let own = move |(i, c): (usize, &Choice)| Some((i, c.at(along, x)?));
        all.iter().enumerate().filter_map(own)
    };
    // Of two that cost the same at first, the one that stays the cheaper.
    let last: Vec<(usize, f64)> = known(hi).collect();
    let at_end = |i: usize| last.iter().find(|l| l.0 == i).map_or(f64::MAX, |l| l.1);
    let first = known(lo).min_by(|a, b| {
        let same = (a.1 - b.1).abs() <= 1e-12 * a.1.abs().max(b.1.abs());
        match same {
            true => at_end(a.0).total_cmp(&at_end(b.0)),
            false => a.1.total_cmp(&b.1),
        }
    });
    let mut out: Vec<(f64, usize)> = first.map(|f| (lo, f.0)).into_iter().collect();
    // Straight lines: each is the cheapest once at most.
    while let Some((from, now)) = out.last().copied().filter(|_| out.len() <= all.len()) {
        let next = (0..all.len())
            .filter(|i| out.iter().all(|o| o.1 != *i))
            .filter_map(|i| {
                let c = crossing(all[now], all[i], along, [from, hi])?;
                c.then_second.then_some((c.at, i))
            })
            .min_by(|a, b| {
                a.0.total_cmp(&b.0)
                    .then(at_end(a.1).total_cmp(&at_end(b.1)))
            });
        match next {
            Some(next) if next.0 <= hi => out.push(next),
            _ => break,
        }
    }
    out
}

/// `n` places from `lo` to `hi`: even over a price; over the count whole and
/// evenly many times more.
pub fn places(along: Along, [lo, hi]: [f64; 2], n: usize) -> Vec<f64> {
    let part = |i: usize| i as f64 / (n.max(2) - 1) as f64;
    let at = |i: usize| match along {
        Along::Price(_) => lo + (hi - lo) * part(i),
        Along::Pieces => {
            let lo = lo.max(1.0);
            (lo * (hi.max(lo) / lo).powf(part(i))).round()
        }
    };
    let mut out: Vec<f64> = (0..n.max(2)).map(at).collect();
    out.dedup();
    out
}
