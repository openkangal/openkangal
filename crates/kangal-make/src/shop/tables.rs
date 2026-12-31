// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of a shop (docs/design/manufacturability.md, "The tables of a
//! shop"): the sheets it has, the bends it measured, its dies and its cutters.
//! Every table is a list of rows with an id; a shop without them reads the
//! single values as before.

use super::{Limit, Punch as PressPunch, Shop, ShopError};
use kangal_base::workshop::{BendRow, Flaw, Gauge, Punch};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// Lengths that agree so well are equal, mm.
const SAME: f64 = 1e-3;

/// A die of the press brake.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Die {
    pub id: String,
    /// Its opening, mm.
    pub width: f64,
    /// The sheets it is used for, thinnest and thickest, mm.
    pub from: f64,
    pub to: f64,
}

/// A die of the tube bender.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TubeDie {
    pub id: String,
    /// The tube it takes, outside, mm.
    pub diameter: f64,
    /// Its wall, thinnest and thickest, mm; both 0: any.
    #[serde(default)]
    pub from: f64,
    #[serde(default)]
    pub to: f64,
    /// Of the middle line of the bend, mm.
    pub radius: f64,
    /// The straight it needs to hold on to, mm; 0: that of the single value.
    #[serde(default)]
    pub straight: f64,
}

/// An end mill as it stands out of the spindle: its cutting part, its neck and
/// its holder.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cutter {
    pub id: String,
    /// From the tip up: how long each step is and its diameter, mm.
    pub steps: Vec<[f64; 2]>,
}

impl Cutter {
    /// A straight one without an end, as the single value knows it.
    pub fn plain(diameter: f64) -> Cutter {
        Cutter {
            id: String::new(),
            steps: vec![[f64::INFINITY, diameter]],
        }
    }

    /// Of the part that cuts.
    pub fn radius(&self) -> f64 {
        self.steps.first().map_or(0.0, |s| 0.5 * s[1])
    }

    /// Its steps from the tip up: where each begins, and its radius.
    pub fn stations(&self) -> impl Iterator<Item = [f64; 2]> + '_ {
        self.steps.iter().scan(0.0_f64, |z, [long, diameter]| {
            let from = *z;
            *z += *long;
            Some([from, 0.5 * *diameter])
        })
    }

    /// How deep it gets where a wall stands `room` from its axis on both
    /// sides; `None`: not at all.
    pub fn deepest(&self, room: f64) -> Option<f64> {
        let wide = |r: f64| r > room * (1.0 + 1e-6);
        if self.steps.is_empty() || wide(self.radius()) {
            return None;
        }
        let stopped = self.stations().find(|s| wide(s[1])).map(|s| s[0]);
        Some(stopped.unwrap_or_else(|| self.steps.iter().map(|s| s[0]).sum()))
    }

    /// How deep it gets along a wall it cuts.
    pub fn along_wall(&self) -> f64 {
        self.deepest(self.radius()).unwrap_or(0.0)
    }

    pub fn is_sound(&self) -> bool {
        let good = |v: &f64| v.is_finite() && *v > 0.0;
        !self.steps.is_empty() && self.steps.iter().flatten().all(good)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Tables {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gauges: Vec<Gauge>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bends: Vec<BendRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dies: Vec<Die>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tube_dies: Vec<TubeDie>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cutters: Vec<Cutter>,
    /// What presses shapes into a sheet.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub punches: Vec<Punch>,
    /// Of the press brake.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub press_punches: Vec<PressPunch>,
    /// Tables of a later version, kept as they are.
    #[serde(flatten)]
    pub(super) others: Map<String, Value>,
}

/// One of the tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TableKind {
    Gauges,
    Bends,
    Dies,
    TubeDies,
    Cutters,
    Punches,
    PressPunches,
}

impl TableKind {
    pub const ALL: [TableKind; 7] = [
        TableKind::Gauges,
        TableKind::Bends,
        TableKind::Dies,
        TableKind::TubeDies,
        TableKind::Cutters,
        TableKind::Punches,
        TableKind::PressPunches,
    ];
}

/// Why a row cannot be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowFlaw {
    /// A size is missing or impossible.
    Size,
    /// Another row tells the same bend.
    Twice,
    Bend(Flaw),
}

impl Tables {
    pub fn is_empty(&self) -> bool {
        *self == Tables::default()
    }

    pub fn len(&self, kind: TableKind) -> usize {
        match kind {
            TableKind::Gauges => self.gauges.len(),
            TableKind::Bends => self.bends.len(),
            TableKind::Dies => self.dies.len(),
            TableKind::TubeDies => self.tube_dies.len(),
            TableKind::Cutters => self.cutters.len(),
            TableKind::Punches => self.punches.len(),
            TableKind::PressPunches => self.press_punches.len(),
        }
    }

    /// Why row `row` cannot be.
    pub fn flaw(&self, kind: TableKind, row: usize) -> Option<RowFlaw> {
        let good = |v: f64| v.is_finite() && v > 0.0;
        let range = |lo: f64, hi: f64| lo.is_finite() && hi.is_finite() && 0.0 <= lo && lo <= hi;
        let sound = match kind {
            TableKind::Gauges => self.gauges.get(row)?.is_sound(),
            TableKind::Dies => {
                let d = self.dies.get(row)?;
                good(d.width) && range(d.from, d.to) && good(d.to)
            }
            TableKind::TubeDies => {
                let d = self.tube_dies.get(row)?;
                let straight = d.straight.is_finite() && d.straight >= 0.0;
                good(d.diameter) && good(d.radius) && range(d.from, d.to) && straight
            }
            TableKind::Cutters => self.cutters.get(row)?.is_sound(),
            TableKind::Punches => self.punches.get(row)?.is_sound(),
            TableKind::PressPunches => self.press_punches.get(row)?.is_sound(),
            TableKind::Bends => {
                let b = self.bends.get(row)?;
                if let Err(why) = b.factor() {
                    return Some(RowFlaw::Bend(why));
                }
                let same = |(i, o): (usize, &BendRow)| i != row && o.same_bend(b);
                return (self.bends.iter().enumerate().any(same)).then_some(RowFlaw::Twice);
            }
        };
        (!sound).then_some(RowFlaw::Size)
    }

    /// Are all rows sound?
    pub fn is_sound(&self) -> bool {
        TableKind::ALL
            .iter()
            .all(|k| (0..self.len(*k)).all(|row| self.flaw(*k, row).is_none()))
    }

    /// Adds an empty row and gives its place.
    pub fn add(&mut self, kind: TableKind) -> usize {
        let id = self.free_id(kind);
        match kind {
            TableKind::Gauges => self.gauges.push(Gauge {
                id,
                ..Gauge::default()
            }),
            TableKind::Bends => self.bends.push(BendRow {
                id,
                angle: 90.0,
                ..BendRow::default()
            }),
            TableKind::Dies => self.dies.push(Die {
                id,
                ..Die::default()
            }),
            TableKind::TubeDies => self.tube_dies.push(TubeDie {
                id,
                ..TubeDie::default()
            }),
            TableKind::Cutters => self.cutters.push(Cutter {
                id,
                ..Cutter::default()
            }),
            TableKind::Punches => self.punches.push(Punch {
                id,
                ..Punch::default()
            }),
            TableKind::PressPunches => self.press_punches.push(PressPunch {
                id,
                ..PressPunch::default()
            }),
        }
        self.len(kind) - 1
    }

    pub fn remove(&mut self, kind: TableKind, row: usize) {
        if row >= self.len(kind) {
            return;
        }
        match kind {
            TableKind::Gauges => drop(self.gauges.remove(row)),
            TableKind::Bends => drop(self.bends.remove(row)),
            TableKind::Dies => drop(self.dies.remove(row)),
            TableKind::TubeDies => drop(self.tube_dies.remove(row)),
            TableKind::Cutters => drop(self.cutters.remove(row)),
            TableKind::Punches => drop(self.punches.remove(row)),
            TableKind::PressPunches => drop(self.press_punches.remove(row)),
        }
    }

    fn has_id(&self, kind: TableKind, id: &str) -> bool {
        match kind {
            TableKind::Gauges => self.gauges.iter().any(|r| r.id == id),
            TableKind::Bends => self.bends.iter().any(|r| r.id == id),
            TableKind::Dies => self.dies.iter().any(|r| r.id == id),
            TableKind::TubeDies => self.tube_dies.iter().any(|r| r.id == id),
            TableKind::Cutters => self.cutters.iter().any(|r| r.id == id),
            TableKind::Punches => self.punches.iter().any(|r| r.id == id),
            TableKind::PressPunches => self.press_punches.iter().any(|r| r.id == id),
        }
    }

    /// `1`, `2`, ...: the first no row has.
    fn free_id(&self, kind: TableKind) -> String {
        let names = (1..).map(|n: usize| n.to_string());
        let mut free = names.skip_while(|id| self.has_id(kind, id));
        free.next().unwrap_or_default()
    }

    /// Gives a row a name of its own; `false`: another row has it.
    pub fn rename(&mut self, kind: TableKind, row: usize, id: &str) -> bool {
        let old = match kind {
            TableKind::Gauges => self.gauges.get(row).map(|r| r.id.clone()),
            TableKind::Bends => self.bends.get(row).map(|r| r.id.clone()),
            TableKind::Dies => self.dies.get(row).map(|r| r.id.clone()),
            TableKind::TubeDies => self.tube_dies.get(row).map(|r| r.id.clone()),
            TableKind::Cutters => self.cutters.get(row).map(|r| r.id.clone()),
            TableKind::Punches => self.punches.get(row).map(|r| r.id.clone()),
            TableKind::PressPunches => self.press_punches.get(row).map(|r| r.id.clone()),
        };
        if old.as_deref() == Some(id) {
            return true;
        }
        if old.is_none() || id.is_empty() || self.has_id(kind, id) {
            return false;
        }
        let id = id.to_owned();
        match kind {
            TableKind::Gauges => self.gauges[row].id = id,
            TableKind::Bends => self.bends[row].id = id,
            TableKind::Dies => self.dies[row].id = id,
            TableKind::TubeDies => self.tube_dies[row].id = id,
            TableKind::Cutters => self.cutters[row].id = id,
            TableKind::Punches => self.punches[row].id = id,
            TableKind::PressPunches => self.press_punches[row].id = id,
        }
        true
    }

    pub(super) fn read(all: &Value) -> Result<Tables, ShopError> {
        let Some(own) = all.get("tables") else {
            return Ok(Tables::default());
        };
        let wrong = ShopError::Range("tables");
        let read: Tables = serde_json::from_value(own.clone()).map_err(|_| wrong)?;
        read.is_sound().then_some(read).ok_or(wrong)
    }
}

impl Shop {
    /// The end mills parts are checked with: those of the table, or a straight
    /// one of the smallest diameter while there is none.
    pub fn cutters(&self) -> Vec<Cutter> {
        match self.tables.cutters.is_empty() {
            true => vec![Cutter::plain(self.get(Limit::MillSmallest))],
            false => self.tables.cutters.clone(),
        }
    }

    /// The opening of the die for a sheet: the narrowest of the table that
    /// takes it, else so many times the thickness.
    pub fn die_for(&self, thickness: f64) -> f64 {
        let takes = |d: &&Die| (d.from - SAME..=d.to + SAME).contains(&thickness);
        let own = self.tables.dies.iter().filter(takes).map(|d| d.width);
        own.min_by(f64::total_cmp)
            .unwrap_or_else(|| self.get(Limit::SheetDie) * thickness)
    }

    /// The dies for a tube, where the shop has a table of them.
    pub fn tube_dies(&self, diameter: f64, wall: Option<f64>) -> Option<Vec<&TubeDie>> {
        if self.tables.tube_dies.is_empty() {
            return None;
        }
        let takes = |d: &&TubeDie| {
            let any = d.to <= 0.0;
            let wall = wall.is_none_or(|w| any || (d.from - SAME..=d.to + SAME).contains(&w));
            (d.diameter - diameter).abs() < 0.05 && wall
        };
        Some(self.tables.tube_dies.iter().filter(takes).collect())
    }
}
