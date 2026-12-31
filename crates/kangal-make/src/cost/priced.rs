// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an estimate costs with the prices of a shop (docs/design/cost.md):
//! what is not known is named, and never counts as 0.

use super::{Charge, Estimate, Item, Line};
use crate::shop::{Limit, Shop};
use kangal_base::price::{Sum, Unknown};

/// The parts a cost is told in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Share {
    /// Raw material with its waste, or the bought part.
    Material,
    /// The machines, for each piece.
    Work,
    /// The share of a piece in what is done once for the batch.
    Setup,
    /// The share of a piece in the mould.
    Tool,
    /// Work by hand and coats.
    Finishing,
}

impl Share {
    pub const ALL: [Share; 5] = [
        Share::Material,
        Share::Work,
        Share::Setup,
        Share::Tool,
        Share::Finishing,
    ];

    pub const fn key(self) -> &'static str {
        match self {
            Share::Material => "material",
            Share::Work => "work",
            Share::Setup => "setup",
            Share::Tool => "tool",
            Share::Finishing => "finishing",
        }
    }

    pub const fn of(item: Item) -> Share {
        match item {
            Item::Material | Item::Bought => Share::Material,
            Item::Setup => Share::Setup,
            Item::Tool => Share::Tool,
            Item::HandWork | Item::Coating => Share::Finishing,
            _ => Share::Work,
        }
    }
}

/// The money for one piece.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Priced {
    /// Line by line; none: a price it needs is not known.
    pub lines: Vec<(Item, Option<f64>)>,
    /// The prices that are not known, and why, each once.
    pub missing: Vec<(Limit, Unknown)>,
}

impl Priced {
    /// Of these lines; [`Sum::whole`] is none when one is not known.
    pub fn sum(&self, of: impl Fn(Item) -> bool) -> Sum {
        let mut out = Sum::default();
        let own = self.lines.iter().filter(|l| of(l.0));
        own.for_each(|l| out.add(l.1, 1.0));
        out
    }

    pub fn total(&self) -> Sum {
        self.sum(|_| true)
    }

    pub fn share(&self, share: Share) -> Sum {
        self.sum(|item| Share::of(item) == share)
    }
}

impl Estimate {
    fn cost_of(&self, line: &Line, shop: &Shop) -> Result<f64, (Limit, Unknown)> {
        let amount = |l: Limit| shop.amount(l).map_err(|why| (l, why));
        let hours = self.minutes_of(line) / 60.0;
        Ok(match &line.charge {
            Charge::Each(rate) | Charge::Batch(rate) => hours * amount(*rate)?,
            Charge::Stuff(blank, price) => {
                let money = amount(*price)?;
                let takes = blank.takes(shop.price(*price).per);
                takes.map_err(|why| (*price, why))? * money
            }
            Charge::Once(all) => {
                let mut whole = 0.0;
                for (count, price) in all.iter().filter(|a| a.0 > 0.0) {
                    whole += count * amount(*price)?;
                }
                whole / self.pieces
            }
            Charge::Area(area, price) => area * amount(*price)?,
            Charge::Piece(price) => amount(*price)?,
        })
    }

    pub fn priced(&self, shop: &Shop) -> Priced {
        let mut out = Priced::default();
        for line in &self.lines {
            let money = self.cost_of(line, shop);
            if let Err((limit, why)) = &money {
                if out.missing.iter().all(|m| m.0 != *limit) {
                    out.missing.push((*limit, why.clone()));
                }
            }
            out.lines.push((line.item, money.ok()));
        }
        out
    }
}
