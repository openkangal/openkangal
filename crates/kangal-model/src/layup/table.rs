// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table of plies over zones: one row for each ply, one column for each
//! zone; and how plies end at the border of two zones (docs/design/
//! composites.md, "The table of plies").

use super::{Layup, ZoneRow};
pub use kangal_composite::zones::Ending;
use kangal_composite::zones::{plies_from_zones, ZonePly};
use kangal_composite::{CompositeError, Layer, Stack};
use kangal_layup::zones::RunOut;
use serde::{Deserialize, Serialize};

/// A ply told by the zones it lies in, the first one on the surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableRow {
    pub name: String,
    /// Which one of [`Layup::materials`].
    pub material: usize,
    /// Degrees from the direction of the layup.
    pub angle: f64,
    /// Numbers of the zones, rising.
    pub zones: Vec<usize>,
}

/// How plies end at the border of two zones that does not follow the slope of
/// all.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BorderRow {
    /// Their numbers, the smaller one first.
    pub zones: [usize; 2],
    pub order: Ending,
    /// Every ply ends alone, not two in one place.
    pub single: bool,
    pub slope: f64,
    /// From one end to the next, mm, in place of the slope.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lengths: Vec<f64>,
}

impl BorderRow {
    /// The common rule at a border.
    pub fn of(zones: [usize; 2], slope: f64) -> BorderRow {
        BorderRow {
            zones: [zones[0].min(zones[1]), zones[0].max(zones[1])],
            order: Ending::Inner,
            single: false,
            slope,
            lengths: Vec::new(),
        }
    }

    pub(super) fn rule(&self) -> RunOut {
        RunOut {
            slope: self.slope,
            lengths: self.lengths.clone(),
            order: self.order,
            paired: !self.single,
            ..RunOut::default()
        }
    }
}

impl Layup {
    /// How plies end between two zones: as told for them, else as everywhere.
    pub fn border(&self, a: usize, b: usize) -> BorderRow {
        let common = BorderRow::of([a, b], self.slope);
        let own = self.borders.iter().find(|r| r.zones == common.zones);
        own.cloned().unwrap_or(common)
    }

    /// Keeps `row` for its two zones; the common rule needs no row.
    pub fn set_border(&mut self, row: BorderRow) {
        self.borders.retain(|r| r.zones != row.zones);
        if row != BorderRow::of(row.zones, self.slope) {
            self.borders.push(row);
            self.borders.sort_by_key(|r| r.zones);
        }
    }

    /// The plies of the zones from the surface up: the rows of the table, else
    /// those that the laminates of the zones make together.
    pub fn zone_plies(&self) -> Result<Vec<ZonePly>, CompositeError> {
        if self.table.is_empty() {
            let named = &self.stacks;
            let read = self.zones.iter();
            let read = read.map(|z| match z.strip {
                // Its plies are those of the zones beside it.
                Some(_) => Ok(Stack::default()),
                None => Stack::read_with(&z.laminate, 0, named),
            });
            return Ok(plies_from_zones(&read.collect::<Result<Vec<_>, _>>()?));
        }
        let strip = |z: usize| self.zones.get(z).is_some_and(|z| z.strip.is_some());
        let one = |r: &TableRow| ZonePly {
            layer: Layer::new(r.material, r.angle),
            zones: r.zones.iter().copied().filter(|z| !strip(*z)).collect(),
        };
        Ok(self.table.iter().map(one).collect())
    }

    /// The cells of the net as zones in place of those that are there, all with
    /// the laminate `laminate`.
    pub fn cells_into_zones(&mut self, cells: &[[usize; 2]], laminate: &str) {
        let one = |at: &[usize; 2]| ZoneRow {
            name: format!("Cell {}.{}", at[0] + 1, at[1] + 1),
            laminate: laminate.to_owned(),
            cell: Some(*at),
            ..ZoneRow::default()
        };
        self.zones = cells.iter().map(one).collect();
        self.table.clear();
        self.borders.clear();
    }

    /// Fills the table from the laminates of the zones.
    pub fn fill_table(&mut self) -> Result<(), CompositeError> {
        self.table.clear();
        let plies = self.zone_plies()?.into_iter().enumerate();
        let one = |(n, p): (usize, ZonePly)| TableRow {
            name: format!("Ply.{}", n + 1),
            material: p.layer.material,
            angle: p.layer.angle,
            zones: p.zones,
        };
        self.table = plies.map(one).collect();
        Ok(())
    }

    /// The laminate of zone `zone` in the table.
    pub fn laminate_of(&self, zone: usize) -> Stack {
        let own = self.table.iter().filter(|r| r.zones.contains(&zone));
        Stack::new(own.map(|r| Layer::new(r.material, r.angle)).collect())
    }

    /// The laminates of the zones as the table has them, to go on with zones.
    pub fn table_into_zones(&mut self) {
        for n in 0..self.zones.len() {
            if self.zones[n].strip.is_none() {
                self.zones[n].laminate = self.laminate_of(n).written(0);
            }
        }
        self.table.clear();
    }

    /// One more ply on top of the table, in every zone.
    pub fn add_row(&mut self, material: usize, angle: f64) {
        let taken = |n: &String| self.table.iter().any(|p| p.name == *n);
        let mut names = (self.table.len() + 1..).map(|n| format!("Ply.{n}"));
        let name = names.find(|n| !taken(n)).unwrap_or_default();
        self.table.push(TableRow {
            name,
            material,
            angle,
            zones: (0..self.zones.len()).collect(),
        });
    }

    /// Takes a zone out; the table and the borders forget it.
    pub fn remove_zone(&mut self, zone: usize) -> ZoneRow {
        let after = |n: usize| n - usize::from(n > zone);
        for row in &mut self.table {
            row.zones.retain(|z| *z != zone);
            row.zones.iter_mut().for_each(|z| *z = after(*z));
        }
        self.borders.retain(|b| !b.zones.contains(&zone));
        for b in &mut self.borders {
            b.zones = b.zones.map(after);
        }
        self.zones.remove(zone)
    }

    /// Two zones change places, and what names them follows.
    pub fn swap_zones(&mut self, a: usize, b: usize) {
        self.zones.swap(a, b);
        let other = |n: usize| match n {
            n if n == a => b,
            n if n == b => a,
            n => n,
        };
        for row in &mut self.table {
            row.zones.iter_mut().for_each(|z| *z = other(*z));
            row.zones.sort_unstable();
        }
        for row in &mut self.borders {
            row.zones = row.zones.map(other);
            row.zones.sort_unstable();
        }
    }

    /// Stairs from one contour: ply `from` and all after it lie within the
    /// contour of `from`, each cut back by `step` more than the one before.
    pub fn stairs(&mut self, from: usize, step: f64) {
        let Some(first) = self.plies.get(from).cloned() else {
            return;
        };
        for (n, ply) in self.plies[from..].iter_mut().enumerate() {
            ply.contour.clone_from(&first.contour);
            ply.rule.clone_from(&first.rule);
            ply.back = first.back + step * n as f64;
        }
    }

    /// `ply;material;angle` and a column for each zone, 1 where the ply lies.
    pub fn table_text(&self) -> String {
        let cell = |t: &str| match t.contains([';', '"', '\n']) {
            true => format!("\"{}\"", t.replace('"', "\"\"")),
            false => t.to_owned(),
        };
        let mut out = String::from("ply;material;angle");
        for z in &self.zones {
            out += &format!(";{}", cell(&z.name));
        }
        out.push('\n');
        for r in &self.table {
            let material = self.materials.get(r.material).map_or("", |m| &m.name);
            out += &format!("{};{};{}", cell(&r.name), cell(material), r.angle);
            for z in 0..self.zones.len() {
                out += if r.zones.contains(&z) { ";1" } else { ";" };
            }
            out.push('\n');
        }
        out
    }

    /// The rows of a table written as [`Layup::table_text`] does. The zones
    /// and materials are found by name. What cannot be read is said with its
    /// line; nothing is changed then.
    pub fn read_table(&mut self, text: &str) -> Result<(), String> {
        let mut lines = text.lines().enumerate().filter(|l| !l.1.trim().is_empty());
        let head = lines.next().map(|l| cells(l.1)).unwrap_or_default();
        if head.len() < 4 || !head[0].trim_start_matches('\u{feff}').eq("ply") {
            return Err("1: ply;material;angle;zone;...".into());
        }
        let zone = |name: &String| {
            let found = self.zones.iter().position(|z| z.name == *name);
            found.ok_or_else(|| format!("1: {name}"))
        };
        let zones = head[3..].iter().map(zone).collect::<Result<Vec<_>, _>>()?;
        let mut rows: Vec<TableRow> = Vec::new();
        for (n, line) in lines {
            let own = cells(line);
            let wrong = |what: &str| format!("{}: {what}", n + 1);
            let get = |k: usize| own.get(k).map_or("", String::as_str);
            let material = self.materials.iter().position(|m| m.name == get(1));
            let angle = get(2).replace(',', ".").parse::<f64>().ok();
            if get(0).is_empty() || rows.iter().any(|r| r.name == get(0)) {
                return Err(wrong(line));
            }
            let mut there = Vec::new();
            for (k, z) in zones.iter().enumerate() {
                match get(3 + k) {
                    "" | "0" => {}
                    "1" | "x" | "X" => there.push(*z),
                    other => return Err(wrong(other)),
                }
            }
            there.sort_unstable();
            rows.push(TableRow {
                name: get(0).to_owned(),
                material: material.ok_or_else(|| wrong(get(1)))?,
                angle: (angle.filter(|a| a.is_finite())).ok_or_else(|| wrong(get(2)))?,
                zones: there,
            });
        }
        if rows.is_empty() {
            return Err("2: -".into());
        }
        self.table = rows;
        Ok(())
    }
}

fn cells(line: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        let last = out.len() - 1;
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                out[last].push('"');
            }
            '"' => quoted = !quoted,
            ';' if !quoted => out.push(String::new()),
            c => out[last].push(c),
        }
    }
    out.into_iter().map(|c| c.trim().to_owned()).collect()
}
