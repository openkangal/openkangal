// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an item costs, as the price every part of the program works with
//! ([`Price`], docs/design/cost.md): made here alone, from the columns that
//! hold the price, its source and its date.

use super::{Catalogue, Role};
use kangal_base::price::{Per, Price};

/// The money and the quantity in the unit of a price: `EUR`, `EUR/kg`,
/// `EUR/100` (for a hundred pieces, `share` 0.01).
struct Asked {
    currency: String,
    per: Per,
    share: f64,
}

fn asked(unit: &str) -> Asked {
    let of = |currency: &str, per, share| Asked {
        currency: currency.trim().to_owned(),
        per,
        share,
    };
    let Some((currency, per)) = unit.split_once('/') else {
        return of(unit, Per::Piece, 1.0);
    };
    let per = per.trim();
    match per.to_lowercase().as_str() {
        "kg" => of(currency, Per::Kilogram, 1.0),
        "m" => of(currency, Per::Metre, 1.0),
        "m2" | "m\u{b2}" => of(currency, Per::SquareMetre, 1.0),
        "h" => of(currency, Per::Hour, 1.0),
        "piece" | "pc" | "pcs" | "each" => of(currency, Per::Piece, 1.0),
        _ => match per.parse::<f64>() {
            Ok(n) if n.is_finite() && n > 0.0 => of(currency, Per::Piece, 1.0 / n),
            // A word nobody can count by stays part of the money.
            _ => of(unit, Per::Piece, 1.0),
        },
    }
}

impl Catalogue {
    /// What item `item` costs. A price that is not known has no amount.
    pub fn price(&self, item: usize) -> Price {
        let text = |role| {
            let cell = self.with_role(role).and_then(|c| self.cell(item, c));
            cell.map_or_else(String::new, ToString::to_string)
        };
        let at = self.with_role(Role::Price);
        let asked = asked(at.map_or("", |c| &self.columns[c].unit));
        Price {
            amount: at
                .and_then(|c| self.number(item, c))
                .map(|v| v * asked.share),
            per: asked.per,
            currency: asked.currency,
            date: text(Role::Date),
            source: text(Role::Source),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::read::from_text;
    use super::*;

    #[test]
    fn the_columns_of_an_item_make_its_price() {
        let text = "Name,Price (EUR/100),Source,Date\nM6x20,12,Offer 7,2026-12-01\nM6x25,,,\n";
        let c = from_text(text).unwrap();
        let price = c.price(0);
        assert_eq!(price.amount.map(|v| (v * 1e6).round() / 1e6), Some(0.12));
        assert_eq!((price.per, price.currency.as_str()), (Per::Piece, "EUR"));
        assert_eq!((&*price.source, &*price.date), ("Offer 7", "2026-12-01"));
        assert_eq!(c.price(1).amount, None, "not known, not 0");
    }

    #[test]
    fn the_unit_says_for_what_quantity() {
        let per = |unit: &str| asked(unit).per;
        assert_eq!(per("EUR"), Per::Piece);
        assert_eq!(per("USD/kg"), Per::Kilogram);
        assert_eq!(per("EUR / m"), Per::Metre);
        assert_eq!(asked("EUR/box").currency, "EUR/box");
    }
}
