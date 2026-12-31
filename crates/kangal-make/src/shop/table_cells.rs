// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of a shop as cells: what the columns of each are, and reading
//! and writing one. The window and the reader of spreadsheets share it.

use super::{TableKind, Tables};
use kangal_base::workshop::{Legs, StampForm, Way};

/// What the cells of a column hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    Text,
    /// mm
    Length,
    /// Degrees.
    Angle,
    /// A number without a unit.
    Number,
    /// mm, several.
    Lengths,
    /// mm by mm, several.
    Pairs,
    Way,
    Legs,
    /// What a punch makes.
    Form,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Column {
    /// Its name in a spreadsheet, and of its text.
    pub key: &'static str,
    pub holds: Holds,
}

/// What stands in a cell.
#[derive(Clone, Debug, PartialEq)]
pub enum Datum {
    Text(String),
    /// None: nothing is said.
    Number(Option<f64>),
    Numbers(Vec<f64>),
    Pairs(Vec<[f64; 2]>),
    Way(Way),
    Legs(Legs),
    Form(StampForm),
}

const fn c(key: &'static str, holds: Holds) -> Column {
    Column { key, holds }
}

const GAUGES: &[Column] = &[
    c("name", Holds::Text),
    c("material", Holds::Text),
    c("thickness", Holds::Length),
    c("radii", Holds::Lengths),
    c("sheets", Holds::Pairs),
];
const BENDS: &[Column] = &[
    c("name", Holds::Text),
    c("material", Holds::Text),
    c("thickness", Holds::Length),
    c("radius", Holds::Length),
    c("angle", Holds::Angle),
    c("way", Holds::Way),
    c("value", Holds::Length),
    c("legs", Holds::Legs),
    c("die", Holds::Length),
    c("source", Holds::Text),
    c("date", Holds::Text),
];
const DIES: &[Column] = &[
    c("name", Holds::Text),
    c("width", Holds::Length),
    c("from", Holds::Length),
    c("to", Holds::Length),
];
const TUBE_DIES: &[Column] = &[
    c("name", Holds::Text),
    c("diameter", Holds::Length),
    c("radius", Holds::Length),
    c("from", Holds::Length),
    c("to", Holds::Length),
    c("straight", Holds::Length),
];
const CUTTERS: &[Column] = &[c("name", Holds::Text), c("steps", Holds::Pairs)];
const PUNCHES: &[Column] = &[
    c("name", Holds::Text),
    c("form", Holds::Form),
    c("width", Holds::Length),
    c("length", Holds::Length),
    c("depth", Holds::Length),
    c("angle", Holds::Angle),
    c("foot", Holds::Length),
    c("top", Holds::Length),
];

const PRESS_PUNCHES: &[Column] = &[
    c("name", Holds::Text),
    c("front", Holds::Pairs),
    c("back", Holds::Pairs),
    c("piece", Holds::Length),
];

impl TableKind {
    pub fn columns(self) -> &'static [Column] {
        match self {
            TableKind::Gauges => GAUGES,
            TableKind::Bends => BENDS,
            TableKind::Dies => DIES,
            TableKind::TubeDies => TUBE_DIES,
            TableKind::Cutters => CUTTERS,
            TableKind::Punches => PUNCHES,
            TableKind::PressPunches => PRESS_PUNCHES,
        }
    }
}

impl Tables {
    /// What a cell holds: the value of a bend is a length or a factor, as its
    /// row says.
    pub fn holds(&self, kind: TableKind, row: usize, column: usize) -> Option<Holds> {
        let own = kind.columns().get(column)?;
        let factor = || self.bends.get(row).is_some_and(|b| b.way == Way::Factor);
        Some(
            match kind == TableKind::Bends && own.key == "value" && factor() {
                true => Holds::Number,
                false => own.holds,
            },
        )
    }

    pub fn cell(&self, kind: TableKind, row: usize, column: usize) -> Option<Datum> {
        let key = kind.columns().get(column)?.key;
        let text = |t: &String| Datum::Text(t.clone());
        let number = |v: f64| Datum::Number(Some(v));
        Some(match kind {
            TableKind::Gauges => {
                let g = self.gauges.get(row)?;
                match key {
                    "name" => text(&g.id),
                    "material" => text(&g.material),
                    "thickness" => number(g.thickness),
                    "radii" => Datum::Numbers(g.radii.clone()),
                    _ => Datum::Pairs(g.sheets.clone()),
                }
            }
            TableKind::Bends => {
                let b = self.bends.get(row)?;
                match key {
                    "name" => text(&b.id),
                    "material" => text(&b.material),
                    "thickness" => number(b.thickness),
                    "radius" => number(b.radius),
                    "angle" => number(b.angle),
                    "way" => Datum::Way(b.way),
                    "value" => number(b.value),
                    "legs" => Datum::Legs(b.legs),
                    "die" => Datum::Number(b.die),
                    "source" => text(&b.source),
                    _ => text(&b.date),
                }
            }
            TableKind::Dies => {
                let d = self.dies.get(row)?;
                match key {
                    "name" => text(&d.id),
                    "width" => number(d.width),
                    "from" => number(d.from),
                    _ => number(d.to),
                }
            }
            TableKind::TubeDies => {
                let d = self.tube_dies.get(row)?;
                match key {
                    "name" => text(&d.id),
                    "diameter" => number(d.diameter),
                    "radius" => number(d.radius),
                    "from" => number(d.from),
                    "to" => number(d.to),
                    _ => number(d.straight),
                }
            }
            TableKind::Cutters => {
                let t = self.cutters.get(row)?;
                match key {
                    "name" => text(&t.id),
                    _ => Datum::Pairs(t.steps.clone()),
                }
            }
            TableKind::Punches => {
                let p = self.punches.get(row)?;
                match key {
                    "name" => text(&p.id),
                    "form" => Datum::Form(p.form),
                    "width" => number(p.width),
                    "length" => number(p.length),
                    "depth" => number(p.depth),
                    "angle" => number(p.angle),
                    "foot" => number(p.foot),
                    _ => number(p.top),
                }
            }
            TableKind::PressPunches => {
                let p = self.press_punches.get(row)?;
                match key {
                    "name" => text(&p.id),
                    "front" => Datum::Pairs(p.front.clone()),
                    "back" => Datum::Pairs(p.back.clone()),
                    _ => number(p.piece),
                }
            }
        })
    }

    /// Writes a cell; `false`: it does not hold this. Whether the row as a
    /// whole can be, [`Tables::flaw`] says.
    pub fn set(&mut self, kind: TableKind, row: usize, column: usize, new: Datum) -> bool {
        let Some(key) = kind.columns().get(column).map(|c| c.key) else {
            return false;
        };
        if row >= self.len(kind) {
            return false;
        }
        if let ("name", Datum::Text(id)) = (key, &new) {
            return self.rename(kind, row, id.trim());
        }
        let place: &mut f64 = match kind {
            TableKind::Gauges => {
                let g = &mut self.gauges[row];
                match (key, new) {
                    ("material", Datum::Text(t)) => g.material = t,
                    ("thickness", Datum::Number(Some(v))) => g.thickness = v,
                    ("radii", Datum::Numbers(all)) => g.radii = all,
                    ("sheets", Datum::Pairs(all)) => g.sheets = all,
                    _ => return false,
                }
                return true;
            }
            TableKind::Bends => {
                let b = &mut self.bends[row];
                match (key, new) {
                    ("material", Datum::Text(t)) => b.material = t,
                    ("source", Datum::Text(t)) => b.source = t,
                    ("date", Datum::Text(t)) => b.date = t,
                    ("way", Datum::Way(w)) => b.way = w,
                    ("legs", Datum::Legs(l)) => b.legs = l,
                    ("die", Datum::Number(v)) => b.die = v,
                    ("thickness", Datum::Number(Some(v))) => b.thickness = v,
                    ("radius", Datum::Number(Some(v))) => b.radius = v,
                    ("angle", Datum::Number(Some(v))) => b.angle = v,
                    ("value", Datum::Number(Some(v))) => b.value = v,
                    _ => return false,
                }
                return true;
            }
            TableKind::Cutters => {
                let (true, Datum::Pairs(all)) = (key == "steps", new) else {
                    return false;
                };
                self.cutters[row].steps = all;
                return true;
            }
            TableKind::Punches => {
                let p = &mut self.punches[row];
                if let ("form", Datum::Form(f)) = (key, &new) {
                    p.form = *f;
                    return true;
                }
                match key {
                    "form" => return false,
                    "width" => &mut p.width,
                    "length" => &mut p.length,
                    "depth" => &mut p.depth,
                    "angle" => &mut p.angle,
                    "foot" => &mut p.foot,
                    _ => &mut p.top,
                }
            }
            TableKind::PressPunches => {
                let p = &mut self.press_punches[row];
                match (key, new) {
                    ("front", Datum::Pairs(all)) => p.front = all,
                    ("back", Datum::Pairs(all)) => p.back = all,
                    // Empty: one bar.
                    ("piece", Datum::Number(v)) => p.piece = v.unwrap_or(0.0),
                    _ => return false,
                }
                return true;
            }
            TableKind::Dies => {
                let d = &mut self.dies[row];
                match key {
                    "width" => &mut d.width,
                    "from" => &mut d.from,
                    _ => &mut d.to,
                }
            }
            TableKind::TubeDies => {
                let d = &mut self.tube_dies[row];
                match key {
                    "diameter" => &mut d.diameter,
                    "radius" => &mut d.radius,
                    "from" => &mut d.from,
                    "to" => &mut d.to,
                    _ => &mut d.straight,
                }
            }
        };
        let Datum::Number(Some(v)) = new else {
            return false;
        };
        *place = v;
        true
    }
}
