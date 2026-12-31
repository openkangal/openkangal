// SPDX-License-Identifier: AGPL-3.0-or-later
//! Versions of one product (docs/design/product-versions.md): which
//! components are there, in which size, with which values and in which places.
//!
//! A version is a set of cells laid over those of the version it comes from.
//! The first version has a cell for everything any other one sets; an empty
//! cell of another says "as the one it comes from". The document itself
//! always stands as the version in use, so every reader of a product that
//! knows nothing of versions reads that one.

use crate::asm_constraint::{ConstraintId, Member};
use crate::doc::Document;
use crate::params::{ParamKind, ParamRef};
use crate::product::{ComponentId, Product};
use crate::variant::Which;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The number of a version: never given twice in a product.
pub type VersionId = u64;

/// One thing a version sets.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Cell {
    /// Whether the component is there.
    On { component: ComponentId, on: bool },
    /// Whether the constraint holds.
    Holds { constraint: ConstraintId, on: bool },
    /// The row of the part's table, or the version of the sub-product; none:
    /// as its document stands.
    Shows {
        component: ComponentId,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        which: Option<Which>,
    },
    /// A value of the product: a parameter, or that of a constraint. `value`
    /// in mm, radians, 1 or 0; the words of a text or a choice in `text`.
    Value {
        parameter: ParamRef,
        #[serde(default)]
        value: f64,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        text: String,
    },
}

/// What a cell is about: the column of the table of versions.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Column {
    On(ComponentId),
    Holds(ConstraintId),
    Shows(ComponentId),
    Value(ParamRef),
}

impl Cell {
    pub fn column(&self) -> Column {
        match self {
            Cell::On { component, .. } => Column::On(*component),
            Cell::Holds { constraint, .. } => Column::Holds(*constraint),
            Cell::Shows { component, .. } => Column::Shows(*component),
            Cell::Value { parameter, .. } => Column::Value(parameter.clone()),
        }
    }

    /// Do both say the same? What a row was called when it was chosen does
    /// not count.
    fn same(&self, other: &Cell) -> bool {
        match (self, other) {
            (
                Cell::Shows {
                    component: a,
                    which: Some(x),
                },
                Cell::Shows {
                    component: b,
                    which: Some(y),
                },
            ) => a == b && x.same(y),
            _ => self == other,
        }
    }
}

/// A version of a product.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Version {
    pub id: VersionId,
    pub name: String,
    /// The version it comes from; none for the first one alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parent: Option<VersionId>,
    /// Its part number; none: that of the product, a dash and its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// What it sets, each thing once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<Cell>,
    /// Where the components were when it was left, each in the frame of what
    /// holds it. None: it was not in use yet, or is now.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<Member>,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

impl Version {
    pub fn cell(&self, column: &Column) -> Option<&Cell> {
        self.cells.iter().find(|c| c.column() == *column)
    }

    fn set(&mut self, cell: Cell) {
        let column = cell.column();
        match self.cells.iter_mut().find(|c| c.column() == column) {
            Some(own) => *own = cell,
            None => self.cells.push(cell),
        }
    }
}

/// The versions of a product.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Versions {
    /// The number the next one gets.
    pub next: VersionId,
    /// The one the document stands as.
    pub active: VersionId,
    /// What is changed in the product itself goes to the version in use
    /// alone; else to every version that says nothing else.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub alone: bool,
    /// The first one, then the others in the order of the table.
    pub list: Vec<Version>,
}

/// Why a version cannot be made or changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Gone,
    NoName,
    Taken,
    /// The first one holds what the others lean on.
    First,
    /// It is in use, or another comes from it.
    InUse,
    /// The version it would come from comes from it.
    Ring,
    /// What the cell is about is not in the product, or something else sets it.
    Cell,
}

impl Refusal {
    pub fn key(self) -> &'static str {
        match self {
            Refusal::Gone => "err_version_gone",
            Refusal::NoName => "err_version_no_name",
            Refusal::Taken => "err_version_taken",
            Refusal::First => "err_version_first",
            Refusal::InUse => "err_version_in_use",
            Refusal::Ring => "err_version_ring",
            Refusal::Cell => "err_version_cell",
        }
    }
}

/// What choosing a version came to.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Chosen {
    /// It was in use before, and its components are back where they were.
    pub placed: bool,
    /// So many of its cells could not be taken: something else sets the value.
    pub skipped: usize,
}

impl Versions {
    pub fn version(&self, id: VersionId) -> Option<&Version> {
        self.list.iter().find(|v| v.id == id)
    }

    fn version_mut(&mut self, id: VersionId) -> Option<&mut Version> {
        self.list.iter_mut().find(|v| v.id == id)
    }

    /// `id` and the versions it comes from, the first one last.
    fn line(&self, id: VersionId) -> Vec<&Version> {
        let mut out: Vec<&Version> = Vec::new();
        let mut at = self.version(id);
        while let Some(v) = at {
            if out.iter().any(|o| o.id == v.id) {
                break;
            }
            out.push(v);
            at = v.parent.and_then(|p| self.version(p));
        }
        out
    }

    /// Everything any version sets, in the order it was taken up.
    pub fn columns(&self) -> Vec<Column> {
        let first = self.list.first();
        first.map_or_else(Vec::new, |v| v.cells.iter().map(Cell::column).collect())
    }

    /// What version `id` says of `column`, itself or by what it comes from.
    pub fn cell(&self, id: VersionId, column: &Column) -> Option<&Cell> {
        self.line(id).into_iter().find_map(|v| v.cell(column))
    }

    /// Does the table hold together: numbers once and below `next`, a first
    /// version, every other one from one that is there, no ring?
    pub(crate) fn holds_together(&self) -> bool {
        let Some(first) = self.list.first() else {
            return false;
        };
        let once = |v: &Version| self.list.iter().filter(|o| o.id == v.id).count() == 1;
        let from_first = |v: &Version| self.line(v.id).last().is_some_and(|l| l.id == first.id);
        first.parent.is_none()
            && self.version(self.active).is_some()
            && self
                .list
                .iter()
                .all(|v| v.id < self.next && once(v) && from_first(v))
    }

    /// The same table with every parameter passed through `f` (the file
    /// writes a constraint's own number).
    pub(crate) fn with_refs(&self, f: &dyn Fn(&ParamRef) -> ParamRef) -> Versions {
        let mut out = self.clone();
        for c in out.list.iter_mut().flat_map(|v| &mut v.cells) {
            if let Cell::Value { parameter, .. } = c {
                *parameter = f(parameter);
            }
        }
        out
    }

    fn named(&self, name: &str, but: Option<VersionId>) -> Result<String, Refusal> {
        let name = name.trim();
        if name.is_empty() {
            return Err(Refusal::NoName);
        }
        let taken = |v: &Version| Some(v.id) != but && v.name == name;
        match self.list.iter().any(taken) {
            true => Err(Refusal::Taken),
            false => Ok(name.to_owned()),
        }
    }
}

impl Product {
    fn places_now(&self) -> Vec<Member> {
        let place = |c: &&crate::product::Component| Member {
            component: c.id,
            at: c.placement,
        };
        self.all().iter().map(place).collect()
    }
}

impl Document {
    fn versions_mut(&mut self) -> Option<&mut Versions> {
        self.product_mut()?.versions.as_mut()
    }

    pub fn versions(&self) -> Option<&Versions> {
        self.product()?.versions.as_ref()
    }

    /// What the product says of `column` as it stands; none when that is not
    /// in it.
    pub fn version_cell(&self, column: &Column) -> Option<Cell> {
        let p = self.product()?;
        Some(match column {
            Column::On(c) => Cell::On {
                component: *c,
                on: !p.component(*c)?.off,
            },
            Column::Holds(k) => Cell::Holds {
                constraint: *k,
                on: p.constraint(*k)?.active,
            },
            Column::Shows(c) => Cell::Shows {
                component: *c,
                which: p.component(*c)?.which.clone(),
            },
            Column::Value(r) => {
                let (held, _) = self.param_held(r)?;
                Cell::Value {
                    parameter: r.clone(),
                    value: held.number(),
                    text: held.words().to_owned(),
                }
            }
        })
    }

    /// Makes the product say what `cell` says. False when what it is about is
    /// gone, or something else sets the value.
    fn take_cell(&mut self, cell: &Cell) -> bool {
        if let Cell::Value {
            parameter,
            value,
            text,
        } = cell
        {
            return self.take_value(parameter, *value, text);
        }
        let Some(p) = self.product_mut() else {
            return false;
        };
        match cell {
            Cell::On { component, on } => match p.component_mut(*component) {
                Some(c) => c.off = !on,
                None => return false,
            },
            Cell::Holds { constraint, on } => match p.constraint_mut(*constraint) {
                Some(k) => k.active = *on,
                None => return false,
            },
            Cell::Shows { component, which } => match p.component_mut(*component) {
                Some(c) => c.which.clone_from(which),
                None => return false,
            },
            Cell::Value { .. } => {}
        }
        true
    }

    /// The limits of the value are not asked: they may be values of the same
    /// version that come after it.
    fn take_value(&mut self, r: &ParamRef, value: f64, text: &str) -> bool {
        let Some((_, kind)) = self.param_held(r) else {
            return false;
        };
        if self.driver_of(r).is_some() || self.read_only_param(r) {
            return false;
        }
        match (kind, r) {
            (ParamKind::Text | ParamKind::Choice, ParamRef::User(id)) => {
                let user = &mut self.state.parameters.user;
                if let Some(p) = user.iter_mut().find(|p| p.id == *id) {
                    text.clone_into(&mut p.text);
                }
            }
            _ => self.write_param(r, value),
        }
        true
    }

    /// Brings the table up to what was changed in the product since: into
    /// the cell of the version in use if it has one of its own, else where it
    /// comes from (`Versions::alone`: into a new cell of its own). What is no
    /// longer in the product goes out of the table.
    pub fn take_version_edits(&mut self) {
        let Some(versions) = self.versions() else {
            return;
        };
        let mut next = versions.clone();
        let there = |doc: &Document, c: &Cell| doc.version_cell(&c.column()).is_some();
        for v in &mut next.list {
            v.cells.retain(|c| there(self, c));
        }
        for column in next.columns() {
            let Some(now) = self.version_cell(&column) else {
                continue;
            };
            // What a formula gives is no edit.
            if matches!(&column, Column::Value(r) if self.driver_of(r).is_some()) {
                continue;
            }
            if next
                .cell(next.active, &column)
                .is_some_and(|c| c.same(&now))
            {
                continue;
            }
            let line = next.line(next.active);
            let holder = line.iter().find(|v| v.cell(&column).is_some());
            let to = match (next.alone, holder) {
                (false, Some(v)) => v.id,
                _ => next.active,
            };
            if let Some(v) = next.version_mut(to) {
                v.set(now);
            }
        }
        if self.versions() != Some(&next) {
            if let Some(v) = self.versions_mut() {
                *v = next;
            }
        }
    }

    /// Adds a version named `name` that comes from the one in use. The first
    /// one asked for makes two: the product as it stands ([`FIRST`]), and the
    /// new one.
    pub fn add_version(&mut self, name: &str) -> Result<VersionId, Refusal> {
        self.take_version_edits();
        let p = self.product_mut().ok_or(Refusal::Gone)?;
        let versions = p.versions.get_or_insert_with(|| Versions {
            next: 2,
            active: 1,
            alone: false,
            list: vec![Version {
                id: 1,
                name: FIRST.to_owned(),
                parent: None,
                part_number: None,
                description: None,
                cells: Vec::new(),
                places: Vec::new(),
                extra: Map::new(),
            }],
        });
        let name = versions.named(name, None)?;
        let id = versions.next;
        versions.next += 1;
        versions.list.push(Version {
            id,
            name,
            parent: Some(versions.active),
            part_number: None,
            description: None,
            cells: Vec::new(),
            places: Vec::new(),
            extra: Map::new(),
        });
        Ok(id)
    }

    pub fn rename_version(&mut self, id: VersionId, name: &str) -> Result<(), Refusal> {
        let versions = self.versions_mut().ok_or(Refusal::Gone)?;
        let name = versions.named(name, Some(id))?;
        versions.version_mut(id).ok_or(Refusal::Gone)?.name = name;
        Ok(())
    }

    /// The part number and the description of version `id`; empty: as the
    /// product's.
    pub fn describe_version(
        &mut self,
        id: VersionId,
        part_number: &str,
        description: &str,
    ) -> Result<(), Refusal> {
        let text = |t: &str| Some(t.trim().to_owned()).filter(|t| !t.is_empty());
        let v = self.versions_mut().and_then(|v| v.version_mut(id));
        let v = v.ok_or(Refusal::Gone)?;
        (v.part_number, v.description) = (text(part_number), text(description));
        Ok(())
    }

    /// Version `id` comes from `parent` from now on; what it says itself
    /// stays, and so does what the product stands as.
    pub fn set_version_parent(&mut self, id: VersionId, parent: VersionId) -> Result<(), Refusal> {
        self.take_version_edits();
        let versions = self.versions().ok_or(Refusal::Gone)?;
        let first = versions.list.first().map(|v| v.id);
        if versions.version(id).is_none() || versions.version(parent).is_none() {
            return Err(Refusal::Gone);
        }
        if first == Some(id) {
            return Err(Refusal::First);
        }
        if versions.line(parent).iter().any(|v| v.id == id) {
            return Err(Refusal::Ring);
        }
        let active = versions.active;
        if let Some(v) = self.versions_mut().and_then(|v| v.version_mut(id)) {
            v.parent = Some(parent);
        }
        self.stand_as(active);
        Ok(())
    }

    /// Takes version `id` out. Its number is not given again.
    pub fn delete_version(&mut self, id: VersionId) -> Result<(), Refusal> {
        let versions = self.versions_mut().ok_or(Refusal::Gone)?;
        let at = versions.list.iter().position(|v| v.id == id);
        let at = at.ok_or(Refusal::Gone)?;
        if at == 0 {
            return Err(Refusal::First);
        }
        if versions.active == id || versions.list.iter().any(|v| v.parent == Some(id)) {
            return Err(Refusal::InUse);
        }
        versions.list.remove(at);
        Ok(())
    }

    /// Version `id` sets `cell`. What no version set so far becomes a column
    /// first: the first version says what the product stands as.
    pub fn set_version_cell(&mut self, id: VersionId, cell: Cell) -> Result<(), Refusal> {
        self.take_version_edits();
        let column = cell.column();
        let now = self.version_cell(&column).ok_or(Refusal::Cell)?;
        if let Column::Value(r) = &column {
            if self.driver_of(r).is_some() || self.read_only_param(r) {
                return Err(Refusal::Cell);
            }
        }
        let versions = self.versions_mut().ok_or(Refusal::Gone)?;
        let first = versions.list.first_mut().ok_or(Refusal::Gone)?;
        if first.cell(&column).is_none() {
            first.set(now);
        }
        versions.version_mut(id).ok_or(Refusal::Gone)?.set(cell);
        self.stand_as(self.versions().map_or(id, |v| v.active));
        Ok(())
    }

    /// Version `id` says of `column` what it comes from says; the first one
    /// gives the column up in every version, and the product stays as it is.
    pub fn clear_version_cell(&mut self, id: VersionId, column: &Column) -> Result<(), Refusal> {
        self.take_version_edits();
        let versions = self.versions_mut().ok_or(Refusal::Gone)?;
        let is_first = versions.list.first().is_some_and(|v| v.id == id);
        for v in &mut versions.list {
            if is_first || v.id == id {
                v.cells.retain(|c| c.column() != *column);
            }
        }
        let active = versions.active;
        self.stand_as(active);
        Ok(())
    }

    /// Writes what version `id` says into the product; how many cells could
    /// not be taken.
    fn stand_as(&mut self, id: VersionId) -> usize {
        let Some(versions) = self.versions() else {
            return 0;
        };
        let cells: Vec<Cell> = (versions.columns().iter())
            .filter_map(|c| versions.cell(id, c).cloned())
            .collect();
        let mut skipped = 0;
        for cell in &cells {
            let stands = self.version_cell(&cell.column());
            if !stands.is_some_and(|now| now.same(cell)) && !self.take_cell(cell) {
                skipped += 1;
            }
        }
        self.apply_relations();
        skipped
    }

    /// The product stands as version `id` from now on. The places of the one
    /// left are kept with it, and those of `id` are taken when it has some: a
    /// linkage then closes the way it closed there, and going back and forth
    /// changes nothing. Else the components stay where they are and the
    /// constraints are to move them.
    pub fn choose_version(&mut self, id: VersionId) -> Chosen {
        self.take_version_edits();
        let Some(p) = self.product_mut() else {
            return Chosen::default();
        };
        let places = p.places_now();
        let Some(versions) = p.versions.as_mut() else {
            return Chosen::default();
        };
        if versions.active == id || versions.version(id).is_none() {
            return Chosen {
                placed: true,
                skipped: 0,
            };
        }
        let left = versions.active;
        if let Some(v) = versions.version_mut(left) {
            v.places = places;
        }
        versions.active = id;
        let own = versions
            .version_mut(id)
            .map(|v| std::mem::take(&mut v.places))
            .unwrap_or_default();
        let skipped = self.stand_as(id);
        if let Some(p) = self.product_mut() {
            for m in &own {
                if let Some(c) = p.component_mut(m.component) {
                    c.placement = m.at;
                }
            }
        }
        Chosen {
            placed: !own.is_empty(),
            skipped,
        }
    }
}

/// The name of the version a product was before it had any.
pub const FIRST: &str = "As drawn";

#[cfg(test)]
#[path = "product_versions_tests.rs"]
mod tests;
