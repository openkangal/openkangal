// SPDX-License-Identifier: AGPL-3.0-or-later
//! A shop as text: a file `.kshop` and the user's settings
//! (docs/design/manufacturability.md, "The values of a shop").

use super::{Limit, Shop, ShopError, Tables};
use kangal_base::name::ending::SHOP;
use kangal_base::price::Price;
use kangal_base::workshop::SHOP_VERSION;
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

type Prices = BTreeMap<String, Price>;

fn read_prices(all: &Value, member: &'static str) -> Result<Prices, ShopError> {
    let Some(own) = all.get(member) else {
        return Ok(Prices::new());
    };
    let read: Prices = serde_json::from_value(own.clone()).map_err(|_| ShopError::Range(member))?;
    match read.values().all(Price::is_sound) {
        true => Ok(read),
        false => Err(ShopError::Range(member)),
    }
}

impl Shop {
    pub fn to_text(&self) -> String {
        let mut out = json!({ SHOP: SHOP_VERSION, "name": self.name, "values": self.own });
        if !self.currency.is_empty() {
            out["currency"] = json!(self.currency);
        }
        let prices = [
            ("prices", &self.prices),
            ("materials", &self.materials),
            ("rates", &self.rates),
        ];
        for (member, own) in prices.into_iter().filter(|p| !p.1.is_empty()) {
            out[member] = json!(own);
        }
        if !self.tables.is_empty() {
            out["tables"] = json!(self.tables);
        }
        out.to_string()
    }

    /// Reads [`Self::to_text`]. A value that cannot be is refused by name.
    pub fn from_text(text: &str) -> Result<Shop, ShopError> {
        let all: Value = serde_json::from_str(text.trim_start_matches('\u{feff}'))
            .map_err(|_| ShopError::NotAShop)?;
        if all.get(SHOP).and_then(Value::as_u64).is_none() {
            return Err(ShopError::NotAShop);
        }
        let values = all.get("values").and_then(Value::as_object);
        let word = |member: &str| all[member].as_str().unwrap_or_default().to_owned();
        let mut shop = Shop {
            name: word("name"),
            currency: word("currency"),
            rates: read_prices(&all, "rates")?,
            materials: read_prices(&all, "materials")?,
            prices: read_prices(&all, "prices")?,
            tables: Tables::read(&all)?,
            own: Map::new(),
        };
        for (key, value) in values.ok_or(ShopError::NotAShop)? {
            match Limit::ALL.iter().find(|l| l.about().key == key) {
                Some(limit) => {
                    let value = value.as_f64().unwrap_or(f64::NAN);
                    shop.set(*limit, value)?;
                }
                None => drop(shop.own.insert(key.clone(), value.clone())),
            }
        }
        Ok(shop)
    }
}
