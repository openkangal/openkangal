// SPDX-License-Identifier: AGPL-3.0-or-later
//! A price (docs/design/cost.md, "A price"): the one notion of it in the
//! program, for a shop, a part and an item of a catalogue. It says for what
//! quantity it is asked, in what money, from when and from whom it is; one
//! that is not known has no amount, which is not the same as 0.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The quantity a price is asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Per {
    #[default]
    Kilogram,
    /// Of a bar or profile.
    Metre,
    SquareMetre,
    Hour,
    /// A whole thing: a bought part, a mould, one unit of another money.
    Piece,
    /// A piece of stock of this size, mm: a sheet, a bar, a plate. A side of
    /// 0 is as large as needed.
    Stock([f64; 3]),
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Price {
    /// None: it is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub amount: Option<f64>,
    #[serde(default)]
    pub per: Per,
    /// `EUR`; empty: that of the one who reads it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub currency: String,
    /// When it was asked, as the user wrote it: `2026-12-27`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    /// Who asked it: a supplier, an offer, a page.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub source: String,
}

/// Why an amount of money is not known.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Unknown {
    /// Nobody gave the price.
    NotGiven,
    /// It is in this money, and what that is worth is not given.
    Rate(String),
    /// The blank is larger than the piece of stock.
    Fit,
    /// It is asked for a quantity that says nothing here.
    Per,
}

/// What a unit of other moneys is worth.
pub type Rates = BTreeMap<String, Price>;

impl Price {
    pub fn new(amount: f64, per: Per) -> Price {
        Price {
            amount: Some(amount),
            per,
            ..Price::default()
        }
    }

    /// Can it be a price? One that is not known can.
    pub fn is_sound(&self) -> bool {
        let sides = match self.per {
            Per::Stock(size) => size,
            _ => [0.0; 3],
        };
        let sound = |v: f64| v.is_finite() && v >= 0.0;
        self.amount.is_none_or(sound) && sides.into_iter().all(sound)
    }

    /// The amount in `currency`, with what other moneys are worth in it.
    pub fn amount_in(&self, currency: &str, rates: &Rates) -> Result<f64, Unknown> {
        let amount = self.amount.ok_or(Unknown::NotGiven)?;
        if self.currency.is_empty() || self.currency == currency {
            return Ok(amount);
        }
        let rate = rates.get(&self.currency).and_then(|r| r.amount);
        let rate = rate.ok_or_else(|| Unknown::Rate(self.currency.clone()))?;
        Ok(amount * rate)
    }
}

/// Amounts added up, some of which may not be known.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sum {
    /// Of those that are known.
    pub known: f64,
    /// So many are not.
    pub unknown: usize,
}

impl Sum {
    pub fn add(&mut self, amount: Option<f64>, times: f64) {
        match amount {
            Some(v) => self.known += v * times,
            None => self.unknown += 1,
        }
    }

    /// None: it is only `known` at least.
    pub fn whole(&self) -> Option<f64> {
        (self.unknown == 0).then_some(self.known)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_price_in_other_money_needs_its_rate() {
        let price = Price {
            currency: "USD".into(),
            ..Price::new(10.0, Per::Kilogram)
        };
        let mut rates = Rates::new();
        assert_eq!(price.amount_in("USD", &rates), Ok(10.0));
        let missing = Unknown::Rate("USD".into());
        assert_eq!(price.amount_in("EUR", &rates), Err(missing));
        rates.insert("USD".into(), Price::new(0.5, Per::Piece));
        assert_eq!(price.amount_in("EUR", &rates), Ok(5.0));
        let nobody = Price::default().amount_in("EUR", &rates);
        assert_eq!(nobody, Err(Unknown::NotGiven));
    }

    #[test]
    fn what_is_not_known_is_left_out_of_the_file_and_is_no_zero() {
        let text = serde_json::to_string(&Price::default()).unwrap();
        assert_eq!(text, r#"{"per":"Kilogram"}"#);
        let sheet = Price::new(0.0, Per::Stock([2000.0, 1000.0, 3.0]));
        let back = serde_json::to_string(&sheet).unwrap();
        assert_eq!(serde_json::from_str::<Price>(&back).unwrap(), sheet);
        assert!(sheet.is_sound() && !Price::new(-1.0, Per::Hour).is_sound());
        let mut sum = Sum::default();
        sum.add(Some(2.0), 3.0);
        assert_eq!(sum.whole(), Some(6.0));
        sum.add(None, 1.0);
        assert_eq!((sum.whole(), sum.known), (None, 6.0));
    }
}
