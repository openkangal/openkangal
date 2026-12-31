// SPDX-License-Identifier: AGPL-3.0-or-later
//! The items a graph uses, for the part list (docs/design/market-items.md):
//! read from what the blocks of items gave in the last run, so a wire that
//! chooses another one or another count is followed.

use super::block::{CATALOGUE, COUNT, DATA};
use super::standard::{self, STANDARD};
use super::{kept, Catalogue, Role};
use crate::doc::{Document, FeatureKind};
use kangal_artisan::{Evaluation, Graph, Node, Value};
use kangal_base::price::{Per, Price};

/// An item and how much of it is used.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Bought {
    pub name: String,
    /// Empty: not known.
    pub maker: String,
    pub order: String,
    /// What kind of thing it is: the name of its catalogue.
    pub kind: String,
    /// So many pieces; of one sold by the metre, square metre or hour, so
    /// much of it.
    pub count: f64,
    /// Of one, kg. None: not known.
    pub mass: Option<f64>,
    pub price: Price,
}

/// So many of one item at most are listed: a wrong wire is no order.
const MOST: f64 = 1e6;

impl Bought {
    /// Is it counted in pieces?
    pub fn is_pieces(&self) -> bool {
        !matches!(self.price.per, Per::Metre | Per::SquareMetre | Per::Hour)
    }

    /// The pieces on the list: a length or an area is one line.
    pub fn pieces(&self) -> usize {
        match self.is_pieces() {
            true => self.count.ceil() as usize,
            false => 1,
        }
    }

    /// How much of it a line stands for, where that is no number of pieces:
    /// `2.4 m`.
    pub fn measure(&self) -> String {
        let unit = match self.price.per {
            Per::Metre => "m",
            Per::SquareMetre => "m\u{b2}",
            Per::Hour => "h",
            _ => return String::new(),
        };
        format!("{} {unit}", (self.count * 1e3).round() / 1e3)
    }

    /// What one line costs, in the money of its price. None: not known.
    pub fn cost(&self) -> Option<f64> {
        let price = self.price.amount?;
        match self.price.per {
            Per::Kilogram => Some(price * self.mass?),
            Per::Metre | Per::SquareMetre | Per::Hour => Some(price * self.count),
            Per::Piece | Per::Stock(_) => Some(price),
        }
    }

    fn is_same(&self, other: &Bought) -> bool {
        let one = |b: &Bought| Bought {
            count: 0.0,
            ..b.clone()
        };
        one(self) == one(other)
    }
}

/// Item `i` of `c`, `count` times.
fn of_catalogue(c: &Catalogue, i: usize, count: f64) -> Bought {
    let cell = |role| {
        let at = c.with_role(role)?;
        Some((&c.columns[at], c.cell(i, at)?, c.number(i, at)))
    };
    let text = |role| cell(role).map_or_else(String::new, |(_, v, _)| v.to_string());
    let mass = cell(Role::Mass).and_then(|(column, _, v)| Some(column.unit_lit()?.value(v?)));
    Bought {
        name: c.items[i].name.clone(),
        maker: text(Role::Maker),
        order: text(Role::OrderNumber),
        kind: c.name.clone(),
        count,
        mass,
        price: c.price(i),
    }
}

/// The items block `n` gave when it ran.
fn of_block(n: &Node, ev: &Evaluation) -> Vec<Bought> {
    let is_standard = n.ty == STANDARD;
    let c = match n.ty.as_str() {
        CATALOGUE => match n.options.get(DATA) {
            Some(Value::Text(t)) => kept(t),
            _ => return Vec::new(),
        },
        STANDARD => standard::of_node(n),
        _ => return Vec::new(),
    };
    let (Ok(c), Some(ran)) = (c, ev.nodes.get(&n.id)) else {
        return Vec::new();
    };
    let list = |port: &str| -> Vec<Value> {
        let tree = ran.output(port);
        tree.map_or_else(Vec::new, |t| t.values().cloned().collect())
    };
    let (items, counts) = (list("item"), list(COUNT));
    let (names, masses) = match is_standard {
        true => (list("designation"), list(standard::MASS)),
        false => Default::default(),
    };
    let mut out = Vec::new();
    for (k, item) in items.iter().enumerate() {
        let count = counts.get(k).and_then(Value::as_number).unwrap_or(1.0);
        let Some(i) = c.item(&item.to_string()).filter(|_| count > 0.0) else {
            continue;
        };
        let mut own = of_catalogue(&c, i, count.min(MOST));
        if let Some(name) = names.get(k) {
            own.name = name.to_string();
            own.mass = masses.get(k).and_then(Value::as_number);
        }
        out.push(own);
    }
    out
}

/// All items the graph uses, those of one kind together. `graph` is as it
/// ran, with its clusters opened.
pub fn bought(graph: &Graph, ev: &Evaluation) -> Vec<Bought> {
    let mut out: Vec<Bought> = Vec::new();
    for own in graph.nodes.iter().flat_map(|n| of_block(n, ev)) {
        add(&mut out, &own);
    }
    out
}

impl Document {
    /// The items the graphs of the part use; those of a deactivated one are
    /// not bought.
    pub fn bought(&self) -> Vec<Bought> {
        let mut out = Vec::new();
        for f in self.state.features.iter().filter(|f| !f.deactivated) {
            if let FeatureKind::Artisan(a) = &f.kind {
                a.results.bought.iter().for_each(|b| add(&mut out, b));
            }
        }
        out
    }
}

/// `own` more; those of one kind together.
fn add(all: &mut Vec<Bought>, own: &Bought) {
    match all.iter_mut().find(|b| b.is_same(own)) {
        Some(b) => b.count += own.count,
        None => all.push(own.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::read::from_text;
    use super::*;

    fn tube(price: &str) -> Bought {
        let text = format!("Name,Maker,Mass (g),Price ({price})\nT20,X,500,8\n");
        of_catalogue(&from_text(&text).unwrap(), 0, 2.4)
    }

    #[test]
    fn a_line_costs_by_the_piece_the_metre_or_the_kilogram() {
        let of = |unit: &str| {
            let b = tube(unit);
            (b.pieces(), b.cost(), b.measure())
        };
        assert_eq!(of("EUR"), (3, Some(8.0), String::new()));
        assert_eq!(of("EUR/m"), (1, Some(19.2), "2.4 m".to_owned()));
        assert_eq!(of("EUR/kg"), (3, Some(4.0), String::new()));
        assert_eq!(
            (tube("EUR").maker, tube("EUR").mass),
            ("X".into(), Some(0.5))
        );
    }

    #[test]
    fn a_price_nobody_gave_is_not_known() {
        let c = from_text("Name,Mass (kg),Price (EUR/kg)\nA,,5\nB,2,\n").unwrap();
        assert_eq!(of_catalogue(&c, 0, 1.0).cost(), None, "no mass");
        assert_eq!(of_catalogue(&c, 1, 1.0).cost(), None, "no price");
    }
}
