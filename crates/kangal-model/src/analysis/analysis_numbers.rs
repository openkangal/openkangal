// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of an analysis itself that a study can vary
//! (docs/design/parameter-study.md, "Values of the analysis"): what its loads
//! and restraints say, the settings of its studies, element sizes and the
//! numbers of its connections. The reference has the id of the item in the
//! place of a feature's, which is unique in the analysis, and the place of
//! the number in it as its path (`leaves.rs`). A kind or load made later has
//! its numbers here without more.

use super::forms::{Settings, Takes};
use super::{leaves, measured, with_leaf, Analysis, ItemId, LeafValue, Load, StudyKind};
use crate::doc::FeatureId;
use crate::params::{ParamKind, ParamRef, ParamRow};
use crate::units::Quantity;
use serde::de::DeserializeOwned;
use serde::Serialize;

/// The element size of a mesh, a body or a place, as a path.
pub const SIZE: &str = "size";
/// Where the settings of a described kind or load stand.
const OF_FORM: &str = "Form.settings.";

/// A number of the analysis that can be given another value.
#[derive(Clone, Debug, PartialEq)]
pub struct AnalysisNumber {
    /// Its value is in the unit `quantity` is held in.
    pub row: ParamRow,
    pub quantity: Quantity,
}

/// A number of one item.
struct Own {
    path: String,
    value: f64,
    whole: bool,
    quantity: Quantity,
}

/// Every number of `of`, a kind of study, a load or a restraint.
fn numbers_of(of: &impl Serialize) -> Vec<Own> {
    let own = leaves(of).into_iter().filter_map(|l| {
        let (value, whole) = match l.value {
            LeafValue::Number(v) => (v, false),
            LeafValue::Count(n) => (n as f64, true),
            LeafValue::Switch(_) | LeafValue::Name(_) => return None,
        };
        let (quantity, more) = measured(of, &l.path).unwrap_or((Quantity::Real, 0.0));
        Some(Own {
            path: l.path,
            value: value + more,
            whole,
            quantity,
        })
    });
    own.collect()
}

/// The numbers of a mesh, a place in it or anything else whose lengths are
/// called `lengths`.
fn numbers_with_lengths(of: &impl Serialize, lengths: &[&str]) -> Vec<Own> {
    let mut all = numbers_of(of);
    for own in &mut all {
        let mut parts = own.path.rsplit('.').filter(|p| p.parse::<usize>().is_err());
        own.quantity = match parts.next().is_some_and(|last| lengths.contains(&last)) {
            true => Quantity::Length,
            false => Quantity::Real,
        };
    }
    all
}

/// Takes out the settings of a form that are not asked for now: they do
/// nothing.
fn only_asked(all: &mut Vec<Own>, settings: Option<Settings>) {
    let Some(settings) = settings else { return };
    let asked = |id: &str| {
        let mut own = settings.asked().map(|(s, _)| s);
        own.any(|s| s.id == id && matches!(s.takes, Takes::Number { .. } | Takes::Count { .. }))
    };
    all.retain(|n| n.path.strip_prefix(OF_FORM).is_none_or(&asked));
}

/// The place of the main value of `load`, which its table over time takes
/// the place of.
fn main_path(load: &Load) -> Option<String> {
    let before = leaves(load);
    let changed = [1.5, 2.5].into_iter();
    let mut changed = changed.flat_map(|v| leaves(&load.with_value(v)));
    changed.find(|l| !before.contains(l)).map(|l| l.path)
}

fn numbers_of_load(load: &Load, has_table: bool) -> Vec<Own> {
    let mut all = numbers_of(load);
    let settings = match load {
        Load::Form(f) => Some(f.settings),
        _ => None,
    };
    only_asked(&mut all, settings);
    if has_table {
        let main = main_path(load);
        all.retain(|n| Some(&n.path) != main.as_ref());
    }
    all
}

fn numbers_of_kind(kind: StudyKind) -> Vec<Own> {
    let mut all = numbers_of(&kind);
    only_asked(&mut all, kind.form().map(|f| f.settings));
    all
}

/// The unit of a number no quantity of the program stands for.
fn unit_of(path: &str) -> &'static str {
    match path {
        "Voltage" => " (V)",
        "Current.amps" => " (A)",
        "OpenEnd.pressure" => " (Pa)",
        "OpenEnd.temperature" | "Inlet.temperature" => " (\u{b0}C)",
        "MovingWall.turns" => " (1/min)",
        "MovingWall.roughness" => " (mm)",
        "ShaftBearing.stiffness" => " (N/mm)",
        "ShaftBearing.damping" => " (N\u{b7}s/mm)",
        path if path.starts_with("MovingWall.slides") => " (m/s)",
        path if path.ends_with("cell_size") => " (mm)",
        _ => "",
    }
}

/// `Rotation.speed` as `speed`, `Rotation.direction.2` as `direction Z`,
/// `Pressure` as `value`.
fn place(path: &str) -> String {
    let inside = path.strip_prefix(OF_FORM);
    let inside = inside.or_else(|| path.split_once('.').map(|p| p.1));
    let part = |p: &str| match p {
        "0" => "X".to_owned(),
        "1" => "Y".to_owned(),
        "2" => "Z".to_owned(),
        p => p.replace('_', " "),
    };
    let parts: Vec<String> = inside.unwrap_or("value").split('.').map(part).collect();
    parts.join(" ")
}

fn kind_of(own: &Own) -> ParamKind {
    match own.quantity {
        _ if own.whole => ParamKind::Integer,
        Quantity::Length => ParamKind::Length,
        Quantity::Angle => ParamKind::Angle,
        _ => ParamKind::Real,
    }
}

/// `of` with `value`, in the unit its quantity is held in, at `path`.
fn with_number<T: Serialize + DeserializeOwned>(of: &T, path: &str, value: f64) -> Option<T> {
    let more = measured(of, path).map_or(0.0, |m| m.1);
    with_leaf(of, path, &LeafValue::Number(value - more)).ok()
}

/// What a mesh is called by has nothing to vary; of the rest these do.
fn is_of_mesh(path: &str) -> bool {
    path == SIZE || path == "sag" || path.starts_with("detail.")
}

const LENGTHS: [&str; 10] = [
    SIZE,
    "sag",
    "min_size",
    "leave_out",
    "first",
    "radius",
    "center",
    "sides",
    "ends",
    "width",
];

impl Analysis {
    /// Every item with numbers: its id, its name and them.
    fn with_numbers(&self) -> Vec<(ItemId, &str, Vec<Own>)> {
        let mut out: Vec<(ItemId, &str, Vec<Own>)> = Vec::new();
        for s in &self.studies {
            for l in &s.loads {
                let own = numbers_of_load(&l.what, !l.over_time.is_empty());
                out.push((l.id, l.name.as_str(), own));
            }
            for r in &s.restraints {
                out.push((r.id, r.name.as_str(), numbers_of(&r.what)));
            }
            out.push((s.id, s.name.as_str(), numbers_of_kind(s.kind)));
        }
        for m in &self.meshes {
            let mut own = numbers_with_lengths(m, &LENGTHS);
            own.retain(|n| is_of_mesh(&n.path));
            out.push((m.id, m.name.as_str(), own));
            for i in &m.local_sizes {
                let mut own = numbers_with_lengths(&i.what, &LENGTHS);
                // Divisions, layers and rings take the place of the size.
                let sized = i.what.is_size() || i.what.joined.is_some();
                own.retain(|n| sized || n.path != SIZE);
                out.push((i.id, i.name.as_str(), own));
            }
        }
        for b in self.bodies.iter().filter(|b| b.on) {
            let own = b.size.map(|value| Own {
                path: SIZE.into(),
                value,
                whole: false,
                quantity: Quantity::Length,
            });
            out.push((b.id, b.name.as_str(), own.into_iter().collect()));
        }
        out
    }

    /// The numbers of its loads, restraints, studies, meshes and connections
    /// a value can be given to. One that does nothing as the analysis is, such
    /// as a setting that is not asked for, is not among them.
    pub fn own_numbers(&self) -> Vec<AnalysisNumber> {
        let mut out: Vec<AnalysisNumber> = Vec::new();
        for (id, name, all) in self.with_numbers() {
            out.extend(all.into_iter().map(|own| AnalysisNumber {
                quantity: own.quantity,
                row: ParamRow {
                    name: format!("{name}\\{}{}", place_in(&own.path), unit_of(&own.path)),
                    kind: kind_of(&own),
                    value: own.value,
                    text: String::new(),
                    target: ParamRef::feature(FeatureId(id), own.path),
                    relation: None,
                    user: false,
                    known: true,
                },
            }));
        }
        let joined = self.connection_numbers().into_iter();
        out.extend(joined.map(|row| AnalysisNumber {
            quantity: row.kind.quantity(),
            row,
        }));
        out
    }

    /// What `number` of [`Analysis::own_numbers`] is now, and what it measures.
    pub fn own_number(&self, number: &ParamRef) -> Option<(f64, Quantity)> {
        let ParamRef::Feature { feature, path } = number else {
            return None;
        };
        if let Some(v) = self.connection_number(number) {
            let mut all = self.connection_numbers().into_iter();
            let row = all.find(|r| r.target == *number);
            return Some((v, row.map_or(Quantity::Real, |r| r.kind.quantity())));
        }
        let (_, _, all) = (self.with_numbers().into_iter()).find(|(id, ..)| *id == feature.0)?;
        let own = all.into_iter().find(|n| n.path == *path)?;
        Some((own.value, own.quantity))
    }

    /// Gives `number` a value in the unit its quantity is held in. False, and
    /// nothing changed: there is no such number, or it cannot be that.
    pub fn set_own_number(&mut self, number: &ParamRef, value: f64) -> bool {
        let ParamRef::Feature { feature, path } = number else {
            return false;
        };
        if self.connection(feature.0).is_some() {
            return self.set_connection_number(number, value);
        }
        value.is_finite() && self.set_in_item(feature.0, path, value).is_some()
    }

    fn set_in_item(&mut self, id: ItemId, path: &str, value: f64) -> Option<()> {
        let has = |s: &super::Study| {
            let mut items = s.loads.iter().map(|l| l.id);
            s.id == id || items.any(|i| i == id) || s.restraints.iter().any(|r| r.id == id)
        };
        let Some(i) = self.studies.iter().position(has) else {
            return self.set_in_mesh(id, path, value);
        };
        let mut next = self.studies[i].clone();
        if next.id == id {
            next.kind = with_number(&next.kind, path, value)?;
        } else if let Some(l) = next.loads.iter_mut().find(|l| l.id == id) {
            l.what = with_number(&l.what, path, value)?;
        } else if let Some(r) = next.restraints.iter_mut().find(|r| r.id == id) {
            r.what = with_number(&r.what, path, value)?;
        }
        // What was wrong before is not the fault of this value.
        let holds = next.values_hold().is_ok() || self.studies[i].values_hold().is_err();
        holds.then(|| self.studies[i] = next)
    }

    fn set_in_mesh(&mut self, id: ItemId, path: &str, value: f64) -> Option<()> {
        let positive = |v: Option<f64>| v.is_none_or(|v| v > 0.0);
        for m in &mut self.meshes {
            if m.id == id {
                let next = match path {
                    SIZE => super::MeshPart {
                        size: Some(value),
                        ..m.clone()
                    },
                    path if is_of_mesh(path) => with_number(m, path, value)?,
                    _ => return None,
                };
                let holds = positive(next.size) && positive(next.sag) && next.detail.is_usable();
                return holds.then(|| *m = next);
            }
            if let Some(i) = m.local_sizes.iter_mut().find(|i| i.id == id) {
                let next = with_number(&i.what, path, value)?;
                return next.is_usable().then(|| i.what = next);
            }
        }
        let body = self.body_mut(id).filter(|_| path == SIZE && value > 0.0)?;
        body.size = Some(value);
        Some(())
    }
}

/// The path of a number of a mesh has nothing before it to leave out.
fn place_in(path: &str) -> String {
    match path {
        SIZE => "element size".into(),
        "sag" => "sag".into(),
        path => place(path),
    }
}

#[cfg(test)]
#[path = "analysis_numbers_tests.rs"]
mod tests;
