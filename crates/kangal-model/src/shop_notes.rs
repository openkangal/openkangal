// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the shop is told about a part or product and is kept with it: the
//! order its bends are made in, how each sheet looked when it was last ordered
//! (docs/design/sheet-order.md), its tool paths (docs/design/tool-paths.md).
//! None of it changes the part.

use crate::doc::FeatureId;
use crate::naming::{FaceName, SubName};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShopNotes {
    /// One for each sheet metal body whose order somebody chose.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bends: Vec<BendOrder>,
    /// The pieces cut files were written of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ordered: Vec<OrderedPiece>,
    /// Tool paths, in the order they are to be done.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub paths: Vec<KeptPath>,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// The bends of a body in the order they are made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct BendOrder {
    pub body: FeatureId,
    pub steps: Vec<BendStep>,
}

/// A bend as it was when the order was chosen; mm and radians.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BendStep {
    /// Its place among the bends of the body, from 0.
    pub bend: usize,
    pub up: bool,
    pub turn: f64,
    pub radius: f64,
    pub length: f64,
    /// How far the flat piece reaches from it to either side.
    pub reach: [f64; 2],
}

/// A piece as it was last ordered.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrderedPiece {
    /// The permanent id of its part.
    pub part: String,
    pub body: FeatureId,
    /// Changes when what is cut or bent does.
    pub print: String,
}

/// A tool path as its window had it. The path is made anew from this.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptPath {
    /// One of its own in the part.
    pub name: String,
    /// The id of the command.
    pub command: String,
    /// The face it was made on: the one that lies up, the one the part lies on, or
    /// the front on a lathe.
    pub face: FaceName,
    /// Of the part it was made for.
    pub print: String,
    /// Rows of its list that were left out, from 0.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<usize>,
    /// Faces the cutter keeps away from.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub away: Vec<SubName>,
    /// The most turns a minute chuck and part bear; a lathe needs it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most_turns: Option<f64>,
    /// The rows of the window, by key.
    pub rows: BTreeMap<String, KeptValue>,
}

/// The value of a row; lengths in mm, angles in radians.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum KeptValue {
    Length(f64),
    Angle(f64),
    Number(f64),
    Integer(i64),
    /// The place of the choice in its list, from 0.
    Choice(usize),
    Flag(bool),
    Text(String),
}

/// What a kept order is worth for the bends there are now.
#[derive(Clone, Debug, PartialEq)]
pub enum Kept {
    /// All bends are as they were.
    Same(Vec<usize>),
    /// The order, and the bends in it that are others now.
    Changed(Vec<usize>, Vec<usize>),
    /// There are more or fewer bends: the order says nothing.
    Other,
}

impl BendStep {
    fn is_like(&self, now: &BendStep) -> bool {
        let near = |a: f64, b: f64| (a - b).abs() < 1e-4;
        self.up == now.up
            && near(self.turn, now.turn)
            && near(self.radius, now.radius)
            && near(self.length, now.length)
            && near(self.reach[0], now.reach[0])
            && near(self.reach[1], now.reach[1])
    }
}

impl BendOrder {
    /// `now`: every bend there is, by its place.
    pub fn against(&self, now: &[BendStep]) -> Kept {
        let order: Vec<usize> = self.steps.iter().map(|s| s.bend).collect();
        let mut all = order.clone();
        all.sort_unstable();
        if !all.into_iter().eq(0..now.len()) {
            return Kept::Other;
        }
        let other = self.steps.iter().filter(|s| !s.is_like(&now[s.bend]));
        let other: Vec<usize> = other.map(|s| s.bend).collect();
        match other.is_empty() {
            true => Kept::Same(order),
            false => Kept::Changed(order, other),
        }
    }
}

impl ShopNotes {
    pub fn is_empty(&self) -> bool {
        *self == ShopNotes::default()
    }

    pub fn bends_of(&self, body: FeatureId) -> Option<&BendOrder> {
        self.bends.iter().find(|b| b.body == body)
    }

    pub fn put_bends(&mut self, order: BendOrder) {
        self.bends.retain(|b| b.body != order.body);
        self.bends.push(order);
    }

    /// The print of a piece when it was last ordered.
    pub fn print_of(&self, part: &str, body: FeatureId) -> Option<&str> {
        let mut all = self.ordered.iter();
        let found = all.find(|p| p.part == part && p.body == body);
        found.map(|p| p.print.as_str())
    }

    pub fn put_ordered(&mut self, piece: OrderedPiece) {
        let same = |p: &OrderedPiece| p.part == piece.part && p.body == piece.body;
        self.ordered.retain(|p| !same(p));
        self.ordered.push(piece);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(bend: usize, turn: f64) -> BendStep {
        BendStep {
            bend,
            up: true,
            turn,
            radius: 2.0,
            length: 60.0,
            reach: [20.0, 80.0],
        }
    }

    #[test]
    fn a_kept_order_tells_which_bend_changed() {
        let kept = BendOrder {
            body: FeatureId(5),
            steps: vec![step(1, 1.5), step(0, 1.5), step(2, 0.7)],
        };
        let now = [step(0, 1.5), step(1, 1.5), step(2, 0.7)];
        assert_eq!(kept.against(&now), Kept::Same(vec![1, 0, 2]));
        let turned = [step(0, 1.5), step(1, 1.2), step(2, 0.7)];
        let changed = Kept::Changed(vec![1, 0, 2], vec![1]);
        assert_eq!(kept.against(&turned), changed);
        assert_eq!(kept.against(&now[..2]), Kept::Other);
    }

    #[test]
    fn one_entry_is_kept_for_a_piece() {
        let mut notes = ShopNotes::default();
        assert!(notes.is_empty());
        for print in ["a", "b"] {
            notes.put_ordered(OrderedPiece {
                part: "p".into(),
                body: FeatureId(5),
                print: print.into(),
            });
        }
        assert_eq!(notes.ordered.len(), 1);
        assert_eq!(notes.print_of("p", FeatureId(5)), Some("b"));
        assert_eq!(notes.print_of("p", FeatureId(6)), None);
    }
}
