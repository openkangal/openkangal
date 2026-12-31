// SPDX-License-Identifier: AGPL-3.0-or-later
//! Prices as the tables of the windows show and take them
//! (docs/design/cost.md, "A price"): what one is for, for how much of it, in
//! what money, from when and from whom.

use crate::i18n::{tr, Lang};
use crate::platform::now_utc;
use crate::price::{Per, Price};
use kangal_make::{Limit, Shop};

/// What has a price or another value in a shop.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Of {
    Limit(Limit),
    /// A material by its name.
    Material(String),
    /// A unit of another money.
    Money(String),
}

/// Today, as prices are dated; empty where there is no clock.
pub fn today() -> String {
    let now = now_utc().unwrap_or_default();
    now.split('T').next().unwrap_or_default().to_owned()
}

impl Of {
    pub fn is_price(&self) -> bool {
        match self {
            Of::Limit(l) => l.is_price(),
            Of::Material(_) | Of::Money(_) => true,
        }
    }

    /// Can it be asked for a length, an area or a piece of stock?
    pub fn is_material(&self) -> bool {
        match self {
            Of::Limit(l) => l.is_material(),
            Of::Material(_) => true,
            Of::Money(_) => false,
        }
    }

    pub fn price(&self, shop: &Shop) -> Price {
        match self {
            Of::Limit(l) => shop.price(*l),
            Of::Material(name) => shop.materials.get(name).cloned().unwrap_or_default(),
            Of::Money(code) => shop.rates.get(code).cloned().unwrap_or_default(),
        }
    }

    /// False: it cannot be this price.
    pub fn set_price(&self, shop: &mut Shop, price: Price) -> bool {
        if !price.is_sound() || !self.is_material() && matches!(price.per, Per::Stock(_)) {
            return false;
        }
        match self {
            Of::Limit(l) => return shop.set_price(*l, price),
            Of::Material(name) => shop.materials.insert(name.clone(), price),
            Of::Money(code) => shop.rates.insert(code.clone(), price),
        };
        true
    }

    /// The user typed an amount, today; empty: it is not known.
    pub fn set_amount(&self, shop: &mut Shop, amount: Option<f64>) -> bool {
        let old = self.price(shop);
        if old.amount == amount {
            return true;
        }
        let new = match amount {
            Some(_) => Price {
                amount,
                date: today(),
                source: String::new(),
                ..old
            },
            None => Price {
                per: old.per,
                ..Price::default()
            },
        };
        self.set_price(shop, new)
    }
}

/// `kg`, or `2000 x 1000 x 3 mm` for a piece of stock.
pub fn per_text(per: Per, lang: Lang) -> String {
    match per {
        Per::Kilogram => "kg".to_owned(),
        Per::Metre => "m".to_owned(),
        Per::SquareMetre => "m²".to_owned(),
        Per::Hour => "h".to_owned(),
        Per::Piece => tr(lang, "make_per_piece").to_owned(),
        Per::Stock(size) => {
            let sides = size.map(|s| crate::command::number_text(s, 3));
            format!("{} mm", sides.join(" x "))
        }
    }
}

/// Reads [`per_text`]; a stock size in mm, a side of 0 as large as needed.
pub fn per_of(text: &str, lang: Lang) -> Option<Per> {
    let text = text.trim().to_lowercase();
    match text.as_str() {
        "kg" => return Some(Per::Kilogram),
        "m" => return Some(Per::Metre),
        "m²" | "m2" => return Some(Per::SquareMetre),
        "h" => return Some(Per::Hour),
        t if t == tr(lang, "make_per_piece").to_lowercase() => return Some(Per::Piece),
        _ => {}
    }
    let sides = text.trim_end_matches("mm").split(['x', '×', '*']);
    let sides: Result<Vec<f64>, _> = sides.map(|s| s.trim().parse::<f64>()).collect();
    let mut size = [0.0; 3];
    let sides = sides.ok().filter(|s| (2..=3).contains(&s.len()))?;
    size[..sides.len()].copy_from_slice(&sides);
    let per = Per::Stock(size);
    Price::new(0.0, per).is_sound().then_some(per)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quantities_and_stock_sizes_are_read_as_they_are_written() {
        crate::i18n::set_texts(|_| None);
        let all = [
            Per::Kilogram,
            Per::Metre,
            Per::SquareMetre,
            Per::Hour,
            Per::Piece,
            Per::Stock([2000.0, 1000.0, 1.5]),
        ];
        for per in all {
            assert_eq!(per_of(&per_text(per, Lang::En), Lang::En), Some(per));
        }
        let bar = Per::Stock([3000.0, 50.0, 0.0]);
        assert_eq!(per_of("3000x50", Lang::En), Some(bar));
        assert_eq!(per_of("a sheet", Lang::En), None);
        assert_eq!(per_of("-1 x 5", Lang::En), None);
    }

    #[test]
    fn an_amount_that_goes_takes_what_was_said_of_it_along() {
        let mut shop = Shop::default();
        let of = Of::Limit(Limit::PriceSteel);
        let asked = Price {
            source: "an offer".into(),
            ..Price::new(4.0, Per::Metre)
        };
        assert!(of.set_price(&mut shop, asked.clone()));
        assert!(of.set_amount(&mut shop, Some(4.0)));
        assert_eq!(of.price(&shop), asked, "the same amount changes nothing");
        assert!(of.set_amount(&mut shop, Some(5.0)));
        assert!(of.price(&shop).source.is_empty());
        assert!(of.set_amount(&mut shop, None));
        assert!(!shop.is_changed(Limit::PriceSteel) || of.price(&shop).per == Per::Metre);
        assert!(!of.set_amount(&mut shop, Some(-1.0)));
        let stock = Price::new(1.0, Per::Stock([1.0, 1.0, 1.0]));
        assert!(!Of::Money("USD".into()).set_price(&mut shop, stock));
    }
}
