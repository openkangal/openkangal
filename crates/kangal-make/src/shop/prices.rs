// SPDX-License-Identifier: AGPL-3.0-or-later
//! The prices of a shop (docs/design/cost.md): each belongs to one of the
//! values that are money, or to a material by its name.

use super::{Limit, Shop, Unit};
use kangal_base::price::{Per, Price, Unknown};

/// The prices of what is cut from stock: those for a kind of material, which
/// that of the material itself goes before. A mould is filled with grains or
/// melt, and a printer with its own material: these are asked for apart.
const FROM_STOCK: [Limit; 4] = [
    Limit::PriceLight,
    Limit::PriceSteel,
    Limit::PricePlastic,
    Limit::SheetPrice,
];

impl Limit {
    pub const fn is_price(self) -> bool {
        self.usual_per().is_some()
    }

    /// What the price is asked for unless the user says otherwise.
    pub const fn usual_per(self) -> Option<Per> {
        match self.about().unit {
            Unit::Money => Some(Per::Piece),
            Unit::MoneyPerHour => Some(Per::Hour),
            Unit::MoneyPerKilogram => Some(Per::Kilogram),
            Unit::MoneyPerArea => Some(Per::SquareMetre),
            _ => None,
        }
    }

    /// Is it one of the prices that go by the kind of material a part is cut
    /// from ([`Shop::for_material`])?
    pub fn is_from_stock(self) -> bool {
        FROM_STOCK.contains(&self)
    }

    /// Is it the price of a raw material, which can also be asked for a
    /// length, an area or a piece of stock?
    pub const fn is_material(self) -> bool {
        matches!(self.about().unit, Unit::MoneyPerKilogram)
    }
}

impl Shop {
    /// The price `limit` stands for; one without an amount when the shop has
    /// none.
    pub fn price(&self, limit: Limit) -> Price {
        let own = self.prices.get(limit.about().key).cloned();
        own.unwrap_or_else(|| Price {
            per: limit.usual_per().unwrap_or_default(),
            ..Price::default()
        })
    }

    /// Takes `price` for `limit`; one without an amount, a date and a source
    /// is forgotten. False: it cannot be a price, or `limit` is none.
    pub fn set_price(&mut self, limit: Limit, price: Price) -> bool {
        let Some(per) = limit.usual_per() else {
            return false;
        };
        let fits = price.per == per || limit.is_material() && price.per != Per::Hour;
        if !(fits && price.is_sound()) {
            return false;
        }
        let key = limit.about().key;
        let empty = Price {
            per,
            ..Price::default()
        };
        if price == empty {
            self.prices.remove(key);
        } else {
            self.prices.insert(key.to_owned(), price);
        }
        true
    }

    /// Another amount: what was known of the old one is not true of it.
    pub(super) fn ask(&mut self, limit: Limit, amount: f64) {
        let old = self.price(limit);
        if old.amount != Some(amount) {
            let new = Price {
                per: old.per,
                currency: old.currency,
                ..Price::new(amount, old.per)
            };
            self.prices.insert(limit.about().key.to_owned(), new);
        }
    }

    /// The amount of a price in the money of the shop.
    pub fn amount(&self, limit: Limit) -> Result<f64, Unknown> {
        let own = self.prices.get(limit.about().key);
        own.ok_or(Unknown::NotGiven)?
            .amount_in(&self.currency, &self.rates)
    }

    /// The same shop when a part is of the material `name`: what it asks for
    /// that very material stands in the place of the prices for its kind.
    pub fn for_material(&self, name: &str) -> Shop {
        let mut out = self.clone();
        if let Some(price) = self.materials.get(name) {
            for limit in FROM_STOCK {
                out.set_price(limit, price.clone());
            }
        }
        out
    }
}
