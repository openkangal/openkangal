// SPDX-License-Identifier: AGPL-3.0-or-later
//! A shop: what a workshop can do and what it asks for it. The values are
//! declared in [`table`]; a shop keeps only those it changed, so a better
//! default reaches who never chose.

mod file;
mod groups;
mod prices;
mod punch;
mod table;
mod table_cells;
mod tables;
mod tables_csv;

pub use groups::{MouldLimits, Moulding, PrintLimits, Printing, Stuff};
pub use punch::Punch;
pub use table::Limit;
pub use table_cells::{Column, Datum, Holds};
pub use tables::{Cutter, Die, RowFlaw, TableKind, Tables, TubeDie};
pub use tables_csv::{BadLine, Read, WhyBad};

use kangal_base::price::{Price, Rates};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

/// Where a value is used: a heading of the table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Area {
    Machining,
    Turning,
    Filament,
    Resin,
    Powder,
    Sheet,
    Tube,
    Moulding,
    Casting,
    /// By hand and by others, after the part is made.
    Finishing,
    /// Not made here.
    Bought,
    Batch,
}

impl Area {
    pub const fn key(self) -> &'static str {
        match self {
            Area::Machining => "machining",
            Area::Turning => "turning",
            Area::Filament => "filament",
            Area::Resin => "resin",
            Area::Powder => "powder",
            Area::Sheet => "sheet",
            Area::Tube => "tube",
            Area::Moulding => "moulding",
            Area::Casting => "casting",
            Area::Finishing => "finishing",
            Area::Bought => "bought",
            Area::Batch => "batch",
        }
    }
}

/// What a value is measured in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unit {
    /// mm
    Length,
    /// Degrees in a shop's table, radians in a [`crate::Finding`].
    Angle,
    /// So many times.
    Ratio,
    Count,
    Percent,
    /// mm³
    Volume,
    Minutes,
    Seconds,
    /// cm³ in a minute.
    VolumeRate,
    /// cm³ in an hour.
    SlowVolumeRate,
    /// cm² in a minute.
    AreaRate,
    /// mm in a minute.
    Feed,
    /// mm in an hour.
    Rise,
    /// In the money of the shop.
    Money,
    MoneyPerHour,
    MoneyPerKilogram,
    /// For a square metre.
    MoneyPerArea,
    /// kg/m³
    Density,
    /// N/mm²
    Pressure,
    /// s/mm²
    Cooling,
}

/// Where a default comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A page that was read for it.
    Read(&'static str),
    /// Common practice, not read from a page: to be set for the own shop.
    ToCheck,
    /// Nowhere: it is a price, and not known until the user gives it.
    Asked,
}

/// What is known of a value.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct About {
    pub limit: Limit,
    /// Its name in a file, and of its text.
    pub key: &'static str,
    pub area: Area,
    pub unit: Unit,
    pub default: f64,
    pub range: [f64; 2],
    pub source: Source,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShopError {
    /// Not the text of a shop.
    NotAShop,
    /// A value outside what it can be.
    Range(&'static str),
}

impl std::fmt::Display for ShopError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ShopError::NotAShop => write!(f, "this is no shop profile"),
            ShopError::Range(key) => write!(f, "the value of {key} cannot be that"),
        }
    }
}

impl std::error::Error for ShopError {}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shop {
    pub name: String,
    /// The money the estimates are in: `EUR`; empty: not said.
    pub currency: String,
    /// What other moneys are worth in it.
    pub rates: Rates,
    /// Prices of materials by their name; they go before those for a kind of
    /// material ([`Shop::for_material`]).
    pub materials: BTreeMap<String, Price>,
    /// The prices that are known, by the key of their [`Limit`].
    prices: BTreeMap<String, Price>,
    /// Its sheets, bends, dies and cutters.
    pub tables: Tables,
    /// The other values that are not the defaults, and those of a later
    /// version that this one does not know.
    own: Map<String, Value>,
}

impl Shop {
    /// The value of `limit`; of a price its amount, not a number when it is
    /// not known ([`Shop::price`] says more).
    pub fn get(&self, limit: Limit) -> f64 {
        let about = limit.about();
        if limit.is_price() {
            let known = self.prices.get(about.key).and_then(|p| p.amount);
            return known.unwrap_or(f64::NAN);
        }
        let own = self.own.get(about.key).and_then(Value::as_f64);
        own.unwrap_or(about.default)
    }

    pub fn set(&mut self, limit: Limit, value: f64) -> Result<(), ShopError> {
        let about = limit.about();
        let [lo, hi] = about.range;
        if !(value.is_finite() && (lo..=hi).contains(&value)) {
            return Err(ShopError::Range(about.key));
        }
        if limit.is_price() {
            self.ask(limit, value);
        } else if value == about.default {
            self.own.remove(about.key);
        } else {
            self.own.insert(about.key.to_owned(), json!(value));
        }
        Ok(())
    }

    /// Has it a value of its own, or a price that is known?
    pub fn is_changed(&self, limit: Limit) -> bool {
        let key = limit.about().key;
        self.own.contains_key(key) || self.prices.contains_key(key)
    }

    /// Back to the usual value; a price is not known any more.
    pub fn forget(&mut self, limit: Limit) {
        self.own.remove(limit.about().key);
        self.prices.remove(limit.about().key);
    }

    /// Has it any value of its own?
    pub fn is_any_changed(&self) -> bool {
        !self.own.is_empty()
    }

    /// Every value back to the usual one; the name and the prices stay.
    pub fn reset(&mut self) {
        self.own.clear();
    }
}
