// SPDX-License-Identifier: AGPL-3.0-or-later
//! Items one can buy, as something a design is driven by
//! (docs/design/market-items.md): a [`Catalogue`] holds those of one kind
//! with what is known of them, [`need`] says which of them fit, [`choose`]
//! takes one. The blocks are in [`block`] and [`standard`].

pub mod block;
pub mod bought;
pub mod choose;
pub mod edit;
pub mod need;
pub mod price;
pub mod read;
pub mod standard;
mod store;
#[cfg(test)]
mod tests;

pub use bought::Bought;
pub use edit::CatalogueEdit;
pub use store::{kept, of_node, written};

use crate::params::expr::{Dim, UnitLit};
use serde::{Deserialize, Serialize};

/// The most items and columns of a catalogue, as of a design table.
pub const MAX_ITEMS: usize = crate::params::table::MAX_ROWS;
pub const MAX_COLUMNS: usize = crate::params::table::MAX_COLUMNS;
/// The longest name of an item or a column, in characters.
pub const MAX_NAME: usize = 80;

/// What a cell holds. A cell without a value is `None`: not known, never 0.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Cell {
    Number(f64),
    Text(String),
}

impl std::fmt::Display for Cell {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Cell::Number(v) => v.fmt(f),
            Cell::Text(t) => f.write_str(t),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    #[default]
    Number,
    Text,
}

/// What a column says of an item beyond its properties: what an order, a sum
/// of masses or a doubt about a number needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Maker,
    OrderNumber,
    Mass,
    /// The unit of the column is the currency, with what it is asked for: `EUR`
    /// a piece, `EUR/kg`, `EUR/m`, `EUR/100` for a hundred (price.rs).
    Price,
    /// Where the data comes from: a sheet, a page, a link.
    Source,
    /// When it was taken from there.
    Date,
}

impl Role {
    pub const ALL: [Role; 6] = [
        Role::Maker,
        Role::OrderNumber,
        Role::Mass,
        Role::Price,
        Role::Source,
        Role::Date,
    ];

    /// The kind of value it has.
    pub fn kind(self) -> Kind {
        match self {
            Role::Mass | Role::Price => Kind::Number,
            _ => Kind::Text,
        }
    }

    /// The words a column is known by.
    fn words(self) -> &'static [&'static str] {
        match self {
            Role::Maker => &["maker", "manufacturer", "brand"],
            Role::OrderNumber => &["order number", "part number", "article number", "sku"],
            Role::Mass => &["mass", "weight"],
            Role::Price => &["price", "cost"],
            Role::Source => &["source", "data sheet", "datasheet", "link", "url"],
            Role::Date => &["date"],
        }
    }

    /// What a column headed `name` is.
    pub fn of_name(name: &str) -> Option<Role> {
        let name = name.trim().to_lowercase().replace('_', " ");
        let mut all = Role::ALL.into_iter();
        all.find(|r| r.words().contains(&name.as_str()))
    }
}

/// In what the wires of a graph carry angles: the graph of a part in radians,
/// a design graph in degrees.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Angles {
    #[default]
    Radians,
    Degrees,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Column {
    pub name: String,
    #[serde(default, skip_serializing_if = "is_number")]
    pub kind: Kind,
    /// As it is written on a sheet: mm, g, rpm, EUR. Empty: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub role: Option<Role>,
}

fn is_number(kind: &Kind) -> bool {
    *kind == Kind::Number
}

impl Column {
    /// A column headed `name`, with the role its name says.
    pub fn new(name: &str, kind: Kind, unit: &str) -> Column {
        Column {
            name: name.to_owned(),
            kind,
            unit: unit.to_owned(),
            role: Role::of_name(name).filter(|r| r.kind() == kind),
        }
    }

    /// Its unit, where the program can compute with it. A scale whose zero is
    /// not nothing (°C) stays a plain number.
    pub fn unit_lit(&self) -> Option<UnitLit> {
        let of_number = (self.kind == Kind::Number).then(|| UnitLit::from_name(&self.unit))?;
        of_number.filter(|u| !u.is_scale())
    }

    /// The number a graph works with: a length in mm and an angle in its
    /// `angles`; any other as it is written.
    pub fn in_graph(&self, v: f64, angles: Angles) -> f64 {
        match self.unit_lit() {
            Some(u) if u.dim() == Dim::LENGTH => u.value(v),
            Some(u) if u.dim() == Dim::ANGLE => match angles {
                Angles::Radians => u.value(v),
                Angles::Degrees => u.value(v).to_degrees(),
            },
            _ => v,
        }
    }

    /// The unit of [`Column::in_graph`].
    pub fn unit_in_graph(&self) -> &str {
        match self.unit_lit().map(UnitLit::dim) {
            Some(d) if d == Dim::LENGTH => "mm",
            Some(d) if d == Dim::ANGLE => "the angle unit of the graph",
            _ => &self.unit,
        }
    }

    /// `172 g`.
    pub fn written(&self, cell: &Cell) -> String {
        match (cell, self.unit.as_str()) {
            (_, "") | (Cell::Text(_), _) => cell.to_string(),
            (_, unit) => format!("{cell} {unit}"),
        }
    }

    /// The header of the column in a text: `Mass (g)`.
    pub fn header(&self) -> String {
        match self.unit.as_str() {
            "" => self.name.clone(),
            unit => format!("{} ({unit})", self.name),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Item {
    pub name: String,
    /// One for each column.
    pub cells: Vec<Option<Cell>>,
}

/// The items of one kind.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Catalogue {
    /// What they are, in the words of the user. May be empty.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    #[serde(default)]
    pub columns: Vec<Column>,
    #[serde(default)]
    pub items: Vec<Item>,
    /// The file it was read from. It is read again only when a user says so.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// Do two names mean the same?
pub(crate) fn same(a: &str, b: &str) -> bool {
    a.trim().to_lowercase() == b.trim().to_lowercase()
}

impl Catalogue {
    /// The column of this name, any case.
    pub fn column(&self, name: &str) -> Option<usize> {
        self.columns.iter().position(|c| same(&c.name, name))
    }

    /// The column with `role`.
    pub fn with_role(&self, role: Role) -> Option<usize> {
        self.columns.iter().position(|c| c.role == Some(role))
    }

    /// The item of this name, else of this order number.
    pub fn item(&self, name: &str) -> Option<usize> {
        let named = self.items.iter().position(|i| same(&i.name, name));
        named.or_else(|| {
            let orders = self.with_role(Role::OrderNumber)?;
            let is_own = |i: &Item| {
                let own = i.cells.get(orders).and_then(Option::as_ref);
                own.is_some_and(|c| same(&c.to_string(), name))
            };
            self.items.iter().position(is_own)
        })
    }

    pub fn cell(&self, item: usize, column: usize) -> Option<&Cell> {
        self.items.get(item)?.cells.get(column)?.as_ref()
    }

    pub fn number(&self, item: usize, column: usize) -> Option<f64> {
        match self.cell(item, column)? {
            Cell::Number(v) => Some(*v),
            Cell::Text(_) => None,
        }
    }

    /// Is every row as long as the columns, and is it within the limits? One
    /// from a file may be anything.
    pub fn check(&self) -> Result<(), String> {
        if self.items.len() > MAX_ITEMS || self.columns.len() > MAX_COLUMNS {
            return Err(format!(
                "a catalogue has at most {MAX_ITEMS} items and {MAX_COLUMNS} columns"
            ));
        }
        let width = self.columns.len();
        match self.items.iter().find(|i| i.cells.len() != width) {
            Some(i) => Err(format!("the row of '{}' does not fit the columns", i.name)),
            None => Ok(()),
        }
    }
}
